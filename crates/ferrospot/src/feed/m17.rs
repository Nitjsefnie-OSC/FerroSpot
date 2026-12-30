//! m17-gateway's MQTT status (#275, decision 51): M17 calls, the reflector
//! link, and the radio's modem and mode, folded into the same snapshot as
//! MMDVM-Host's. Only one of m17-gateway and MMDVM-Host owns the radio at a
//! time, so m17-gateway's `Modem` and `MMDVM` messages fill the same modem
//! and mode fields.
//!
//! Message shapes are those of m17-gateway's `mqttstatus` package (jancona/m17
//! v0.11.7, `mqttstatus/messages.go` and `cmd/m17-gateway/mqttreporter.go`).
//! Each message on `m17-gateway/json` (and the retained
//! `m17-gateway/state/<type>`) is one object keyed by its type:
//! - `M17`: `src_callsign`, `dst_callsign` (start only), `source` (`rf`,
//!   `network`), `action` (`start`, `late_entry`, `end`, `lost`),
//!   `traffic_type`, `can`, `duration` (s), `ber` (%, RF only). An end has
//!   no callsigns: it closes the M17 call in progress. There is no RSSI, so
//!   M17 calls carry none.
//! - `Modem`, `MMDVM`: as MMDVM-Host's (`connection` may be `spi`).
//! - `link`: `action` (`linking`, `relinking`, `unlinked`, `failed`),
//!   `reason`, `reflector`, `module`, `protocol` (`m17`). A link the
//!   reflector accepted is `linking` with reason `established`.
//! - `status`: lifecycle text only; it counts as the service being seen.
//! - `M17Packet` (SMS or data) and `M17GNSS` (position): the call model has
//!   no place for them yet, so they only count as the service being seen.
//!   An `M17GNSS` position is another station's location: if it is ever
//!   surfaced, decision 67's `location_precision` and the viewer rule
//!   (decision 53) apply to it.
//!
//! The config decides which service owns the radio (`owns_radio`): on a
//! station whose radio isn't an SX1255, m17-gateway's messages (retained
//! ones from an earlier setup included) change nothing.

use serde::Serialize;
use serde_json::Value;

use super::{Call, Snapshot, raw_str_of, str_of, trimmed_str_of};
use crate::dmrid::Lookup;

/// The mode name of M17 calls.
pub const M17: &str = "M17";

/// m17-gateway's reflector link, from its latest `link` message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct M17GatewayLink {
    /// `linking`, `relinking`, `unlinked` or `failed`.
    pub action: String,
    /// `startup`, `established`, `timer`, `rejected`, `shutdown`, or
    /// `remote` (a live change through the control service, #819).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Reflector name, e.g. `M17-M17`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reflector: Option<String>,
    /// Reflector module, `A`–`Z`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    /// Timestamp of the message.
    pub since: String,
    /// On a refused link (`failed`, reason `rejected`, #847): the link that
    /// was up before it, which m17-gateway dropped to try this one. `None`
    /// when nothing was up, or the user had unlinked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous: Option<M17Target>,
}

/// A reflector and module, e.g. `M17-M17` `C`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct M17Target {
    pub reflector: String,
    pub module: String,
}

/// What the M17 feed remembers between link messages (#847): the last link
/// m17-gateway reported established, until the user unlinks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct M17Up {
    last: Option<M17Target>,
    /// The user asked to unlink: the next `unlinked` ends `last` too.
    unlinking: bool,
}

impl M17Up {
    /// The user asked to unlink: ends the way back now, and again when
    /// m17-gateway's `unlinked` arrives (it may come before or after).
    pub fn unlinking(&mut self) {
        self.last = None;
        self.unlinking = true;
    }
}

impl Snapshot {
    /// Fold one m17-gateway message of type `kind`. Returns whether
    /// anything changed.
    pub(super) fn m17_gateway(
        &mut self,
        kind: &str,
        body: &Value,
        ts: &str,
        ids: Option<&dyn Lookup>,
    ) -> bool {
        match kind {
            "M17" => self.m17_call(body, ts, ids),
            "link" => self.m17_link(body, ts),
            _ => false,
        }
    }

    fn m17_call(&mut self, body: &Value, ts: &str, ids: Option<&dyn Lookup>) -> bool {
        let Some(action) = raw_str_of(body, "action") else {
            return false;
        };
        match action {
            "start" | "late_entry" => {
                let Some(from) = trimmed_str_of(body, "src_callsign").filter(|s| !s.is_empty())
                else {
                    return false;
                };
                self.start(
                    Call {
                        mode: M17.into(),
                        source: str_of(body, "source").unwrap_or_default(),
                        slot: None,
                        from,
                        from_id: None,
                        name: None,
                        location: None,
                        lookup: None,
                        to: trimmed_str_of(body, "dst_callsign").unwrap_or_default(),
                        started: ts.to_owned(),
                        duration_s: None,
                        ber_pct: None,
                        loss_pct: None,
                        rssi_dbm: None,
                        state: "start".into(),
                        late_entry: action == "late_entry",
                        // m17-gateway's GNSS packets aren't read as positions yet (#176).
                        to_name: None,
                        position: None,
                    },
                    ids,
                );
                true
            }
            "end" | "lost" => self.finish(M17, None, body, action),
            _ => false,
        }
    }

    fn m17_link(&mut self, body: &Value, ts: &str) -> bool {
        let Some(action) = str_of(body, "action") else {
            return false;
        };
        let reason = str_of(body, "reason");
        let reflector = trimmed_str_of(body, "reflector").filter(|r| !r.is_empty());
        let module = trimmed_str_of(body, "module").filter(|m| !m.is_empty());
        let up = &mut self.m17_up;
        let previous = match (action.as_str(), reason.as_deref()) {
            ("linking", Some("established")) => {
                up.unlinking = false;
                up.last = reflector
                    .clone()
                    .zip(module.clone())
                    .map(|(reflector, module)| M17Target { reflector, module });
                None
            }
            // A relink drops the old link first, and a restart (the restart
            // path) stops m17-gateway with it: both keep it as the way back.
            // An unlink the user asked for, or a start with no reflector,
            // ends it.
            ("unlinked", why) => {
                if std::mem::take(&mut up.unlinking)
                    || why == Some("startup") && reflector.is_none()
                {
                    up.last = None;
                }
                None
            }
            ("failed", Some("rejected")) => up.last.clone(),
            _ => None,
        };
        let next = Some(M17GatewayLink {
            action,
            reason,
            reflector,
            module,
            since: ts.to_owned(),
            previous,
        });
        if self.m17_gateway == next {
            return false;
        }
        self.m17_gateway = next;
        true
    }
}

#[cfg(test)]
mod tests;
