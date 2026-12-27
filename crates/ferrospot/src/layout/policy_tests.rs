//! `[dashboard] disable_user_layouts` (#426 part B6c): off when not set;
//! while on, everyone sees the station default, `PUT /api/v1/me/layout` is
//! refused with `user_layouts_disabled`, and the saved layouts stay for when
//! it goes off again.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use serde_json::{Value, json};

use super::tests::{Signed, app_in, full, get, put, send};
use super::*;
use crate::apply::tests::{EXAMPLE, TempLayout};

fn config(on: bool) -> String {
    format!("{EXAMPLE}\n[dashboard]\ndisable_user_layouts = {on}\n")
}

/// Apply `text` the way Settings does, so the key is read as in use.
async fn apply(a: &Signed, text: String) {
    let req = Request::put("/api/v1/config")
        .header(header::CONTENT_TYPE, "application/toml")
        .header(header::COOKIE, &a.cookie)
        .header("x-csrf-token", &a.csrf)
        .body(Body::from(text))
        .unwrap();
    let (status, body) = send(&a.app, req).await;
    assert_eq!(
        (status, &body["applied"]),
        (StatusCode::OK, &json!(true)),
        "{body}"
    );
}

fn policy(disabled: bool) -> (StatusCode, Value) {
    (StatusCode::OK, json!({ "user_layouts_disabled": disabled }))
}

#[test]
fn the_key_is_off_when_not_set_and_left_out_when_off() {
    let d = ferrospot_config::load_toml(EXAMPLE).unwrap().dashboard;
    assert!(!d.disable_user_layouts);
    assert!(d.is_unset(), "off adds nothing to a saved config");
    let on = ferrospot_config::load_toml(&config(true))
        .unwrap()
        .dashboard;
    assert!(on.disable_user_layouts);
    assert!(!on.is_unset());
    let off = ferrospot_config::load_toml(&config(false))
        .unwrap()
        .dashboard;
    assert_eq!(off, d);

    let store = Store::new(std::env::temp_dir());
    assert!(!store.user_layouts_disabled());
    store.configure(&on);
    assert!(store.user_layouts_disabled());
    store.configure(&d);
    assert!(!store.user_layouts_disabled());
}

#[tokio::test]
async fn off_when_not_set_everyone_keeps_their_own() {
    let a = app_in(TempLayout::new("layout-policy-off")).await;
    let (c, x) = (Some(a.cookie.as_str()), Some(a.csrf.as_str()));
    // Viewers read the policy too: it decides which layout they draw.
    assert_eq!(send(&a.app, get(POLICY_PATH, None)).await, policy(false));
    assert_eq!(send(&a.app, get(POLICY_PATH, c)).await, policy(false));
    let saved = send(&a.app, put(ME_PATH, c, x, full().to_string())).await;
    assert_eq!(saved.0, StatusCode::NO_CONTENT);

    // Anonymous view off: the policy needs a session, like the default.
    a.auth.set_anonymous_view(false);
    assert_eq!(
        send(&a.app, get(POLICY_PATH, None)).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(send(&a.app, get(POLICY_PATH, c)).await, policy(false));
}

#[tokio::test]
async fn on_the_default_is_enforced_and_own_layouts_come_back_when_off() {
    let t = TempLayout::new("layout-policy-on");
    std::fs::create_dir_all(t.paths.config.parent().unwrap()).unwrap();
    std::fs::write(&t.paths.config, config(false)).unwrap();
    let a = app_in(t).await;
    let (c, x) = (Some(a.cookie.as_str()), Some(a.csrf.as_str()));
    let saved = send(&a.app, put(ME_PATH, c, x, full().to_string())).await;
    assert_eq!(saved.0, StatusCode::NO_CONTENT);

    apply(&a, config(true)).await;
    assert_eq!(send(&a.app, get(POLICY_PATH, None)).await, policy(true));
    assert_eq!(send(&a.app, get(POLICY_PATH, c)).await, policy(true));

    // Nobody saves their own, an admin included, with a code to tell why.
    let refused = send(&a.app, put(ME_PATH, c, x, full().to_string())).await;
    assert_eq!(
        refused,
        (
            StatusCode::FORBIDDEN,
            json!({ "error": "This hotspot's layout is set by its owner.", "code": DISABLED_CODE })
        )
    );
    // Still signed-in only, and the session checks come first.
    assert_eq!(
        send(&a.app, put(ME_PATH, None, None, full().to_string()))
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    // The saved layout is kept, not deleted.
    assert_eq!(send(&a.app, get(ME_PATH, c)).await.1, full());

    // An admin's edits change the station default, which everyone reads.
    let cell = json!({ "id": "activity", "x": 0, "y": 0, "w": 12, "h": 17 });
    let default = json!({ "version": 2, "desktop": { "items": [cell], "hidden": [] } });
    let set = send(&a.app, put(DEFAULT_PATH, c, x, default.to_string())).await;
    assert_eq!(set.0, StatusCode::NO_CONTENT);
    let seen = send(&a.app, get(DEFAULT_PATH, None)).await.1;
    assert_eq!(seen["desktop"]["items"][0]["w"], 12);

    // Off again: the account's own layout is back, unchanged, and saves.
    apply(&a, config(false)).await;
    assert_eq!(send(&a.app, get(POLICY_PATH, None)).await, policy(false));
    assert_eq!(send(&a.app, get(ME_PATH, c)).await.1, full());
    let again = send(&a.app, put(ME_PATH, c, x, full().to_string())).await;
    assert_eq!(again.0, StatusCode::NO_CONTENT);
}
