#![allow(clippy::unwrap_used)] // test helpers outside #[test]

//! The scrubbed real-hardware captures under `tests/fixtures/captures/`
//! (Phase 1 rig tests, #7) load through the capture reader, and every
//! upstream JSON message in them matches the pinned upstream schema.
//! Personal data was scrubbed before commit (#147, `ferrospot-sim scrub`,
//! #721); the last two tests guard against a later capture adding a real
//! callsign, DMR ID or address back (SR-20).

use std::collections::BTreeSet;
use std::io::BufReader;
use std::path::PathBuf;

use ferrospot_sim::capture::{self, Record};
use ferrospot_sim::schema::Schema;
use ferrospot_sim::scrub;

/// File, line count, and a payload key that proves the mode is in it.
const CAPTURES: &[(&str, usize, &str)] = &[
    ("rig-pi4-usb-dmr-bm.jsonl", 103, "DMR"),
    ("rig-pi4-usb-ysf-wiresx.jsonl", 164, "YSF"),
    ("rig-zero-dstar-ref030c.jsonl", 67, "D-Star"),
];

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/captures")
}

fn load(name: &str) -> Vec<Record> {
    let file = std::fs::File::open(dir().join(name)).unwrap();
    capture::read(BufReader::new(file)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn upstream(rel: &str) -> Schema {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../upstream")
        .join(rel);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "{}: {e} (initialise submodules: git submodule update --init)",
            path.display()
        )
    });
    Schema::parse(&text).unwrap()
}

#[test]
fn every_capture_loads_in_order_as_mqtt() {
    for &(name, lines, mode) in CAPTURES {
        let recs = load(name);
        assert_eq!(recs.len(), lines, "{name}: record count");
        assert!(
            recs.windows(2).all(|w| w[0].t <= w[1].t),
            "{name}: records out of order"
        );
        let mut saw_mode = false;
        for rec in &recs {
            let (topic, payload) = rec.event.as_mqtt().unwrap_or_else(|| {
                panic!("{name} t={}: not an MQTT record", rec.t);
            });
            // The replay allowlist takes `*/json` only; `*/log` lines are
            // kept for the log parsers and checked for syntax alone.
            let checked = if topic.ends_with("/log") {
                capture::validate_topic_syntax(topic)
            } else {
                capture::validate_topic(topic, false)
            };
            checked.unwrap_or_else(|e| panic!("{name} t={}: {topic}: {e}", rec.t));
            if payload.get(mode).is_some() {
                saw_mode = true;
            }
        }
        assert!(saw_mode, "{name}: no {mode} message");
    }
}

#[test]
fn captured_json_conforms_to_upstream_schemas() {
    let mmdvm = upstream("MMDVMHost/schema.json");
    let ysfgw = upstream("YSFClients/YSFGateway/schema.json");
    let dmrgw = upstream("DMRGateway/schema.json");
    let mut topics = BTreeSet::new();
    for &(name, _, _) in CAPTURES {
        for rec in load(name) {
            let (topic, payload) = rec.event.as_mqtt().unwrap();
            topics.insert(topic.to_owned());
            let schema = match topic {
                "mmdvm-host/json" => &mmdvm,
                "ysf-gateway/json" => &ysfgw,
                "dmr-gateway/json" => &dmrgw,
                // Log lines are text, and mmdvm-info has no upstream schema.
                _ => continue,
            };
            let errs = schema.check(payload);
            assert!(errs.is_empty(), "{name} t={} {payload}: {errs:?}", rec.t);
        }
    }
    let want = [
        "dmr-gateway/json",
        "mmdvm-host/json",
        "mmdvm-host/log",
        "mmdvm-info/json",
        "ysf-gateway/json",
        "ysf-gateway/log",
    ];
    assert_eq!(topics.into_iter().collect::<Vec<_>>(), want);
}

/// Callsigns kept with written consent (`consent.txt`, `--keep`).
fn consent() -> Vec<String> {
    let text = std::fs::read_to_string(dir().join("consent.txt")).unwrap();
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim().to_owned())
        .filter(|l| !l.is_empty())
        .collect()
}

/// Every callsign in a capture is a pseudonym, public reference data or on
/// the consent list, and every station DMR ID is in `99999xx` (SR-20); and
/// every capture in the folder is listed above, so none skips the guards.
#[test]
fn captures_hold_only_pseudonyms_and_test_ids() {
    let keep = consent();
    for &(name, _, _) in CAPTURES {
        let text = std::fs::read_to_string(dir().join(name)).unwrap();
        let bad = scrub::offenders(&text, &keep);
        assert!(
            bad.is_empty(),
            "{name}: run `ferrospot-sim scrub` on it: {bad:?}"
        );
    }
    for entry in std::fs::read_dir(dir()).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        let listed = name == "consent.txt" || CAPTURES.iter().any(|c| c.0 == name);
        assert!(listed, "{name}: add it to CAPTURES");
    }
}

/// Addresses left in a capture must be loopback or the RFC 5737 / RFC 3849
/// documentation ranges the scrub writes.
#[test]
fn captures_hold_only_documentation_addresses() {
    for &(name, _, _) in CAPTURES {
        let text = std::fs::read_to_string(dir().join(name)).unwrap();
        for word in text.split(|c: char| !(c.is_ascii_hexdigit() || c == '.' || c == ':')) {
            let word = word.trim_matches(|c| c == '.' || c == ':');
            if let Ok(ip) = word.parse::<std::net::IpAddr>() {
                let ok = ip.is_loopback()
                    || ip.is_unspecified()
                    || word.starts_with("192.0.2.")
                    || word.starts_with("2001:db8:");
                assert!(ok, "{name}: real-looking address {word}");
            }
        }
    }
}
