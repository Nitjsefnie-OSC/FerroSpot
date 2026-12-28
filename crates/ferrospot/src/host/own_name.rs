//! The hotspot's own host name, allowed by the `Host` check by default
//! (decision 127, #444).
//!
//! The name is the one the kernel reports, `/proc/sys/kernel/hostname`. In
//! the shipped setup (rootless Podman, `Network=host`) that is the Pi's own
//! name: with host networking the container shares the host's UTS namespace,
//! or starts with a copy of the host's name, depending on the engine.
//! `scripts/smoke-test.sh` checks it on the built image.
//!
//! Only that name counts, never one a request brings along. A rebinding
//! attack re-points the attacker's own domain, so it can't make a browser
//! send this name. If the name can't be read, or isn't a plain host name,
//! nothing extra is allowed.

use std::path::Path;

use super::Entry;

/// The host name from `<proc_root>/sys/kernel/hostname`, lowercase, or
/// `None` when it can't be read or isn't a valid host name. `localhost` is
/// `None` too: it is allowed anyway and says nothing about this host.
pub fn read(proc_root: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(proc_root.join("sys/kernel/hostname")).ok()?;
    let name = raw.trim().to_ascii_lowercase();
    let ok = !name.is_empty()
        && name != "localhost"
        && name.len() <= 253
        && name.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                && !l.starts_with('-')
                && !l.ends_with('-')
        });
    ok.then_some(name)
}

/// The `Host` entries a host name (from [`read`]) adds on the listen `port`:
/// the name itself and, for a name without dots, `<name>.local` (mDNS).
///
/// Two kinds of name add nothing:
/// - one that looks like a container ID (12 or 64 hex digits). That is the
///   name a container gets without host networking, so it isn't the host's.
/// - one whose last label is a number. A browser reads such a name as an IP
///   address.
pub(super) fn entries(name: &str, port: u16) -> Vec<Entry> {
    let name = name.to_ascii_lowercase();
    let numeric_end = name
        .rsplit('.')
        .next()
        .is_some_and(|l| l.bytes().all(|b| b.is_ascii_digit()));
    if looks_like_container_id(&name) || numeric_end || name == "localhost" {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(2);
    if !name.contains('.') {
        out.push((format!("{name}.local"), Some(port)));
    }
    out.push((name, Some(port)));
    out
}

fn looks_like_container_id(name: &str) -> bool {
    matches!(name.len(), 12 | 64) && name.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;
    use std::path::PathBuf;
    use std::sync::Arc;

    use axum::Router;
    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use axum::routing::get;
    use tower::ServiceExt as _;

    use super::super::{Allowlist, ViaTls, check};
    use super::*;

    /// A fake `/proc` whose hostname file holds `hostname`.
    fn fake_proc(tag: &str, hostname: &str) -> PathBuf {
        // Tests run in parallel: every call gets a directory of its own.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("fsp-own-name-{tag}-{}-{n}", std::process::id()));
        std::fs::create_dir_all(root.join("sys/kernel")).unwrap();
        std::fs::write(root.join("sys/kernel/hostname"), hostname).unwrap();
        root
    }

    fn listen(s: &str) -> SocketAddr {
        s.parse().unwrap()
    }

    /// The allowlist as `main` builds it: listening on every interface, with
    /// the name read from a fake `/proc`.
    fn allowlist(tag: &str, hostname: &str, extra: &str) -> Allowlist {
        let proc_root = fake_proc(tag, hostname);
        let addr = listen("0.0.0.0:8080");
        let a = Allowlist::new(addr, extra).with_own_name(addr.port(), read(&proc_root).as_deref());
        let _ = std::fs::remove_dir_all(proc_root);
        a
    }

    #[test]
    fn reads_and_normalises_the_kernel_host_name() {
        for (raw, want) in [
            ("hotspot\n", Some("hotspot")),
            ("HotSpot-2\n", Some("hotspot-2")),
            ("pi.example.org", Some("pi.example.org")),
            ("", None),
            ("\n", None),
            ("localhost\n", None),
            ("bad_name\n", None),
            ("-x\n", None),
            ("x-\n", None),
            ("a..b\n", None),
            ("two words\n", None),
            ("evil.example/x\n", None),
            ("host:8080\n", None),
        ] {
            let root = fake_proc("read", raw);
            assert_eq!(read(&root).as_deref(), want, "{raw:?}");
            let _ = std::fs::remove_dir_all(root);
        }
        let long = "a".repeat(64);
        let root = fake_proc("read-long", &long);
        assert_eq!(read(&root), None);
        let _ = std::fs::remove_dir_all(&root);
        // No file at all.
        assert_eq!(read(&root), None);
    }

    #[test]
    fn own_name_and_dot_local_are_allowed_on_the_listen_port() {
        let a = allowlist("own", "HotSpot\n", "");
        for ok in [
            "hotspot:8080",
            "hotspot.local:8080",
            "HOTSPOT.Local:8080",
            "localhost:8080",
            "127.0.0.1:8080",
        ] {
            assert!(a.allows(ok, false), "{ok}");
        }
        // The static list holds over TLS as well.
        assert!(a.allows("hotspot.local:8080", true));
        for bad in [
            "hotspot.local:9090",
            "hotspot",
            "hotspot.local",
            "hotspot.lan:8080",
            "hotspot.local.evil.example:8080",
            "hotspot.evil.example:8080",
            "evil.example:8080",
            "evil-hotspot:8080",
            "xhotspot.local:8080",
            "other.local:8080",
            "local:8080",
            ".local:8080",
            "0.0.0.0:8080",
        ] {
            assert!(!a.allows(bad, false), "{bad}");
        }
        assert!(!a.allows_any());
    }

    #[test]
    fn omitted_port_stands_for_the_listen_port_only_on_80() {
        let addr = listen("0.0.0.0:80");
        let a = Allowlist::new(addr, "").with_own_name(addr.port(), Some("hotspot"));
        assert!(a.allows("hotspot.local", false));
        assert!(a.allows("hotspot", false));
        assert!(!a.allows("hotspot.local:8080", false));
        assert!(!a.allows("other.local", false));
    }

    #[test]
    fn allowed_hosts_setting_adds_to_the_defaults() {
        let a = allowlist("extra", "hotspot\n", "10.0.0.50, radio.example.org");
        for ok in [
            "hotspot:8080",
            "hotspot.local:8080",
            "10.0.0.50:8080",
            "radio.example.org",
            "127.0.0.1:8080",
        ] {
            assert!(a.allows(ok, false), "{ok}");
        }
        assert!(!a.allows("evil.example:8080", false));
        assert!(!a.allows("10.0.0.51:8080", false));
    }

    #[test]
    fn a_name_that_cannot_be_read_adds_nothing() {
        // An invalid name, an empty file and a missing file.
        for (tag, raw) in [("bad", "bad_name\n"), ("empty", ""), ("lh", "localhost\n")] {
            let a = allowlist(tag, raw, "");
            for bad in [
                "bad_name:8080",
                "bad_name.local:8080",
                ".local:8080",
                "local:8080",
                "localhost.local:8080",
                "hotspot.local:8080",
            ] {
                assert!(!a.allows(bad, false), "{raw:?} {bad}");
            }
            assert!(a.allows("localhost:8080", false));
        }
        let addr = listen("0.0.0.0:8080");
        let none = Allowlist::new(addr, "").with_own_name(addr.port(), None);
        assert!(!none.allows("hotspot.local:8080", false));
        assert!(none.allows("127.0.0.1:8080", false));
    }

    #[test]
    fn container_ids_and_numeric_names_add_nothing() {
        let id64 = "0123456789abcdef".repeat(4);
        for name in [
            "3f9c2a7b10de",
            "3F9C2A7B10DE",
            id64.as_str(),
            "1.2.3.4",
            "10",
            "pi.7",
        ] {
            assert_eq!(entries(name, 8080), Vec::new(), "{name}");
        }
        // Hex-looking names of another length are ordinary names.
        assert_eq!(entries("cafe", 8080).len(), 2);
        assert_eq!(entries("deadbeef", 8080).len(), 2);
        assert_eq!(entries("localhost", 8080), Vec::new());
    }

    #[test]
    fn a_dotted_name_gets_no_dot_local_form() {
        assert_eq!(
            entries("Pi.Example.org", 8080),
            vec![("pi.example.org".to_owned(), Some(8080))]
        );
        assert_eq!(
            entries("hotspot.local", 8080),
            vec![("hotspot.local".to_owned(), Some(8080))]
        );
        let addr = listen("0.0.0.0:8080");
        let a = Allowlist::new(addr, "").with_own_name(addr.port(), Some("pi.example.org"));
        assert!(a.allows("pi.example.org:8080", false));
        assert!(!a.allows("pi.example.org.local:8080", false));
        assert!(!a.allows("pi.local:8080", false));
        assert!(!a.allows("pi:8080", false));
        assert!(!a.allows("example.org:8080", false));
    }

    fn app(hostname: &str, extra: &str) -> Router {
        let allow = Arc::new(allowlist("mw", hostname, extra));
        Router::new()
            .route("/api/v1/config", get(|| async { "config" }))
            .layer(axum::middleware::from_fn_with_state(allow, check))
    }

    async fn status(app: Router, host: &str, tls: bool) -> StatusCode {
        let mut req = Request::get("/api/v1/config")
            .header(header::HOST, host)
            .body(Body::empty())
            .unwrap();
        if tls {
            req.extensions_mut().insert(ViaTls);
        }
        app.oneshot(req).await.unwrap().status()
    }

    #[tokio::test]
    async fn middleware_passes_the_own_name_and_still_refuses_a_foreign_one() {
        let app = app("hotspot\n", "10.0.0.50");
        for ok in ["hotspot:8080", "hotspot.local:8080", "10.0.0.50:8080"] {
            assert_eq!(status(app.clone(), ok, false).await, StatusCode::OK, "{ok}");
        }
        assert_eq!(
            status(app.clone(), "hotspot.local:8080", true).await,
            StatusCode::OK
        );
        for bad in [
            "evil.example:8080",
            "hotspot.local.evil.example:8080",
            "other.local:8080",
            "hotspot.local:1",
        ] {
            assert_eq!(
                status(app.clone(), bad, false).await,
                StatusCode::FORBIDDEN,
                "{bad}"
            );
        }
    }

    #[tokio::test]
    async fn middleware_adds_nothing_for_an_unreadable_name() {
        let app = app("", "");
        for bad in ["hotspot.local:8080", ".local:8080", "evil.example:8080"] {
            assert_eq!(
                status(app.clone(), bad, false).await,
                StatusCode::FORBIDDEN,
                "{bad}"
            );
        }
        assert_eq!(status(app, "localhost:8080", false).await, StatusCode::OK);
    }
}
