//! What an anonymous viewer sees (decision 53, #228): the read-only
//! dashboard, without what only the owner should see.
//!
//! The status snapshot keeps calls, modes, frequencies, network names and
//! their login states, but loses the HAT ID EEPROM's `uuid` (#751, one
//! board's own id; the product and vendor stay) and where things are: the
//! modem's device path,
//! bus, SPI device or UDP port and address, and each DMR network's master
//! address and port (a private master's LAN address, for instance), and the
//! check of the station's IDs against `RadioID` (#441), which says which
//! settings have a mistake, as the config status does. The YSF and M17
//! reflector links name only the reflector (and M17's module), so they stay.
//! The typed stream
//! loses its `config` (which settings have mistakes), `apply` (what was
//! changed) and `log` events, and its `gps` event and snapshot part carry
//! the position only as precisely as `[gps] location_precision` allows.
//!
//! `health` keeps `under_voltage` (#443): it tells only that the hotspot is a
//! Raspberry Pi whose supply dipped, nothing about where it is or how it is
//! set up, and a visitor told the hotspot is flaky deserves the reason. It
//! keeps `clock_synced` (#442) for the same reason: it tells only that the
//! host's clock isn't set yet. Its `default_layout` (#426 part B6b) keeps
//! the reason a configured layout file isn't used, and loses the file's
//! path.
//!
//! The host's IP addresses (#972) go only to the hotspot's own kiosk
//! ([`is_local`]) and to signed-in users (decision 145): a viewer on one
//! network, or on the internet behind a proxy, would learn the others and
//! the box's global IPv6 address.

use std::convert::Infallible;

use axum::Extension;
use axum::extract::FromRequestParts;
use axum::http::header::{self, HeaderName};
use axum::http::request::Parts;
use serde_json::Value;

use super::Principal;
use crate::stream::Kind;

/// Whether the request is an anonymous viewer's.
pub fn is_viewer(principal: Option<&Extension<Principal>>) -> bool {
    matches!(principal, Some(Extension(Principal::Viewer)))
}

/// Whether a viewer may get typed stream events of `kind`.
pub const fn may_see(kind: Kind) -> bool {
    !matches!(kind, Kind::Config | Kind::Apply | Kind::Log)
}

fn remove(v: &mut Value, key: &str) {
    if let Some(map) = v.as_object_mut() {
        map.remove(key);
    }
}

/// Whether a request comes from the hotspot itself: its own kiosk
/// (decision 145). The resolved client ([`crate::proxy::Resolved`], never
/// the raw socket peer) is loopback, the request names no proxy hop
/// (`Forwarded`, `X-Forwarded-For`, `Via`: a same-host proxy that isn't
/// trusted would make everyone loopback), and it isn't for `[web]
/// public_url`'s host.
pub fn is_local(parts: &Parts) -> bool {
    let resolved = crate::proxy::Resolved::of(&parts.extensions);
    let proxied = [header::FORWARDED, header::VIA]
        .iter()
        .chain([&HeaderName::from_static("x-forwarded-for")])
        .any(|h| parts.headers.contains_key(h));
    let public = parts
        .extensions
        .get::<crate::host::Authority>()
        .is_some_and(|a| resolved.is_public_host(&a.host));
    resolved.client.is_some_and(|a| a.is_loopback()) && !proxied && !public
}

/// [`is_local`] as an extractor.
#[derive(Debug, Clone, Copy)]
pub struct Local(pub bool);

impl<S: Send + Sync> FromRequestParts<S> for Local {
    type Rejection = Infallible;

    fn from_request_parts(
        parts: &mut Parts,
        _: &S,
    ) -> impl Future<Output = Result<Self, Infallible>> + Send {
        std::future::ready(Ok(Self(is_local(parts))))
    }
}

/// Remove the owner-only fields from a status snapshot, or from the typed
/// stream's `modem` event, which has the same `modem` and `station` keys.
/// The host's `addresses` (#972) stay only for the local kiosk (`local`,
/// decision 145).
pub fn redact_status(v: &mut Value, local: bool) {
    if !local {
        remove(v, "addresses");
    }
    if let Some(modem) = v.get_mut("modem") {
        remove(modem, "port");
        remove(modem, "address");
    }
    if let Some(hat) = v.get_mut("hat") {
        remove(hat, "uuid");
    }
    if let Some(station) = v.get_mut("station") {
        remove(station, "modem_port");
        remove(station, "radioid");
        if let Some(networks) = station
            .get_mut("dmr")
            .and_then(|d| d.get_mut("networks"))
            .and_then(Value::as_array_mut)
        {
            for network in networks {
                remove(network, "address");
                remove(network, "port");
            }
        }
    }
}

/// System health's `default_layout` (#426 part B6b) for a viewer: the
/// reason only, not the path inside the container.
pub fn redact_default_layout(v: &mut Value) {
    remove(v, "path");
}

/// A `health` event's or snapshot part's data for a viewer.
fn redact_health(v: &mut Value) {
    if let Some(d) = v.get_mut("default_layout") {
        redact_default_layout(d);
    }
}

/// The typed stream's `snapshot` data for a viewer: the status, GPS and
/// health redacted, without the config status and logs.
pub fn redact_snapshot(v: &mut Value, local: bool) {
    if let Some(status) = v.get_mut("status") {
        redact_status(status, local);
    }
    if let Some(health) = v.get_mut("health") {
        redact_health(health);
    }
    if let Some(gps) = v.get_mut("gps") {
        crate::gps::redact(gps);
    }
    remove(v, "config");
    remove(v, "logs");
}

/// [`redact_snapshot`] on serialised data; unreadable data becomes `{}`.
pub fn snapshot_data(data: &str, local: bool) -> String {
    let mut v: Value = serde_json::from_str(data).unwrap_or_default();
    redact_snapshot(&mut v, local);
    v.to_string()
}

/// A typed stream event's data for a viewer: `None` for a kind viewers
/// don't get, the `modem` event redacted, anything else as it is.
pub fn event_data(kind: Kind, data: &str, local: bool) -> Option<String> {
    if !may_see(kind) {
        return None;
    }
    if kind == Kind::Gps {
        return Some(crate::gps::viewer_data(data));
    }
    if !matches!(kind, Kind::Modem | Kind::Health) {
        return Some(data.to_owned());
    }
    let mut v: Value = serde_json::from_str(data).unwrap_or_default();
    if kind == Kind::Health {
        redact_health(&mut v);
    } else {
        redact_status(&mut v, local);
    }
    Some(v.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn status() -> Value {
        json!({
            "connected": true,
            "modem": { "firmware": "MMDVM_HS", "connection": "udp", "port": "3334", "address": "192.168.1.9" },
            "station": {
                "dmr_id": 3_131_234,
                "modem": "serial",
                "modem_port": "/dev/ttyAMA0",
                "dmr": { "color_code": 1, "slots": [2], "networks": [
                    { "name": "BM", "enabled": true, "address": "10.0.0.5", "port": 62031, "id": 313_123_401 }
                ] },
                "radioid": { "callsign": "N0CLL", "ids": [{ "id": 3_131_234, "result": "other", "listed": "N0CALL" }] }
            },
            "last_heard": [{ "from": "N0CALL" }]
        })
    }

    #[test]
    fn the_status_loses_paths_and_addresses_only() {
        let mut v = status();
        redact_status(&mut v, false);
        assert_eq!(
            v,
            json!({
                "connected": true,
                "modem": { "firmware": "MMDVM_HS", "connection": "udp" },
                "station": {
                    "dmr_id": 3_131_234,
                    "modem": "serial",
                    "dmr": { "color_code": 1, "slots": [2], "networks": [
                        { "name": "BM", "enabled": true, "id": 313_123_401 }
                    ] }
                },
                "last_heard": [{ "from": "N0CALL" }]
            })
        );
        // Nothing to remove: unchanged.
        let mut bare = json!({ "connected": false, "station": { "dmr_id": 1, "dmr": null } });
        let before = bare.clone();
        redact_status(&mut bare, false);
        assert_eq!(bare, before);
        let mut odd = json!({ "modem": 5, "station": "x" });
        redact_status(&mut odd, false);
        assert_eq!(odd, json!({ "modem": 5, "station": "x" }));
    }

    #[test]
    fn an_m17_hotspot_loses_the_spi_device_and_keeps_its_reflector() {
        // m17-gateway's link names a reflector and module, never an address
        // or port (#275), so a viewer sees it whole, as YSFGateway's.
        let link = json!({ "action": "linking", "reason": "established", "reflector": "M17-M17", "module": "C", "since": "t" });
        // The HAT ID EEPROM (#751) keeps the board and loses its UUID.
        let board = json!({ "product": "SX1255 HAT rev A", "product_id": "0x1255", "vendor": "M17 Foundation" });
        let mut hat = board.clone();
        hat["uuid"] = json!("00000000-0000-4000-8000-000000001255");
        let mut v = json!({
            "modem": { "firmware": "SX1255", "connection": "spi", "port": "/dev/spidev0.0" },
            "hat": hat,
            "m17_gateway": link,
        });
        redact_status(&mut v, false);
        assert_eq!(
            v,
            json!({ "modem": { "firmware": "SX1255", "connection": "spi" }, "hat": board, "m17_gateway": link })
        );
        let mut odd = json!({ "hat": "x" });
        redact_status(&mut odd, false);
        assert_eq!(odd, json!({ "hat": "x" }));
        let event = json!({ "ysf_link": null, "dmr_networks": {}, "ysf_gateway": null, "m17_gateway": link }).to_string();
        assert_eq!(event_data(Kind::Link, &event, false), Some(event));
    }

    #[test]
    fn the_snapshot_loses_config_and_logs() {
        let data = json!({ "status": status(), "config": { "valid": false }, "logs": ["x"], "services": [] })
            .to_string();
        let v: Value = serde_json::from_str(&snapshot_data(&data, false)).unwrap();
        assert!(v.get("config").is_none() && v.get("logs").is_none());
        assert!(v["status"]["station"].get("modem_port").is_none());
        assert_eq!(v["services"], json!([]));
        assert_eq!(snapshot_data("not json", false), "null");
    }

    #[test]
    fn events_viewers_get() {
        for kind in [Kind::Config, Kind::Apply, Kind::Log] {
            assert!(event_data(kind, "{}", true).is_none(), "{kind:?}");
        }
        for kind in [Kind::Call, Kind::Link, Kind::Service, Kind::Health] {
            assert_eq!(
                event_data(kind, "{\"a\":1}", false).as_deref(),
                Some("{\"a\":1}")
            );
        }
        let health = json!({ "status": "ok", "broker_connected": true, "under_voltage": "seen" });
        assert_eq!(
            event_data(Kind::Health, &health.to_string(), false),
            Some(health.to_string())
        );
        // A default layout file that isn't used (#426 part B6b): the
        // reason, not the path, in the event and in the snapshot.
        let bad = json!({ "status": "ok", "default_layout": { "problem": "newer", "path": "/config/x.json" } });
        let want = json!({ "status": "ok", "default_layout": { "problem": "newer" } }).to_string();
        assert_eq!(
            event_data(Kind::Health, &bad.to_string(), false),
            Some(want)
        );
        let snap: Value =
            serde_json::from_str(&snapshot_data(&json!({ "health": bad }).to_string(), false))
                .unwrap();
        assert_eq!(
            snap["health"]["default_layout"],
            json!({ "problem": "newer" })
        );
        let modem =
            json!({ "mode": "idle", "modem": status()["modem"], "station": status()["station"] });
        let v: Value =
            serde_json::from_str(&event_data(Kind::Modem, &modem.to_string(), false).unwrap())
                .unwrap();
        assert!(v["modem"].get("address").is_none());
        assert!(
            v["station"].get("radioid").is_none(),
            "the ID check is the owner's"
        );
        assert_eq!(v["mode"], "idle");
    }

    #[test]
    fn addresses_stay_for_the_local_kiosk_only() {
        let list = json!([{ "name": "eth0", "ipv4": "192.168.1.20" }]);
        let status = json!({ "host": "ferro-cm4", "addresses": list });
        let mut away = status.clone();
        redact_status(&mut away, false);
        assert_eq!(away, json!({ "host": "ferro-cm4" }));
        let mut here = status.clone();
        redact_status(&mut here, true);
        assert_eq!(here, status);
        let modem = json!({ "mode": "idle", "addresses": list }).to_string();
        let away: Value =
            serde_json::from_str(&event_data(Kind::Modem, &modem, false).unwrap()).unwrap();
        assert!(away.get("addresses").is_none());
        assert_eq!(event_data(Kind::Modem, &modem, true), Some(modem));
        let snap = json!({ "status": status }).to_string();
        let away: Value = serde_json::from_str(&snapshot_data(&snap, false)).unwrap();
        assert!(away["status"].get("addresses").is_none());
        let here: Value = serde_json::from_str(&snapshot_data(&snap, true)).unwrap();
        assert_eq!(here["status"]["addresses"], list);
    }

    fn local(peer: &str, headers: &[(&str, &str)], authority: Option<&str>) -> bool {
        let mut req = axum::http::Request::builder();
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let (mut parts, ()) = req.body(()).unwrap().into_parts();
        let peer: std::net::SocketAddr = peer.parse().unwrap();
        parts.extensions.insert(axum::extract::ConnectInfo(peer));
        if let Some(host) = authority {
            parts.extensions.insert(crate::host::Authority {
                host: host.into(),
                port: None,
            });
        }
        is_local(&parts)
    }

    #[test]
    fn local_means_loopback_with_no_proxy_hop() {
        assert!(local("127.0.0.1:5000", &[], Some("127.0.0.1")));
        assert!(local("[::1]:5000", &[], None));
        assert!(!local("192.168.1.50:5000", &[], None), "a LAN client");
        // A same-host proxy that isn't trusted: loopback, but proxied.
        for h in ["x-forwarded-for", "forwarded", "via"] {
            assert!(
                !local("127.0.0.1:5000", &[(h, "192.168.1.50")], None),
                "{h}"
            );
        }
    }

    /// A request from `peer` with `headers`, resolved with `[web]`'s
    /// trusted proxies and public URL.
    fn resolved(
        proxies: &[&str],
        public_url: Option<&str>,
        peer: &str,
        xff: Option<&str>,
    ) -> Parts {
        let web = ferrospot_config::model::Web {
            trusted_proxies: proxies.iter().map(|p| (*p).to_owned()).collect(),
            public_url: public_url.map(str::to_owned),
            ..ferrospot_config::model::Web::default()
        };
        let (trust, _) = crate::proxy::Trust::effective(&web, &crate::proxy::Env::default());
        let mut req = axum::http::Request::builder();
        if let Some(v) = xff {
            req = req.header("x-forwarded-for", v);
        }
        let mut parts = req.body(()).unwrap().into_parts().0;
        let peer = peer.parse().ok();
        let r = crate::proxy::resolve(&std::sync::Arc::new(trust), peer, false, &parts.headers);
        parts.extensions.insert(r);
        parts
    }

    #[test]
    fn local_is_never_for_the_public_url() {
        let mut parts = resolved(&[], Some("https://radio.example.org"), "127.0.0.1", None);
        assert!(is_local(&parts), "the kiosk's own 127.0.0.1");
        parts.extensions.insert(crate::host::Authority {
            host: "radio.example.org".into(),
            port: None,
        });
        assert!(!is_local(&parts), "a request for the public URL's host");
    }

    #[test]
    fn a_trusted_proxy_is_never_local() {
        // Its forwarded client is on the LAN: that client is resolved.
        let lan = resolved(&["127.0.0.1"], None, "127.0.0.1", Some("192.168.1.50"));
        assert!(!is_local(&lan));
        // Even one that names loopback carries the hop.
        let lo = resolved(&["127.0.0.1"], None, "127.0.0.1", Some("127.0.0.1"));
        assert!(!is_local(&lo));
    }

    #[test]
    fn who_is_a_viewer() {
        assert!(is_viewer(Some(&Extension(Principal::Viewer))));
        assert!(!is_viewer(None));
    }
}
