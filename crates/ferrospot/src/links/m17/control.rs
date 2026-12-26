//! A client for m17-gateway's control service (FerroSpot's patch 0002,
//! #819): HTTP with JSON bodies over the Unix socket that `[Control] Socket`
//! names (`docs/m17-gateway-control.md` in the patched source). Blocking, for
//! a [`super::super::Plan::Call`]; one request per connection.
//!
//! - `PUT /v1/link {"reflector", "module", "when": "idle"}` links or
//!   relinks once no call is on air (m17-gateway holds it until then).
//! - `DELETE /v1/link` unlinks, the same way.
//!
//! Both answer `202` once the request is accepted; the outcome arrives as
//! m17-gateway's `link` message with reason `remote` in the feed.

use std::io::{Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::links::Refusal;

/// How long a request may take: the service answers at once (a change is
/// held inside m17-gateway, not in the request).
const TIMEOUT: Duration = Duration::from_secs(5);

/// Largest answer read: a status is a few hundred bytes.
const MAX_ANSWER: u64 = 64 * 1024;

/// The socket the control service listens on, from a rendered
/// `m17-gateway.ini`: `[Control] Socket` while `Enable=true`.
pub fn socket_in(ini: &str) -> Option<PathBuf> {
    let mut in_control = false;
    let (mut enabled, mut socket) = (false, None);
    for line in ini.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_control = line == "[Control]";
        } else if in_control {
            if let Some(v) = line.strip_prefix("Enable=") {
                enabled = v.eq_ignore_ascii_case("true");
            } else if let Some(v) = line.strip_prefix("Socket=") {
                socket = Some(PathBuf::from(v));
            }
        }
    }
    socket.filter(|_| enabled)
}

/// Whether the control service is up: something accepts on the socket.
pub fn answers(socket: &Path) -> bool {
    UnixStream::connect(socket).is_ok()
}

/// Link (or relink) to `reflector` `module` once no call is on air.
pub fn link(socket: &Path, reflector: &str, module: &str) -> Result<(), Refusal> {
    let body = json!({ "reflector": reflector, "module": module, "when": "idle" }).to_string();
    accepted(request(socket, "PUT", "/v1/link", Some(&body)))
}

/// Unlink once no call is on air: m17-gateway then runs RF only.
pub fn unlink(socket: &Path) -> Result<(), Refusal> {
    accepted(request(socket, "DELETE", "/v1/link", None))
}

const NO_ANSWER: &str = "m17-gateway didn't answer, so nothing was changed. Check that it's running in System, then try again.";

/// The answer as a result: `202` is taken; a refusal of the target (a list
/// that changed since FerroSpot checked it) is the user's to fix (`422`).
fn accepted(answer: std::io::Result<(u16, Value)>) -> Result<(), Refusal> {
    let Ok((status, body)) = answer else {
        return Err(Refusal::new(StatusCode::SERVICE_UNAVAILABLE, NO_ANSWER));
    };
    if status == 202 {
        return Ok(());
    }
    let code = body["error"]["code"].as_str().unwrap_or("");
    let message = body["error"]["message"].as_str().unwrap_or("");
    tracing::warn!("m17-gateway's control service refused a change: {status} {code} {message}");
    match code {
        "unknown_reflector" | "bad_reflector" => Err(Refusal::target(
            "m17-gateway doesn't know that reflector and module, so nothing was changed. Choose a reflector from the list.",
        )),
        _ => Err(Refusal::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "m17-gateway didn't take the change, so nothing was changed. Try again in a moment.",
        )),
    }
}

/// One HTTP/1.1 request; the status and the JSON body of the answer.
fn request(
    socket: &Path,
    method: &str,
    path: &str,
    body: Option<&str>,
) -> std::io::Result<(u16, Value)> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    let body = body.unwrap_or("");
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    let mut answer = Vec::new();
    stream.take(MAX_ANSWER).read_to_end(&mut answer)?;
    parse(&answer).ok_or_else(|| std::io::Error::other("not an HTTP answer"))
}

/// `HTTP/1.1 <status> ...`, headers, then the body (JSON, or nothing).
fn parse(answer: &[u8]) -> Option<(u16, Value)> {
    let text = std::str::from_utf8(answer).ok()?;
    let (head, body) = text.split_once("\r\n\r\n")?;
    let status = head
        .lines()
        .next()?
        .strip_prefix("HTTP/1.")?
        .get(2..5)?
        .parse()
        .ok()?;
    Some((status, serde_json::from_str(body).unwrap_or(Value::Null)))
}

#[cfg(test)]
pub mod fake {
    //! A stand-in for the control service: answers each request with a
    //! canned status and body, and records what it was asked.

    use std::io::{BufRead as _, BufReader, Read as _, Write as _};
    use std::os::unix::net::UnixListener;
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    /// The requests the fake got (`"PUT /v1/link {body}"`).
    pub struct Fake {
        pub got: Arc<Mutex<Vec<String>>>,
    }

    /// Serve `status` and `body` to every request on `socket`.
    pub fn serve(socket: &Path, status: u16, body: &'static str) -> Fake {
        let listener = UnixListener::bind(socket).unwrap();
        let got = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&got);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                // A bare connect (`answers`) sends nothing.
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    continue;
                }
                let mut length = 0;
                loop {
                    let mut header = String::new();
                    if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
                        break;
                    }
                    if let Some(v) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap();
                    }
                }
                let mut content = vec![0; length];
                reader.read_exact(&mut content).unwrap();
                let request = line.split(' ').take(2).collect::<Vec<_>>().join(" ");
                seen.lock()
                    .unwrap()
                    .push(format!("{request} {}", String::from_utf8(content).unwrap()));
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        Fake { got }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_socket_is_read_from_the_control_section_only_while_on() {
        let ini = "[Reflector]\nSocket=/wrong\n\n[Control]\nEnable=true\nSocket=/run/m17-gateway/control.sock\nMode=0600\n";
        assert_eq!(
            socket_in(ini),
            Some(PathBuf::from("/run/m17-gateway/control.sock"))
        );
        assert_eq!(socket_in(&ini.replace("Enable=true", "Enable=false")), None);
        assert_eq!(socket_in("[Reflector]\nName=M17-M17\n"), None);
    }

    #[test]
    fn answers_are_parsed_and_refusals_mapped() {
        assert_eq!(
            parse(b"HTTP/1.1 202 Accepted\r\nContent-Length: 2\r\n\r\n{}"),
            Some((202, json!({})))
        );
        assert_eq!(parse(b"garbage"), None);
        assert_eq!(parse(b"HTTP/1.1 2x2 Odd\r\n\r\n"), None);
        assert!(accepted(Ok((202, Value::Null))).is_ok());
        let unknown = json!({ "error": { "code": "unknown_reflector", "message": "x" } });
        assert_eq!(
            accepted(Ok((404, unknown))).unwrap_err().status,
            StatusCode::UNPROCESSABLE_ENTITY
        );
        let other = json!({ "error": { "code": "bad_request", "message": "x" } });
        assert_eq!(
            accepted(Ok((400, other))).unwrap_err().status,
            StatusCode::SERVICE_UNAVAILABLE
        );
        assert_eq!(
            accepted(Err(std::io::Error::other("closed")))
                .unwrap_err()
                .status,
            StatusCode::SERVICE_UNAVAILABLE
        );
    }

    #[test]
    fn link_and_unlink_ask_for_a_change_when_idle() {
        let dir = std::env::temp_dir().join(format!("fsp-m17ctl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("control.sock");
        let _ = std::fs::remove_file(&socket);
        let f = fake::serve(&socket, 202, "{}");
        assert!(answers(&socket));
        link(&socket, "M17-XOR", "A").unwrap();
        unlink(&socket).unwrap();
        let got = f.got.lock().unwrap().clone();
        assert_eq!(got.len(), 2);
        assert!(got[0].starts_with("PUT /v1/link {"), "{got:?}");
        let body: Value = serde_json::from_str(got[0].trim_start_matches("PUT /v1/link ")).unwrap();
        assert_eq!(
            body,
            json!({ "reflector": "M17-XOR", "module": "A", "when": "idle" })
        );
        assert_eq!(got[1], "DELETE /v1/link ");
        assert!(!answers(&dir.join("nobody.sock")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
