//! Dashboard layouts on the hotspot (#296 part A): each account's own
//! layout, and the station's default for new users and anonymous viewers.
//!
//! - `GET /api/v1/me/layout`: the signed-in account's layout, or `null`
//!   when it has none yet.
//! - `PUT /api/v1/me/layout`: replace it (`204`); `403` with the code
//!   `user_layouts_disabled` while `[dashboard] disable_user_layouts` is on
//!   (#426 part B6c), when everyone sees the station default.
//! - `GET /api/v1/layout/policy`: `{"user_layouts_disabled": bool}`, read by
//!   anyone who may see the dashboard.
//! - `GET /api/v1/layout/default`: the station default, or `null`. Anyone
//!   who may see the dashboard may read it, viewers included. It is the one
//!   set here, else the config file's (`[dashboard] default_layout`,
//!   [`file`]), else `null`: the built-in layout.
//! - `PUT /api/v1/layout/default`: replace it (`204`); an admin's session.
//! - `DELETE /api/v1/layout/default`: remove it (`204`), so the config
//!   file's or the built-in layout is the default again; an admin's session.
//! - `GET /api/v1/layout/default/source`: where the default comes from, and
//!   the config file's path; an admin's session.
//!
//! A layout ([`Doc`]) mirrors what the web app keeps in `localStorage`: the
//! desktop grid's cells and hidden cards, the narrow desktop grid's own
//! (#426), the phone's and the tablet's pages, hidden cards and card heights
//! (#811), and which cards are folded (and which open on a problem). A
//! device class or the fold state that is `null` (or left out) is the
//! built-in default. Card ids and cells are checked for their shape only: an
//! id this build doesn't know is kept, so a card that only some stations
//! have, or that a later version adds, keeps its place.
//!
//! Version 2 (#426) stores the desktop grids as cells; version 1 kept the
//! desktop grid's order only. A version 1 file is still read (the web app
//! lays it out, NFR-12), and is replaced by version 2 at the next save. A
//! `PUT` takes version 2 only, so a page still running an older dashboard
//! can't write an order over the cells.
//!
//! Each layout is one small JSON file under `FSP_LAYOUTS_DIR` (default
//! `/data/layouts`): `users/<user name in lower case>.json` and
//! `default.json`, mode 0600, written atomically. They hold no secrets. They
//! are read on each request and never cached (NFR-1).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, State as AxState};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::app::State;
use crate::auth::Role;
use crate::auth::policy::RouterExt as _;

/// The signed-in account's layout.
pub const ME_PATH: &str = "/api/v1/me/layout";
/// The station default.
pub const DEFAULT_PATH: &str = "/api/v1/layout/default";
/// Where the station default comes from; an admin's session.
pub const SOURCE_PATH: &str = "/api/v1/layout/default/source";
/// Whether users may keep their own layouts (#426 part B6c).
pub const POLICY_PATH: &str = "/api/v1/layout/policy";
/// The refusal's `code` while `[dashboard] disable_user_layouts` is on.
pub const DISABLED_CODE: &str = "user_layouts_disabled";

/// The layout format a `PUT` takes (#426: the desktop grids as cells).
pub const VERSION: u64 = 2;
/// The format before it (the desktop grid's order), still read from files.
pub const VERSION_ORDER: u64 = 1;
/// Largest accepted body. A full layout of today's eight cards, both
/// desktop grids with cells, is about 1.2 KB.
pub const BODY_LIMIT: usize = 16 * 1024;
/// Largest `x`, `y`, `w` or `h` of a cell: the web app's `MAX_ROWS`
/// (`grid/store.ts`), about 12,000 px of rows.
pub const MAX_CELL: u32 = 500;
/// Longest card id.
pub const MAX_ID_LEN: usize = 32;
/// Most ids in one list, and in all of a device class's pages together.
pub const MAX_IDS: usize = 64;
/// Most pages of a phone or tablet.
pub const MAX_PAGES: usize = 32;

/// A layout, as stored and sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Doc {
    pub version: u64,
    #[serde(default)]
    pub desktop: Option<Grid>,
    /// The narrow desktop grid's own layout, once it has been edited there
    /// (#426); version 2 only. `null`: the wide one scaled.
    #[serde(default)]
    pub desktop_narrow: Option<Grid>,
    #[serde(default)]
    pub tablet: Option<Paged>,
    #[serde(default)]
    pub phone: Option<Paged>,
    #[serde(default)]
    pub folded: Option<Folded>,
}

/// A desktop grid: in version 2 each card's cell (`items`), in version 1
/// every card in order; and which cards are hidden.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grid {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<Cell>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<Vec<String>>,
    pub hidden: Vec<String>,
}

/// Where a card sits on a grid, in cells from the top and the inline start.
/// Overlaps and sizes past a card's limits are the web app's to fix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cell {
    pub id: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// A phone's or tablet's pages, and the cards hidden there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Paged {
    pub pages: Vec<Vec<String>>,
    pub hidden: Vec<String>,
    /// Card heights on the pager (#811): card id to `compact` or `tall`.
    /// A card left out is Normal, and so is every card when this is left
    /// out (a layout from before #811).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sizes: Option<BTreeMap<String, Value>>,
}

/// The card heights a layout may store; Normal is stored as nothing.
pub const SIZES: [&str; 2] = ["compact", "tall"];

/// Folded cards (#260), on every device class. A list left out is the
/// default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Folded {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collapsed: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_on_problems: Option<Vec<String>>,
}

/// Whether `id` looks like a card id: 1 to [`MAX_ID_LEN`] of `a-z`, `0-9`
/// and `-`.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Check one list of ids (`what` names it in the message); `seen` collects
/// them, so ids listed twice are found across a device class's pages too.
fn check_ids<'a>(what: &str, ids: &'a [String], seen: &mut Vec<&'a str>) -> Result<(), String> {
    for id in ids {
        if !valid_id(id) {
            return Err(format!(
                "{what}: \"{}\" is not a card id (1 to {MAX_ID_LEN} of a-z, 0-9 and -).",
                id.escape_default()
            ));
        }
        if seen.contains(&id.as_str()) {
            return Err(format!("{what}: \"{id}\" is listed twice."));
        }
        seen.push(id);
        if seen.len() > MAX_IDS {
            return Err(format!("{what}: more than {MAX_IDS} cards."));
        }
    }
    Ok(())
}

fn check_list(what: &str, ids: &[String]) -> Result<(), String> {
    check_ids(what, ids, &mut Vec::new())
}

fn check_paged(device: &str, p: &Paged) -> Result<(), String> {
    if p.pages.len() > MAX_PAGES {
        return Err(format!("{device}.pages: more than {MAX_PAGES} pages."));
    }
    let mut seen = Vec::new();
    for page in &p.pages {
        check_ids(&format!("{device}.pages"), page, &mut seen)?;
    }
    check_list(&format!("{device}.hidden"), &p.hidden)?;
    let sizes = p.sizes.as_ref();
    // A map's keys are unique, so only their shape and count are checked.
    let ids: Vec<String> = sizes
        .into_iter()
        .flat_map(BTreeMap::keys)
        .cloned()
        .collect();
    check_list(&format!("{device}.sizes"), &ids)?;
    for (id, size) in sizes.into_iter().flatten() {
        if !size.as_str().is_some_and(|s| SIZES.contains(&s)) {
            return Err(format!(
                "{device}.sizes.{id}: {size} is not a card size (\"compact\" or \"tall\")."
            ));
        }
    }
    Ok(())
}

/// A desktop grid of a layout of `version`: cells in version 2, an order in
/// version 1; each id once, each cell within [`MAX_CELL`] and at least one
/// cell wide and high.
fn check_grid(what: &str, version: u64, g: &Grid) -> Result<(), String> {
    match (version, &g.items, &g.order) {
        (VERSION, Some(items), None) => {
            let ids: Vec<String> = items.iter().map(|c| c.id.clone()).collect();
            check_list(&format!("{what}.items"), &ids)?;
            if let Some(c) = items.iter().find(|c| {
                c.w == 0 || c.h == 0 || [c.x, c.y, c.w, c.h].iter().any(|&n| n > MAX_CELL)
            }) {
                return Err(format!(
                    "{what}.items: \"{}\" needs a cell of 0 to {MAX_CELL}, at least 1 wide and high.",
                    c.id
                ));
            }
        }
        (VERSION_ORDER, None, Some(order)) => check_list(&format!("{what}.order"), order)?,
        (VERSION, _, _) => return Err(format!("{what}: version {VERSION} keeps \"items\".")),
        _ => return Err(format!("{what}: version {VERSION_ORDER} keeps \"order\".")),
    }
    check_list(&format!("{what}.hidden"), &g.hidden)
}

/// A layout, checked: a version this hotspot reads (1 or 2), the right
/// shape and ids that look like card ids, each listed once. Files are read
/// with this; a `PUT` uses [`parse_new`].
pub fn parse(body: Value) -> Result<Doc, String> {
    match body.get("version") {
        Some(Value::Number(n)) if matches!(n.as_u64(), Some(VERSION | VERSION_ORDER)) => {}
        Some(v) => {
            return Err(format!(
                "Layout version {v} is not supported; this hotspot reads version {VERSION}."
            ));
        }
        None => return Err(format!("A layout needs \"version\": {VERSION}.")),
    }
    let doc: Doc = serde_json::from_value(body).map_err(|e| format!("Not a layout: {e}."))?;
    if let Some(g) = &doc.desktop {
        check_grid("desktop", doc.version, g)?;
    }
    if let Some(g) = &doc.desktop_narrow {
        if doc.version != VERSION {
            return Err(format!("desktop_narrow needs version {VERSION}."));
        }
        check_grid("desktop_narrow", doc.version, g)?;
    }
    if let Some(p) = &doc.tablet {
        check_paged("tablet", p)?;
    }
    if let Some(p) = &doc.phone {
        check_paged("phone", p)?;
    }
    if let Some(f) = &doc.folded {
        check_list(
            "folded.collapsed",
            f.collapsed.as_deref().unwrap_or_default(),
        )?;
        check_list(
            "folded.open_on_problems",
            f.open_on_problems.as_deref().unwrap_or_default(),
        )?;
    }
    Ok(doc)
}

/// A `PUT` body: [`parse`], and only the current version. A page still on
/// an older dashboard gets a reason to reload instead of writing an order
/// over the cells.
pub fn parse_new(body: Value) -> Result<Doc, String> {
    let doc = parse(body)?;
    if doc.version == VERSION {
        Ok(doc)
    } else {
        Err(format!(
            "Layout version {} is from an older dashboard; reload the page, then save again.",
            doc.version
        ))
    }
}

/// The layout files, and the config's default layout file.
#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
    file: Arc<RwLock<FileDefault>>,
    disabled: Arc<AtomicBool>,
}

impl Store {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            file: Arc::default(),
            disabled: Arc::default(),
        }
    }

    /// Take `[dashboard]` from the config (at startup and after each apply):
    /// read `default_layout` again, and whether users may keep their own.
    pub fn configure(&self, dashboard: &ferrospot_config::model::Dashboard) {
        self.set_file(dashboard.default_layout.as_deref());
        self.disabled
            .store(dashboard.disable_user_layouts, Ordering::Relaxed);
    }

    /// Read `[dashboard] default_layout` again.
    pub fn set_file(&self, path: Option<&str>) {
        let next = file::read(path);
        *self.file.write().unwrap_or_else(PoisonError::into_inner) = next;
    }

    /// `[dashboard] disable_user_layouts`: everyone sees the station default.
    pub fn user_layouts_disabled(&self) -> bool {
        self.disabled.load(Ordering::Relaxed)
    }

    /// The config's default layout file, as last read.
    pub fn file(&self) -> FileDefault {
        self.file
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The station default: the one set here, else the config file's.
    async fn station_default(&self) -> (Option<Doc>, FileDefault) {
        let here = Self::read(&self.default_file()).await;
        (here, self.file())
    }

    /// The station default's file.
    pub fn default_file(&self) -> PathBuf {
        self.dir.join("default.json")
    }

    /// An account's file. User names are case-insensitive, so the file is
    /// named after the lower-case name. `None` for a name that isn't a plain
    /// file name (account names never are: `auth::check_new_credentials`).
    pub fn user_file(&self, username: &str) -> Option<PathBuf> {
        let ok = !username.is_empty()
            && username
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
        ok.then(|| {
            self.dir
                .join("users")
                .join(format!("{}.json", username.to_ascii_lowercase()))
        })
    }

    /// The layout in `path`; `None` when there is none. A file that can't be
    /// read as a layout counts as none (the next save replaces it), so a
    /// damaged file can't break the dashboard (NFR-12).
    pub async fn read(path: &Path) -> Option<Doc> {
        let bytes = match tokio::fs::read(path).await {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(e) => {
                tracing::warn!(file = %path.display(), error = %e, "cannot read a dashboard layout");
                return None;
            }
        };
        let parsed = serde_json::from_slice(&bytes)
            .map_err(|e| e.to_string())
            .and_then(parse);
        match parsed {
            Ok(doc) => Some(doc),
            Err(e) => {
                tracing::warn!(file = %path.display(), error = %e, "ignoring a damaged dashboard layout");
                None
            }
        }
    }

    /// Store `doc` in `path`, atomically.
    pub async fn write(path: PathBuf, doc: &Doc) -> Result<(), String> {
        let mut text = serde_json::to_vec(doc).map_err(|e| e.to_string())?; // coverage: ignore serialising strings and lists can't fail
        text.push(b'\n');
        tokio::task::spawn_blocking(move || {
            crate::apply::write_private(&path, &text).map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())? // coverage: ignore only if the blocking task panics
    }
}

pub fn routes() -> Router<Arc<State>> {
    Router::new()
        .api_route(ME_PATH, get(me_get).put(me_put))
        .api_route(
            DEFAULT_PATH,
            get(default_get).put(default_put).delete(default_delete),
        )
        .api_route(SOURCE_PATH, get(default_source))
        .api_route(POLICY_PATH, get(policy_get))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn signed_out() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "error": "Sign in first.", "login_required": true })),
    )
        .into_response()
}

/// The signed-in account's file, or the reply that refuses the request.
fn own_file(state: &State, headers: &HeaderMap) -> Result<(String, PathBuf), Response> {
    // `auth::http::require_login` let the request through with a session;
    // only the route tests that skip sign-in arrive here without one.
    let Some(session) = crate::auth::http::current_session(&state.auth, headers) else {
        return Err(signed_out());
    };
    let name = session.identity.username;
    // Account names are plain file names (`auth::check_new_credentials`);
    // an identity source that allowed others gets no layout file.
    let file = state.layouts.user_file(&name).ok_or_else(|| {
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "This account has no layout file.",
        )
    })?;
    Ok((name, file))
}

/// Read a body as a layout, or the `4xx` that says why it isn't one.
fn body_doc(body: Result<Json<Value>, JsonRejection>) -> Result<Doc, Response> {
    let Json(value) = body.map_err(|e| error(e.status(), &e.body_text()))?;
    parse_new(value).map_err(|m| error(StatusCode::UNPROCESSABLE_ENTITY, &m))
}

async fn save(path: PathBuf, doc: &Doc, whose: &str) -> Response {
    match Store::write(path, doc).await {
        Ok(()) => {
            tracing::debug!(whose, "dashboard layout saved");
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => {
            tracing::error!(whose, error = %e, "cannot save a dashboard layout");
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Could not save the layout. Open System → Logs to see why, then try again.",
            )
        }
    }
}

async fn me_get(AxState(state): AxState<Arc<State>>, headers: HeaderMap) -> Response {
    match own_file(&state, &headers) {
        Ok((_, file)) => Json(Store::read(&file).await).into_response(),
        Err(res) => res,
    }
}

async fn me_put(
    AxState(state): AxState<Arc<State>>,
    headers: HeaderMap,
    body: Result<Json<Value>, JsonRejection>,
) -> Response {
    let (name, file) = match own_file(&state, &headers) {
        Ok(f) => f,
        Err(res) => return res,
    };
    // The station default is enforced (B6-34): nobody saves their own, an
    // admin included (an admin's edits go to the default). The file stays.
    if state.layouts.user_layouts_disabled() {
        let message = "This hotspot's layout is set by its owner.";
        let body = json!({ "error": message, "code": DISABLED_CODE });
        return (StatusCode::FORBIDDEN, Json(body)).into_response();
    }
    match body_doc(body) {
        Ok(doc) => save(file, &doc, &name).await,
        Err(res) => res,
    }
}

async fn default_get(AxState(state): AxState<Arc<State>>) -> Json<Option<Doc>> {
    let (here, file) = state.layouts.station_default().await;
    Json(here.or_else(|| file.doc().cloned()))
}

/// Whether everyone sees the station default (B6-31): anyone who may see
/// the dashboard reads it, before choosing which layout to draw.
async fn policy_get(AxState(state): AxState<Arc<State>>) -> Json<Value> {
    Json(json!({ DISABLED_CODE: state.layouts.user_layouts_disabled() }))
}

/// Where the station default comes from (B6-28), for the admin's controls:
/// `here`, `file` or `built_in`; the configured path, and why its file
/// isn't used, when there is one.
async fn default_source(AxState(state): AxState<Arc<State>>, headers: HeaderMap) -> Response {
    if let Err(res) = admin(&state, &headers) {
        return res;
    }
    let (here, file) = state.layouts.station_default().await;
    let source = match (&here, file.doc()) {
        (Some(_), _) => "here",
        (None, Some(_)) => "file",
        (None, None) => "built_in",
    };
    Json(json!({ "source": source, "path": file.path(), "problem": file.problem() }))
        .into_response()
}

/// `Ok` for an admin's session, or the reply that refuses the request.
fn admin(state: &State, headers: &HeaderMap) -> Result<(), Response> {
    let Some(session) = crate::auth::http::current_session(&state.auth, headers) else {
        return Err(signed_out());
    };
    // Every account is an admin today (decision 37); roles with less come
    // with API keys (#183), and they may not change everyone's default.
    if !matches!(session.identity.role, Role::Admin) {
        // coverage: ignore-start every account is an admin until #183
        return Err(error(
            StatusCode::FORBIDDEN,
            "Only an admin can set the default layout.",
        ));
        // coverage: ignore-end
    }
    Ok(())
}

async fn default_put(
    AxState(state): AxState<Arc<State>>,
    headers: HeaderMap,
    body: Result<Json<Value>, JsonRejection>,
) -> Response {
    if let Err(res) = admin(&state, &headers) {
        return res;
    }
    match body_doc(body) {
        Ok(doc) => save(state.layouts.default_file(), &doc, "default").await,
        Err(res) => res,
    }
}

/// *Reset the default* (#426 part B6): remove the one set here, so the
/// config file's or the built-in layout is the default again. No default
/// set is a reset too.
async fn default_delete(AxState(state): AxState<Arc<State>>, headers: HeaderMap) -> Response {
    if let Err(res) = admin(&state, &headers) {
        return res;
    }
    match tokio::fs::remove_file(state.layouts.default_file()).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => {
            tracing::error!(error = %e, "cannot reset the default dashboard layout");
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Could not reset the default layout. Open System → Logs to see why, then try again.",
            )
        }
    }
}

pub mod file;
pub use file::FileDefault;

#[cfg(test)]
mod file_tests;
#[cfg(test)]
mod policy_tests;
#[cfg(test)]
mod tests;
