//! Which modes the connected radio can run (#419, decision 83): one answer
//! per mode, for the snapshot and for checking a config before it is applied.
//!
//! **Where the facts come from.** An MMDVM modem answers MMDVM-Host's
//! `GET_VERSION` with its protocol version and firmware description, and
//! MMDVM-Host publishes what it made of the reply in its `Modem` message:
//! `protocol`, `description` and `modes` (`feed/station.rs`). MMDVM-Host
//! turns off any enabled mode that isn't in `modes`, so that list decides.
//! - **Protocol 2** firmware sends capability bits, so `modes` is what the
//!   firmware says it can do.
//! - **Protocol 1** firmware sends no bits: MMDVM-Host assumes D-Star, DMR,
//!   YSF, P25, NXDN and POCSAG. Those answers are marked `assumed`.
//! - **M17 on an MMDVM modem** runs on its own, with m17-gateway owning the
//!   modem (#838). Protocol 1 firmware (the `MMDVM_HS` hats) has no mode
//!   bits, and the pinned MMDVM-Host has no M17 (G4KLX removed it in 2025)
//!   and leaves protocol 2's M17 bit out of `modes`. So the firmware's
//!   version decides: one that names M17 (`MMDVM_HS_Hat-v1.6.2-m17`) is
//!   `supported` with `from: "firmware_version"`; any other is `unknown`,
//!   and turning M17 on needs `unknown_modes=allow`.
//! - While m17-gateway has the modem, its `Modem` report lists only M17, not
//!   the firmware's modes: the other modes then follow the protocol alone
//!   (assumed for protocol 1, unknown for protocol 2). P25, NXDN
//!   and POCSAG need gateways the image doesn't ship (#13).
//! - The SX1255 runs M17 only; the null modem (no radio, for testing) answers
//!   like a protocol 2 modem that does every mode.
//!
//! [`check`] refuses turning on a mode the modem can't run, and one that
//! can't be checked yet unless the caller allows it or it is the first
//! config or a changed radio; a mode that is already on is only warned about, so a stored
//! config never stops loading over it.

use std::collections::BTreeMap;

use ferrospot_config::ValidationError;
use ferrospot_config::model::{Config, Modem};
use serde::Serialize;

use crate::feed::ModemInfo;

/// Every mode the model answers for, by MMDVM-Host's name for it.
pub const MODES: [&str; 7] = ["D-Star", "DMR", "YSF", "M17", "P25", "NXDN", "POCSAG"];

/// Whether a mode can run, and if not, why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Capability {
    /// It can run. `assumed`: protocol 1 firmware doesn't list its modes,
    /// so this is MMDVM-Host's assumption, not the modem's word. `from`:
    /// where the answer comes from when it isn't a mode list:
    /// `firmware_version` for M17 named in the firmware's version (#838).
    Supported {
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        assumed: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        from: Option<&'static str>,
    },
    /// The radio can't do it: `radio` is `mmdvm` (with the firmware's
    /// description and protocol, when known) or `sx1255`.
    UnsupportedByModem {
        radio: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        firmware: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        protocol: Option<u64>,
    },
    /// FerroSpot can't run it yet: `needs` names what is missing
    /// (`p25_gateway`, `nxdn_gateway`, `dapnet_gateway`, or `m17_radio`:
    /// M17 on the null modem, which m17-gateway can't drive).
    UnsupportedBySoftware { needs: &'static str },
    /// The modem hasn't reported its modes yet.
    Unknown,
}

impl Capability {
    /// [`Capability::Supported`] from a mode list (or a radio that does
    /// the mode by design).
    #[must_use]
    pub const fn supported(assumed: bool) -> Self {
        Self::Supported {
            assumed,
            from: None,
        }
    }
}

/// Whether a firmware version names M17, as M17-capable `MMDVM_HS` builds do
/// (`MMDVM_HS_Hat-v1.6.2-m17`, `... (M17)`): protocol 1 firmware has no mode
/// bits, and the pinned MMDVM-Host drops protocol 2's M17 bit (#838).
fn names_m17(firmware: &str) -> bool {
    firmware.to_ascii_lowercase().contains("m17")
}

/// The radio a capability is worked out for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Radio<'a> {
    /// An MMDVM modem, with MMDVM-Host's report on it once there is one.
    Mmdvm(Option<&'a ModemInfo>),
    /// No radio (`[modem] kind = "null"`).
    Null,
    /// The M17 Project SX1255 shield.
    Sx1255,
}

/// What a mode needs that the image doesn't ship, if anything.
fn missing_software(mode: &str) -> Option<&'static str> {
    match mode {
        "P25" => Some("p25_gateway"),
        "NXDN" => Some("nxdn_gateway"),
        "POCSAG" => Some("dapnet_gateway"),
        _ => None,
    }
}

/// Whether `mode` can run on `radio`.
#[must_use]
pub fn of(radio: Radio<'_>, mode: &str) -> Capability {
    if let Some(needs) = missing_software(mode) {
        return Capability::UnsupportedBySoftware { needs };
    }
    match (radio, mode) {
        (Radio::Sx1255, "M17") => Capability::supported(false),
        (Radio::Sx1255, _) => Capability::UnsupportedByModem {
            radio: "sx1255",
            firmware: None,
            protocol: None,
        },
        (Radio::Null, "M17") => Capability::UnsupportedBySoftware { needs: "m17_radio" },
        (Radio::Null, _) => Capability::supported(false),
        // Neither MMDVM-Host's report nor m17-gateway's carries an M17 bit
        // (module docs): the firmware's version is the only word on it.
        (Radio::Mmdvm(report), "M17") => {
            if report
                .and_then(|i| i.firmware.as_deref())
                .is_some_and(names_m17)
            {
                Capability::Supported {
                    assumed: false,
                    from: Some("firmware_version"),
                }
            } else {
                Capability::Unknown
            }
        }
        (Radio::Mmdvm(Some(info)), _) if info.from_m17_gateway => match info.protocol {
            Some(1) => Capability::supported(true),
            _ => Capability::Unknown,
        },
        (Radio::Mmdvm(report), _) => {
            let Some((info, modes)) = report.and_then(|i| i.modes.as_ref().map(|m| (i, m))) else {
                return Capability::Unknown;
            };
            if modes.iter().any(|m| m == mode) {
                Capability::supported(info.protocol == Some(1))
            } else {
                Capability::UnsupportedByModem {
                    radio: "mmdvm",
                    firmware: info.firmware.clone(),
                    protocol: info.protocol,
                }
            }
        }
    }
}

/// Every mode in [`MODES`] on `radio`.
#[must_use]
pub fn all(radio: Radio<'_>) -> BTreeMap<&'static str, Capability> {
    MODES.iter().map(|&mode| (mode, of(radio, mode))).collect()
}

/// Every mode's answer, as the snapshot carries it: until a config and a
/// report say otherwise, an MMDVM modem that hasn't reported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Capabilities(pub BTreeMap<&'static str, Capability>);

impl Default for Capabilities {
    fn default() -> Self {
        Self(all(Radio::Mmdvm(None)))
    }
}

/// The radio a snapshot describes: its applied `[modem] kind` (`serial`,
/// `null`, `sx1255`; none without a config) and MMDVM-Host's report.
#[must_use]
pub fn radio_of<'a>(kind: Option<&str>, report: Option<&'a ModemInfo>) -> Radio<'a> {
    match kind {
        Some("null") => Radio::Null,
        Some("sx1255") => Radio::Sx1255,
        _ => Radio::Mmdvm(report),
    }
}

/// The modes a config turns on: name, whether on, the config path.
fn enabled(config: &Config) -> [(&'static str, bool, &'static str); 4] {
    [
        ("D-Star", config.dstar.enabled, "dstar.enabled"),
        ("DMR", config.dmr.enabled, "dmr.enabled"),
        ("YSF", config.ysf.enabled, "ysf.enabled"),
        ("M17", config.m17.enabled, "m17.enabled"),
    ]
}

/// Whether two `[modem]` settings name the same radio: the same kind, and
/// for a serial modem the same port.
fn same_radio(a: &Modem, b: &Modem) -> bool {
    match (a, b) {
        (Modem::Serial { port: p, .. }, Modem::Serial { port: q, .. }) => p == q,
        _ => std::mem::discriminant(a) == std::mem::discriminant(b),
    }
}

/// What [`check`] found.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Verdict {
    pub errors: Vec<ValidationError>,
    pub warnings: Vec<ValidationError>,
}

/// "this modem's firmware (MMDVM_HS_Hat-v1.4.17, protocol 1)".
fn firmware_words(firmware: Option<&str>, protocol: Option<u64>) -> String {
    match (firmware, protocol) {
        (Some(f), Some(p)) => format!("this modem's firmware ({f}, protocol {p})"),
        (Some(f), None) => format!("this modem's firmware ({f})"),
        (None, Some(p)) => format!("this modem's firmware (protocol {p})"),
        (None, None) => "this modem's firmware".to_owned(),
    }
}

/// Check the modes `new` turns on against the radio: `applied` is the config
/// in use (none before the first), `report` MMDVM-Host's report on its modem,
/// `allow_unknown` the caller's override for modes that can't be checked yet
/// (not needed for the first config or a changed radio: nothing has run it
/// to report).
///
/// What the config's own validation already refuses is left to it: DMR and
/// YSF on the SX1255, M17 with other modes on an MMDVM modem (#838). The
/// report counts only while
/// `new` keeps the serial port of `applied`: a different port may be another
/// modem, so a changed radio is unknown, with a warning only.
#[must_use]
pub fn check(
    new: &Config,
    applied: Option<&Config>,
    report: Option<&ModemInfo>,
    allow_unknown: bool,
) -> Verdict {
    let mut verdict = Verdict::default();
    // A radio no modem report can be about yet: the first config, another
    // `[modem] kind`, or another serial port.
    let new_radio = !applied.is_some_and(|a| same_radio(&a.modem, &new.modem));
    let radio = match &new.modem {
        Modem::Serial { .. } => Radio::Mmdvm(report.filter(|_| !new_radio)),
        Modem::Null => return verdict,
        Modem::Sx1255(_) => Radio::Sx1255,
    };
    let validated = |mode: &str| radio == Radio::Sx1255 && matches!(mode, "M17" | "DMR" | "YSF");
    // A reported modem whose firmware version doesn't name M17 (#838).
    let m17_unnamed = match radio {
        Radio::Mmdvm(Some(i)) => i.firmware.as_deref(),
        _ => None,
    };
    let was_on =
        |path: &str| applied.is_some_and(|a| enabled(a).iter().any(|&(_, on, p)| on && p == path));
    for (mode, on, path) in enabled(new) {
        if !on || validated(mode) {
            continue;
        }
        let already = was_on(path);
        let note = |message: String| ValidationError {
            path: path.to_owned(),
            list_line: None,
            message,
        };
        match of(radio, mode) {
            Capability::UnsupportedByModem {
                radio: "sx1255", ..
            } => {
                if already {
                    verdict.warnings.push(note(
                        "is on, but the SX1255 radio runs M17 only (m17-gateway), so it stays off. Turn it off".into(),
                    ));
                } else {
                    verdict.errors.push(note(
                        "must be false: the SX1255 radio runs M17 only (m17-gateway)".into(),
                    ));
                }
            }
            Capability::UnsupportedByModem {
                firmware, protocol, ..
            } => {
                let firmware = firmware_words(firmware.as_deref(), protocol);
                if already {
                    verdict.warnings.push(note(format!(
                        "is on, but {firmware} doesn't support {mode}, so MMDVM-Host leaves it off. \
                         Turn it off, or update the modem's firmware"
                    )));
                } else {
                    verdict.errors.push(note(format!(
                        "must be false: {firmware} doesn't support {mode}. Update the modem's firmware to use it"
                    )));
                }
            }
            Capability::Unknown if !already && mode == "M17" && m17_unnamed.is_some() => {
                let firmware = m17_unnamed.unwrap_or_default();
                let message = format!(
                    "this modem's firmware version ({firmware}) doesn't name M17, and MMDVM-Host \
                     reports no M17 mode bit"
                );
                if allow_unknown {
                    verdict
                        .warnings
                        .push(note(format!("couldn't be checked: {message}")));
                } else {
                    verdict.errors.push(note(format!(
                        "can't be checked: {message}. Allow unchecked modes if the firmware has M17"
                    )));
                }
            }
            Capability::Unknown if !already => {
                // Nothing has run a new radio yet, so nothing could have
                // reported it: no override is needed.
                if allow_unknown || new_radio {
                    verdict.warnings.push(note(format!(
                        "couldn't be checked: the modem hasn't said yet whether its firmware supports {mode}"
                    )));
                } else {
                    verdict.errors.push(note(format!(
                        "can't be checked yet: the modem hasn't said whether its firmware supports {mode}. \
                         Try again once the modem is connected"
                    )));
                }
            }
            _ => {}
        }
    }
    verdict
}

/// Whether a query string allows modes that can't be checked yet:
/// `unknown_modes=allow`.
#[must_use]
pub fn allows_unknown(query: Option<&str>) -> bool {
    query
        .unwrap_or_default()
        .split('&')
        .any(|p| p == "unknown_modes=allow")
}

#[cfg(test)]
mod tests;
