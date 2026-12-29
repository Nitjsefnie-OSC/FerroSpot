//! M17 on an MMDVM modem (#838): m17-gateway's `[Modem] Type=mmdvm` takes
//! the modem over its UART, so M17 runs on its own there. MMDVM-Host and the
//! other modes' gateways get no files and idle while it does: one serial
//! port can't be shared, so which program owns the modem follows the
//! config, never the traffic heard.
//!
//! m17-gateway checks neither the frequencies nor the power for an MMDVM
//! modem (its `radiocheck.go`: `MMDVM_HS` firmware refuses frequencies
//! outside its bands, and repeater boards ignore them), so FerroSpot checks
//! them here: the band plan must apply (`rf.region`), and the satellite
//! segments `MMDVM_HS` firmware refuses are refused before m17-gateway would
//! exit on them. The modem gets the same levels, delay, inversion and RF
//! power MMDVM-Host gives it (`render.rs`), so switching stacks doesn't
//! change what the hat transmits.

use crate::ini::Ini;
use crate::model::{Config, Display, Modem, NEXTION_PORT_MODEM};
use crate::validate::ValidationError;

/// The UART speeds m17-gateway accepts for an MMDVM modem
/// (`mmdvmValidSpeeds`); it refuses to start on any other.
pub const SPEEDS: [u32; 10] = [
    1200, 2400, 4800, 9600, 19_200, 38_400, 57_600, 115_200, 230_400, 460_800,
];

/// The segments `MMDVM_HS` firmware refuses (the satellite subbands), in Hz.
/// m17-gateway then exits at start, and s6 would start it again and again.
const REFUSED: [(u64, u64); 2] = [(145_800_000, 146_000_000), (435_000_000, 438_000_000)];

/// Whether this config runs M17 on an MMDVM modem, with m17-gateway owning
/// it.
#[must_use]
pub fn on_mmdvm(config: &Config) -> bool {
    config.m17.enabled && matches!(config.modem, Modem::Serial { .. })
}

/// The frequencies the modem is set to: `[rf]` plus the calibration offsets,
/// as MMDVM-Host adds `RXOffset` and `TXOffset`. m17-gateway has one
/// `FrequencyCorr` for both, so the offsets are added here instead.
fn tuned(config: &Config) -> (u64, u64) {
    let (rx, tx) = match &config.modem {
        Modem::Serial {
            rx_offset_hz,
            tx_offset_hz,
            ..
        } => (i64::from(*rx_offset_hz), i64::from(*tx_offset_hz)),
        _ => (0, 0),
    };
    let add = |hz: u64, offset: i64| hz.saturating_add_signed(offset);
    (
        add(config.rf.rx_frequency_hz, rx),
        add(config.rf.tx_frequency_hz, tx),
    )
}

/// The checks for M17 on an MMDVM modem, part of [`super::validate`].
pub(crate) fn validate(config: &Config, errors: &mut Vec<ValidationError>) {
    if !on_mmdvm(config) {
        return;
    }
    for (path, on) in [
        ("dstar.enabled", config.dstar.enabled),
        ("dmr.enabled", config.dmr.enabled),
        ("ysf.enabled", config.ysf.enabled),
    ] {
        if on {
            errors.push(ValidationError::new(
                path,
                "must be false while M17 is on: on an MMDVM modem M17 runs on its own \
                 (m17-gateway takes the modem, and MMDVM-Host stops)",
            ));
        }
    }
    if config.rf.region.is_none() {
        errors.push(ValidationError::new(
            "rf.region",
            "is needed for M17 on an MMDVM modem: m17-gateway doesn't check the \
             frequencies there, so FerroSpot's band check must. Set \"itu1\", \"itu2\" or \"itu3\"",
        ));
    }
    if let Modem::Serial { speed, .. } = &config.modem
        && !SPEEDS.contains(speed)
    {
        errors.push(ValidationError::new(
            "modem.speed",
            "must be 1200, 2400, 4800, 9600, 19200, 38400, 57600, 115200, 230400 or 460800 \
             for M17: m17-gateway takes no other speed",
        ));
    }
    // The firmware sees the tuned frequency, so that's what is checked here.
    // The band check (`validate_band`) uses `[rf]` as entered; the offsets
    // are a few hundred Hz, so the two differ only that close to a band edge.
    let (rx, tx) = tuned(config);
    for (path, hz) in [("rf.rx_frequency_hz", rx), ("rf.tx_frequency_hz", tx)] {
        if REFUSED.iter().any(|&(lo, hi)| (lo..=hi).contains(&hz)) {
            errors.push(ValidationError::new(
                path,
                "is in a satellite segment (145.8-146.0 or 435-438 MHz), which MMDVM_HS \
                 firmware refuses, so M17 couldn't start",
            ));
        }
    }
    if matches!(&config.display, Display::Nextion { port, .. } if port == NEXTION_PORT_MODEM) {
        errors.push(ValidationError::new(
            "display.port",
            "can't be \"modem\" while M17 is on: the screen is driven through MMDVM-Host, \
             which stops while m17-gateway has the modem",
        ));
    }
}

/// m17-gateway's `[Radio]` section for an MMDVM modem.
pub(crate) fn radio_section(config: &Config, ini: &mut Ini) {
    let (rx, tx) = tuned(config);
    // m17-gateway requires `FrequencyCorr` for every modem type and adds it
    // to both frequencies. The offsets are already in them (`tuned`), so it
    // is 0 here: one value can't carry separate RX and TX offsets.
    ini.section("Radio")
        .set("RXFrequency", rx)
        .set("TXFrequency", tx)
        .set("FrequencyCorr", 0)
        .set("Duplex", config.station.duplex);
}

/// m17-gateway's `[Modem]` section for an MMDVM modem. The config must
/// already be validated.
pub(crate) fn modem_section(config: &Config, ini: &mut Ini) {
    let Modem::Serial { port, speed, .. } = &config.modem else {
        return;
    };
    // The values MMDVM-Host's `[Modem]` gets (`render.rs`): the same
    // inversion, delay, levels and full RF power on either stack.
    ini.section("Modem")
        .set("Type", "mmdvm")
        .set("Protocol", "uart")
        .set("Port", port)
        .set("Speed", speed)
        .set("RXInvert", false)
        .set("TXInvert", true)
        .set("PTTInvert", false)
        .set("TXDelay", 100)
        .set("RXLevel", 50)
        .set("TXLevel", 50)
        .set("RFLevel", 100);
}
