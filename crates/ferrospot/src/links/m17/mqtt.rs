//! The evaluation's second M17 control tile (#819): the same link, relink
//! and unlink as the control socket, sent as m17-gateway's MQTT link
//! commands (patch 0002, `[MQTT] Commands`). FerroSpot itself links over the
//! socket (decision 135); these routes exist only while
//! `FSP_M17_MQTT_COMMANDS=1` turns the commands on, for rig-cm4.
//!
//! - `GET /api/v1/links/m17/mqtt`: sends `status`.
//! - `GET /api/v1/links/m17/mqtt/reflectors?q=`: sends `reflectors [q]`.
//! - `POST /api/v1/links/m17/mqtt` `{"action": "link", "reflector", "module"}`
//!   or `{"action": "unlink"}`: sends `link <reflector> <module>` or
//!   `unlink`, never `now`, so m17-gateway holds the change until no call is
//!   on air.
//!
//! m17-gateway answers each command once on `m17-gateway/response` with no
//! correlation id, and handles commands in parallel. So FerroSpot sends one
//! at a time (a second request while one waits is a `409`), matches the
//! answer on its echoed `command`, and reports a timeout or a different
//! command as `unknown`, for the tile to read the status again. Every
//! accepted change is announced on the air, so link changes from here are
//! at least [`MIN_CHANGE_GAP`] apart (`429` otherwise).

use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Query, State as AxState};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use ferrospot_config::m17::{is_module, is_reflector_name};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{Mutex, broadcast};
use tokio::time::Instant;

use crate::app::State;
use crate::feed::CommandError;

pub const PATH: &str = "/api/v1/links/m17/mqtt";
pub const REFLECTORS_PATH: &str = "/api/v1/links/m17/mqtt/reflectors";
const COMMAND_TOPIC: &str = "m17-gateway/command";
/// How long an answer may take.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);
/// The least time between two link changes sent from the tile.
pub const MIN_CHANGE_GAP: Duration = Duration::from_secs(10);

/// One command at a time; holds when the last change was accepted.
static ONE_AT_A_TIME: Mutex<Option<Instant>> = Mutex::const_new(None);

/// A change the tile asks for.
#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum Change {
    Link { reflector: String, module: String },
    Unlink,
}

/// What became of one command.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Outcome {
    /// m17-gateway's answer to it: `result` when `ok`, else `error` with
    /// `code` and `message`.
    Answered {
        command: String,
        ok: bool,
        #[serde(skip_serializing_if = "Value::is_null")]
        result: Value,
        #[serde(skip_serializing_if = "Value::is_null")]
        error: Value,
    },
    /// No answer in time (`timeout`), an answer to another command
    /// (`mismatch`) or one that isn't JSON (`unreadable`).
    Unknown {
        command: String,
        reason: &'static str,
    },
}

/// The command text for `change`, or why not.
pub fn change_text(change: &Change) -> Result<String, &'static str> {
    match change {
        Change::Link { reflector, module } => {
            if !is_reflector_name(reflector) {
                return Err("Choose a reflector from the list.");
            }
            if !is_module(module) {
                return Err("Choose a module, A to Z.");
            }
            Ok(format!("link {reflector} {module}"))
        }
        Change::Unlink => Ok("unlink".to_owned()),
    }
}

/// The `reflectors` command for search text `q` (letters, digits, `-`, `_`).
pub fn reflectors_text(q: Option<&str>) -> Result<String, &'static str> {
    match q.map(str::trim).filter(|q| !q.is_empty()) {
        None => Ok("reflectors".to_owned()),
        Some(q)
            if q.len() <= 16
                && q.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') =>
        {
            Ok(format!("reflectors {q}"))
        }
        Some(_) => Err("Search with letters, digits, - or _ only."),
    }
}

/// Read m17-gateway's answer `payload` to the command `sent`.
pub fn read_answer(sent: &str, payload: &[u8]) -> Outcome {
    let unknown = |reason| Outcome::Unknown {
        command: sent.to_owned(),
        reason,
    };
    let Ok(answer) = serde_json::from_slice::<Value>(payload) else {
        return unknown("unreadable");
    };
    if answer.get("command").and_then(Value::as_str) != Some(sent) {
        return unknown("mismatch");
    }
    Outcome::Answered {
        command: sent.to_owned(),
        ok: answer.get("ok").and_then(Value::as_bool).unwrap_or(false),
        result: answer.get("result").cloned().unwrap_or(Value::Null),
        error: answer.get("error").cloned().unwrap_or(Value::Null),
    }
}

/// Send `text` with `send`, then wait up to `timeout` for the next answer on
/// `answers`.
pub async fn exchange(
    mut answers: broadcast::Receiver<Vec<u8>>,
    send: impl FnOnce(&str) -> Result<(), CommandError>,
    text: &str,
    timeout: Duration,
) -> Result<Outcome, CommandError> {
    send(text)?;
    let deadline = Instant::now() + timeout;
    loop {
        match tokio::time::timeout_at(deadline, answers.recv()).await {
            Ok(Ok(payload)) => return Ok(read_answer(text, &payload)),
            // Answers we missed: the next one tells.
            Ok(Err(broadcast::error::RecvError::Lagged(_))) => {}
            Ok(Err(broadcast::error::RecvError::Closed)) | Err(_) => {
                return Ok(Outcome::Unknown {
                    command: text.to_owned(),
                    reason: "timeout",
                });
            }
        }
    }
}

fn refuse(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

/// Turns the routes on in tests, which can't set the container variable.
#[cfg(test)]
pub(crate) static FORCE_ON: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Whether the tile is on: the evaluation's variable, and M17 on.
fn enabled(state: &State) -> bool {
    let on = crate::apply::m17_mqtt_commands(
        std::env::var(crate::apply::M17_MQTT_COMMANDS_ENV)
            .ok()
            .as_deref(),
    );
    #[cfg(test)]
    let on = on || FORCE_ON.load(std::sync::atomic::Ordering::Relaxed);
    on && super::super::load(&state.paths).is_some_and(|(c, _)| ferrospot_config::m17::enabled(&c))
}

const OFF: &str = "MQTT link commands are off on this hotspot.";
const PENDING: &str = "Another MQTT command is waiting for its answer. Try again in a moment.";

/// How long a link change must still wait at `now`, after the last accepted
/// one at `last`; `None` when it may go.
fn wait_left(last: Option<Instant>, now: Instant) -> Option<Duration> {
    let left = MIN_CHANGE_GAP.saturating_sub(now.saturating_duration_since(last?));
    (!left.is_zero()).then_some(left)
}

/// Send one command and answer with its outcome. `change` marks a link
/// change, which must wait [`MIN_CHANGE_GAP`] after the last accepted one.
async fn send(state: &State, text: &str, change: bool) -> Response {
    let Ok(mut last) = ONE_AT_A_TIME.try_lock() else {
        return refuse(StatusCode::CONFLICT, PENDING);
    };
    if change && let Some(left) = wait_left(*last, Instant::now()) {
        let answer = json!({
            "error": "Wait a few seconds between link changes: each one is announced on the air.",
            "retry_after": left.as_secs() + 1,
        });
        return (StatusCode::TOO_MANY_REQUESTS, Json(answer)).into_response();
    }
    let feed = &state.feed;
    let sent = exchange(
        feed.m17_responses(),
        |t| feed.command(COMMAND_TOPIC, t),
        text,
        ANSWER_TIMEOUT,
    )
    .await;
    match sent {
        Ok(outcome) => {
            if change && matches!(outcome, Outcome::Answered { ok: true, .. }) {
                *last = Some(Instant::now());
            }
            Json(outcome).into_response()
        }
        Err(_) => refuse(
            StatusCode::SERVICE_UNAVAILABLE,
            "FerroSpot isn't connected to the hotspot's MQTT broker. Try again in a moment.",
        ),
    }
}

pub async fn status(AxState(state): AxState<Arc<State>>) -> Response {
    if !enabled(&state) {
        return refuse(StatusCode::NOT_FOUND, OFF);
    }
    send(&state, "status", false).await
}

#[derive(Debug, Deserialize)]
pub struct ReflectorQuery {
    q: Option<String>,
}

pub async fn reflectors(
    AxState(state): AxState<Arc<State>>,
    Query(query): Query<ReflectorQuery>,
) -> Response {
    if !enabled(&state) {
        return refuse(StatusCode::NOT_FOUND, OFF);
    }
    match reflectors_text(query.q.as_deref()) {
        Ok(text) => send(&state, &text, false).await,
        Err(message) => refuse(StatusCode::UNPROCESSABLE_ENTITY, message),
    }
}

pub async fn change(AxState(state): AxState<Arc<State>>, body: Bytes) -> Response {
    if !enabled(&state) {
        return refuse(StatusCode::NOT_FOUND, OFF);
    }
    let Ok(change) = serde_json::from_slice::<Change>(&body) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "The request didn't say what to change. Reload the page and try again.",
        );
    };
    match change_text(&change) {
        Ok(text) => send(&state, &text, true).await,
        Err(message) => refuse(StatusCode::UNPROCESSABLE_ENTITY, message),
    }
}

#[cfg(test)]
mod tests;
