//! The config's default layout file (#426 part B6b): the checks on a file,
//! and the precedence, source and health row through the router.

use axum::http::StatusCode;
use serde_json::{Value, json};

use super::file::{FILE_LIMIT, Problem, load, parse_file, read};
use super::tests::{app_in, delete, full, get, put, send};
use super::*;
use crate::apply::tests::{EXAMPLE, TempLayout};

fn wrapped(layout: &Value) -> Vec<u8> {
    let w = json!({ "kind": "ferrospot-layout", "exported": "2026-12-26T16:05:00Z", "ferrospot": "0.1.0", "layout": layout });
    serde_json::to_vec_pretty(&w).unwrap()
}

#[test]
fn an_export_or_a_bare_layout_is_read_and_anything_else_says_why_not() {
    let doc = parse(full()).unwrap();
    assert_eq!(parse_file(&wrapped(&full())), Ok(doc.clone()));
    assert_eq!(parse_file(full().to_string().as_bytes()), Ok(doc));
    // A version 1 layout still reads (the web app lays it out, NFR-12).
    let v1 = parse_file(br#"{"version":1,"desktop":{"order":["now"],"hidden":[]}}"#).unwrap();
    assert_eq!(v1.version, VERSION_ORDER);

    let cases: [(&[u8], Problem); 9] = [
        (b"{ not json", Problem::NotLayout),
        (b"[1, 2]", Problem::NotLayout),
        (
            br#"{"kind":"something-else","layout":{"version":2}}"#,
            Problem::NotLayout,
        ),
        (br#"{"kind":"ferrospot-layout"}"#, Problem::NotLayout),
        (br#"{"desktop":null}"#, Problem::NotLayout),
        (br#"{"version":"2"}"#, Problem::NotLayout),
        (
            br#"{"kind":"ferrospot-layout","layout":{"version":3}}"#,
            Problem::Newer,
        ),
        (
            br#"{"version":2,"desktop":{"order":[],"hidden":[]}}"#,
            Problem::Damaged,
        ),
        (br#"{"version":0}"#, Problem::Damaged),
    ];
    for (text, want) in cases {
        assert_eq!(
            parse_file(text),
            Err(want),
            "{}",
            String::from_utf8_lossy(text)
        );
    }
    // Past 64 KiB it isn't parsed at all.
    let mut big = full().to_string().into_bytes();
    big.resize(usize::try_from(FILE_LIMIT).unwrap() + 1, b' ');
    assert_eq!(parse_file(&big), Err(Problem::NotLayout));
}

#[test]
fn a_file_that_cannot_be_read_is_named_and_logged_and_never_fatal() {
    crate::app::security_tests::capture_logs();
    let t = TempLayout::new("layout-file-read");
    let file = t.root.join("layout.json");
    let path = file.to_str().unwrap();
    assert_eq!(load(path), Err(Problem::NotFound));
    assert_eq!(
        load("config/layout.json"),
        Err(Problem::Unreadable),
        "relative"
    );
    assert_eq!(load("/config/../etc/passwd"), Err(Problem::Unreadable));
    assert_eq!(
        load(t.root.to_str().unwrap()),
        Err(Problem::Unreadable),
        "a directory"
    );
    // A huge file is read only up to the cap.
    std::fs::write(&file, vec![b' '; usize::try_from(FILE_LIMIT).unwrap() * 2]).unwrap();
    assert_eq!(load(path), Err(Problem::NotLayout));
    // A path through a file can't be opened at all (not a directory).
    let through = file.join("x.json");
    assert_eq!(load(through.to_str().unwrap()), Err(Problem::Unreadable));

    assert_eq!(read(None), FileDefault::Unset);
    assert_eq!(read(Some("x.json")).problem(), Some(Problem::Unreadable));
    assert!(crate::app::security_tests::take_logs().contains("can't be read"));
    let bad = read(Some(path));
    assert_eq!(
        (bad.path(), bad.problem(), bad.doc()),
        (Some(path), Some(Problem::NotLayout), None)
    );
    let logs = crate::app::security_tests::take_logs();
    assert!(
        logs.contains("not a FerroSpot layout") && logs.contains(path),
        "{logs}"
    );

    std::fs::write(&file, wrapped(&full())).unwrap();
    let ok = read(Some(path));
    assert_eq!(
        (ok.doc(), ok.problem()),
        (Some(&parse(full()).unwrap()), None)
    );
    assert!(crate::app::security_tests::take_logs().contains("from the config"));
}

/// A layout other than [`full`]: what the config file holds, as sent.
fn shipped() -> Value {
    json!({
        "version": 2,
        "desktop": null,
        "desktop_narrow": null,
        "tablet": null,
        "phone": { "pages": [["now"]], "hidden": ["activity"] },
        "folded": null,
    })
}

/// A temporary hotspot whose config names `layout.json` holding `text`
/// (`None`: no such file).
fn with_file(tag: &str, text: Option<&[u8]>) -> (TempLayout, String) {
    let t = TempLayout::new(tag);
    let file = t.root.join("layout.json");
    if let Some(text) = text {
        std::fs::write(&file, text).unwrap();
    }
    let path = file.to_str().unwrap().to_owned();
    std::fs::create_dir_all(t.paths.config.parent().unwrap()).unwrap();
    let config = format!("{EXAMPLE}\n[dashboard]\ndefault_layout = \"{path}\"\n");
    std::fs::write(&t.paths.config, config).unwrap();
    (t, path)
}

#[tokio::test]
async fn the_file_is_the_default_until_an_admin_sets_one_and_comes_back_on_reset() {
    let (t, path) = with_file("layout-file-default", Some(&wrapped(&shipped())));
    let a = app_in(t).await;
    let (c, x) = (Some(a.cookie.as_str()), Some(a.csrf.as_str()));
    let source = || async { send(&a.app, get(SOURCE_PATH, c)).await };

    assert_eq!(send(&a.app, get(DEFAULT_PATH, None)).await.1, shipped());
    assert_eq!(
        source().await,
        (
            StatusCode::OK,
            json!({ "source": "file", "path": path, "problem": null })
        )
    );
    // An account's own layout isn't touched by the key.
    assert_eq!(send(&a.app, get(ME_PATH, c)).await.1, Value::Null);

    // Set here: it comes first.
    let set = send(&a.app, put(DEFAULT_PATH, c, x, full().to_string())).await;
    assert_eq!(set.0, StatusCode::NO_CONTENT);
    assert_eq!(send(&a.app, get(DEFAULT_PATH, None)).await.1, full());
    assert_eq!(source().await.1["source"], "here");

    // Reset: the file's again.
    let reset = send(&a.app, delete(DEFAULT_PATH, c, x)).await;
    assert_eq!(reset.0, StatusCode::NO_CONTENT);
    assert_eq!(send(&a.app, get(DEFAULT_PATH, None)).await.1, shipped());
    assert_eq!(source().await.1["source"], "file");

    // The file's health is fine: no row.
    let health = send(&a.app, get("/api/v1/health", c)).await.1;
    assert!(health.get("default_layout").is_none(), "{health}");
    // The source is an admin's only.
    assert_eq!(
        send(&a.app, get(SOURCE_PATH, None)).await.0,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn a_bad_file_falls_back_to_the_built_in_layout_with_a_health_warning() {
    for (tag, text, problem) in [
        ("layout-file-missing", None, "not_found"),
        ("layout-file-newer", Some(&br#"{"version":3}"#[..]), "newer"),
        (
            "layout-file-damaged",
            Some(&br#"{"version":2,"phone":{"pages":[["A"]],"hidden":[]}}"#[..]),
            "damaged",
        ),
    ] {
        let (t, path) = with_file(tag, text);
        let a = app_in(t).await;
        let c = Some(a.cookie.as_str());
        assert_eq!(
            send(&a.app, get(DEFAULT_PATH, None)).await,
            (StatusCode::OK, Value::Null),
            "{tag}"
        );
        assert_eq!(
            send(&a.app, get(SOURCE_PATH, c)).await.1,
            json!({ "source": "built_in", "path": path, "problem": problem }),
            "{tag}"
        );
        // Signed in: the path and the reason; a viewer: the reason only.
        let health = send(&a.app, get("/api/v1/health", c)).await.1;
        assert_eq!(health["status"], "ok", "{tag}: it still runs");
        assert_eq!(
            health["default_layout"],
            json!({ "problem": problem, "path": path }),
            "{tag}"
        );
        let viewer = send(&a.app, get("/api/v1/health", None)).await.1;
        assert_eq!(
            viewer["default_layout"],
            json!({ "problem": problem }),
            "{tag}"
        );
    }
}

#[tokio::test]
async fn without_the_key_the_default_is_built_in() {
    let a = app_in(TempLayout::new("layout-file-unset")).await;
    assert_eq!(
        send(&a.app, get(SOURCE_PATH, Some(&a.cookie))).await.1,
        json!({ "source": "built_in", "path": null, "problem": null })
    );
}
