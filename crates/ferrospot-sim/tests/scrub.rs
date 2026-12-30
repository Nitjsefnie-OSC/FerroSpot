#![allow(clippy::unwrap_used)] // test helpers outside #[test]

//! `ferrospot-sim scrub` on a synthetic "dirty" capture (#721). Every call,
//! ID, name, position and address here is made up (`XX0…`, as in
//! `user-synthetic.csv`); no real capture is ever used in a test.

use std::path::PathBuf;

use ferrospot_sim::capture::{self, Record};
use ferrospot_sim::schema::Schema;
use ferrospot_sim::scrub::{self, Options, ScrubError};

// Our station XX0OWN (9990001), XX0ABC "Fred" (9990002), a private call to
// 9990003, and XX0DEF on D-Star with the suffix ID51.
const DMR_ABC: &str = r#"{"DMR":{"action":"start","dst_id":3100,"group":"yes","slot":2,"source":"network","src_id":9990002,"src_info":"XX0ABC Fred Springfield","timestamp":"2026-12-22T15:29:29.290Z"}}"#;
const DMR_TA: &str = r#"{"Text":{"mode":"DMR","slot":2,"timestamp":"2026-12-22T15:29:29.290Z","value":"XX0ABC Fred"}}"#;
const DMR_OWN: &str = r#"{"DMR":{"action":"start","dst_id":9990003,"group":"no","slot":2,"source":"rf","src_id":9990001,"src_info":"XX0OWN","timestamp":"2026-12-22T15:29:29.290Z"}}"#;
const YSF: &str = r#"{"YSF":{"action":"start","dg-id":0,"reflector":"XX0RFL","source":"network","src_callsign":"XX0ABC-FRD","timestamp":"2026-12-22T15:29:29.290Z"}}"#;
const DSTAR: &str = r#"{"D-Star":{"action":"start","dst_callsign":"CQCQCQ","reflector":"","source":"network","src_callsign":"XX0DEF","src_ext":"ID51","timestamp":"2026-12-22T15:29:29.290Z"}}"#;
const SERIAL: &str = r#"{"t":2.0,"kind":"serial","dir":"to_modem","frame":"e00301"}"#;

fn log(t: f64, text: &str) -> String {
    let payload = serde_json::to_string(&format!("M: 2026-12-22 15:29:29.290 {text}")).unwrap();
    format!(r#"{{"t":{t},"kind":"mqtt","topic":"mmdvm-host/log","payload":{payload}}}"#)
}

fn json(t: f64, payload: &str) -> String {
    format!(r#"{{"t":{t},"kind":"mqtt","topic":"mmdvm-host/json","payload":{payload}}}"#)
}

fn records(lines: &[String]) -> Vec<Record> {
    capture::read(lines.join("\n").as_bytes()).unwrap()
}

fn dmr() -> Vec<Record> {
    records(&[
        log(0.1, "    Callsign: XX0OWN"),
        log(0.2, "    Id: 9990001"),
        log(0.4, "MMDVM_HS_Hat-v1.6.2 FW by CA6JAU"),
        json(1.0, DMR_ABC),
        log(
            1.1,
            "DMR Slot 2, received network voice header from XX0ABC to TG 3100",
        ),
        json(1.2, DMR_TA),
        log(1.3, "DMR Slot 2, Talker Alias \"XX0ABC Fred\""),
        json(2.0, DMR_OWN),
        log(
            2.1,
            "DMR Slot 2, received RF voice header from XX0OWN to 9990003",
        ),
        log(3.2, "Loaded 320455 IDs to lookup table"),
    ])
}

fn ysf_dstar() -> Vec<Record> {
    records(&[
        json(0.5, YSF),
        log(
            0.6,
            "YSF, received network data from XX0ABC-FRD to DG-ID 0 at XX0RFL    ",
        ),
        json(0.7, DSTAR),
        log(
            0.8,
            "D-Star, received network header from XX0DEF  /ID51 to CQCQCQ   via XX0RPT B",
        ),
        log(
            0.9,
            "D-Star, network slow data text = \"Fred in Springfield\"",
        ),
        log(1.0, "QSO XX0ABC>XX0DEF"),
        SERIAL.to_owned(),
    ])
}

fn written(files: &[Vec<Record>]) -> Vec<String> {
    let text = |recs: &Vec<Record>| {
        let mut out = Vec::new();
        capture::write(&mut out, recs).unwrap();
        String::from_utf8(out).unwrap()
    };
    files.iter().map(text).collect()
}

fn run(opts: &Options) -> Result<Vec<String>, ScrubError> {
    let files = [
        ("dmr.jsonl".to_owned(), dmr()),
        ("ysf.jsonl".to_owned(), ysf_dstar()),
    ];
    let done = scrub::scrub(&files, opts)?;
    assert_eq!(done.not_mqtt, 1);
    Ok(written(&done.files))
}

fn own() -> Options {
    Options {
        own: Some("XX0OWN".into()),
        keep: Vec::new(),
    }
}

#[test]
fn nothing_personal_is_left() {
    let out = run(&own()).unwrap().concat();
    let leaks =
        "XX0OWN XX0ABC XX0DEF XX0RFL XX0RPT Fred FRD ID51 Springfield 9990001 9990002 9990003";
    for leak in leaks.split(' ') {
        assert!(!out.contains(leak), "{leak} left in:\n{out}");
    }
    for kept in [
        "TG 3100",
        "CA6JAU",
        "CQCQCQ",
        "Loaded 320455 IDs",
        "via X1AAAE B",
        "QSO X1AAAB>X1AAAD",
    ] {
        assert!(out.contains(kept), "{kept} lost:\n{out}");
    }
    assert_eq!(scrub::offenders(&out, &[]), Vec::<String>::new());
}

#[test]
fn pairs_hold_within_and_across_files() {
    let out = run(&own()).unwrap();
    let (dmr, ysf) = (&out[0], &out[1]);
    // Ours first, at the reserved pseudonym and ID; XX0ABC is the next
    // 6-character call and the next ID, in both files.
    for want in [
        r#""src_id":9999900,"src_info":"X1AAAA""#,
        "Id: 9999900",
        "Callsign: X1AAAA",
        r#""src_id":9999901,"src_info":"X1AAAB""#,
        r#""dst_id":9999902"#,
        "to 9999902",
        r#""value":"X1AAAB""#,
        r#"Talker Alias \"X1AAAB\""#,
    ] {
        assert!(dmr.contains(want), "{want} not in:\n{dmr}");
    }
    for want in [
        r#""src_callsign":"X1AAAB-RRR""#,
        "from X1AAAB-RRR to",
        r#""src_ext":"RRRR""#,
        "X1AAAD  /RRRR to CQCQCQ",
        r#"text = \"XXXXXXXXXXXXXXXXXXX\""#,
    ] {
        assert!(ysf.contains(want), "{want} not in:\n{ysf}");
    }
}

#[test]
fn two_runs_are_byte_identical() {
    assert_eq!(run(&own()).unwrap(), run(&own()).unwrap());
}

#[test]
fn output_loads_and_matches_the_upstream_schema() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../upstream/MMDVMHost/schema.json");
    let schema = Schema::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    for file in run(&own()).unwrap() {
        let recs = capture::read(file.as_bytes()).unwrap();
        assert!(recs.windows(2).all(|w| w[0].t <= w[1].t));
        for (topic, payload) in recs.iter().filter_map(|r| r.event.as_mqtt()) {
            capture::validate_topic_syntax(topic).unwrap();
            if topic == "mmdvm-host/json" {
                let errs = schema.check(payload);
                assert!(errs.is_empty(), "{payload}: {errs:?}");
            }
        }
    }
}

#[test]
fn an_unknown_callsign_or_id_fails_the_run() {
    let one = |text: &str| {
        scrub::scrub(
            &[("x.jsonl".to_owned(), records(&[log(0.0, text)]))],
            &Options::default(),
        )
    };
    let err = one("QSO with XX0ZZZ today").unwrap_err();
    let want = ScrubError::Unknown {
        file: "x.jsonl".into(),
        record: 1,
        what: "callsign",
        token: "XX0ZZZ".into(),
    };
    assert_eq!(err, want);
    assert!(
        err.to_string()
            .starts_with("x.jsonl record 1: callsign `XX0ZZZ`"),
        "{err}"
    );
    assert!(matches!(
        one("number 9990009 here"),
        Err(ScrubError::Unknown { what: "DMR ID", .. })
    ));
    // Learned from a known place, it is scrubbed anywhere afterwards.
    let recs = records(&[log(0.0, "from XX0ZZZ"), log(1.0, "QSO with XX0ZZZ")]);
    let done = scrub::scrub(&[("x".to_owned(), recs)], &Options::default()).unwrap();
    assert_eq!(done.map, [("XX0ZZZ".to_owned(), "X1AAAB".to_owned())]);
}

#[test]
fn keep_keeps_exactly_the_calls_it_names() {
    let opts = Options {
        own: Some("XX0OWN".into()),
        keep: vec!["XX0ABC".into()],
    };
    let out = run(&opts).unwrap().concat();
    assert!(out.contains(r#""src_info":"XX0ABC""#) && out.contains("from XX0ABC to TG 3100"));
    assert!(!out.contains("XX0OWN") && !out.contains("XX0DEF") && !out.contains("Fred"));
    assert_eq!(scrub::offenders(&out, &opts.keep), Vec::<String>::new());
}

/// Positions, addresses, device identifiers and secrets get placeholders.
#[test]
fn positions_addresses_and_secrets_are_blanked() {
    let info = r#"{"Addresses":[{"ipv4":"10.20.30.40","ipv6":"fd12:3456::7","name":"wlan0"}]}"#;
    let recs = records(&[
        log(0.1, "UDID: 00240035313334194135AB33"),
        log(
            0.2,
            "Opening /dev/serial/by-id/usb-1a86_USB_Serial-if00-port0, 115200",
        ),
        log(
            0.3,
            "GPS position [43.123456,-89.654321] (Position error 10m)",
        ),
        format!(r#"{{"t":0.4,"kind":"mqtt","topic":"mmdvm-info/json","payload":{info}}}"#),
        log(
            0.5,
            "Connected to 172.16.5.4:62031 mac b8:27:eb:01:02:03 ssid=HomeNet hostname=pi-xx0own password=hunter2",
        ),
        log(0.6, "APRS: !4903.50N/07201.75W-"),
    ]);
    let done = scrub::scrub(&[("x".to_owned(), recs)], &Options::default()).unwrap();
    let out = written(&done.files).concat();
    let leaks = "AB33 1a86 43.123456 89.654321 10.20.30.40 fd12:3456 172.16.5.4 b8:27:eb HomeNet xx0own hunter2 4903.50 07201.75";
    for leak in leaks.split(' ') {
        assert!(!out.contains(leak), "{leak} left in:\n{out}");
    }
    for want in [
        "UDID: 000000000000000000000000",
        "by-id/usb-REDACTED, 115200",
        "[00.000000,-00.000000] (Position error 10m)",
        r#""ipv4":"192.0.2.10","ipv6":"2001:db8::b","name":"wlan0""#,
        "to 192.0.2.12:62031 mac 02:00:00:00:00:00 ssid=REDACTED hostname=REDACTED password=REDACTED",
        "!0000.00N/00000.00W-",
    ] {
        assert!(out.contains(want), "{want} not in:\n{out}");
    }
}
