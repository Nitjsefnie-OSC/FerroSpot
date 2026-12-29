use std::net::IpAddr;

use serde_json::{Value, json};

use super::*;
use crate::render::{Runtime, render_all};

const EXAMPLE: &str = include_str!("../../../../../examples/ferrospot.toml");

/// Two listed reflectors, one whose name has a space (only its ID can
/// name it), with the credit members the downloaded file carries.
const DOWNLOADED: &str = r#"{"_attribution": "DVRef", "reflectors": [
  {"designator": "32453", "country": "US", "name": "KCWide", "use_xx_prefix": false,
   "description": "Kansas City", "ipv4": "192.0.2.1", "ipv6": null, "port": 42000, "user_count": "010"},
  {"designator": "99999", "country": "GR", "name": "HELLAS Zone A", "use_xx_prefix": false,
   "description": null, "ipv4": "192.0.2.2", "ipv6": null, "port": 42000, "user_count": "000"}
]}"#;

fn lines(text: &[&str]) -> Vec<String> {
    text.iter().map(|&l| l.to_owned()).collect()
}

fn config(own: &[&str]) -> Config {
    let mut c = crate::load_toml(EXAMPLE).expect("the example is valid");
    c.hostfiles.own.ysf = lines(own);
    c
}

fn messages(own: &[&str]) -> Vec<String> {
    crate::validate(&config(own))
        .into_iter()
        .map(|e| {
            assert_eq!(e.path, "hostfiles.own.ysf");
            e.message
        })
        .collect()
}

/// A resolver that knows `ysf.example.org` (both families) and
/// `v6.example.org`, and records what it was asked.
fn dns(asked: &mut Vec<String>) -> impl FnMut(&str) -> Vec<IpAddr> + '_ {
    move |host| {
        asked.push(host.to_owned());
        match host {
            "ysf.example.org" => vec![
                "2001:db8::9".parse().unwrap(),
                "198.51.100.9".parse().unwrap(),
            ],
            "v6.example.org" => vec!["2001:db8::6".parse().unwrap()],
            _ => vec![],
        }
    }
}

fn merge(downloaded: Option<&str>, own: &[&str]) -> (Vec<Value>, Vec<LeftOut>, Value) {
    let own = parse_ysf(&lines(own)).unwrap();
    let mut asked = Vec::new();
    let merged = merged_hosts(downloaded, &own, &mut dns(&mut asked));
    let doc: Value = serde_json::from_str(&merged.json).unwrap();
    // What YSFGateway reads back parses as a host file.
    assert!(crate::hosts::YsfHosts::parse(&merged.json).is_ok());
    (
        doc["reflectors"].as_array().unwrap().clone(),
        merged.left_out,
        doc,
    )
}

#[test]
fn reads_names_ids_addresses_and_ports() {
    let own = parse_ysf(&lines(&[
        "# mine",
        "",
        "US-MyRoom ysf.example.org 42000 # by name",
        "xx-Test_1 2001:db8::7 42001",
        "32453 192.0.2.50 42002",
    ]))
    .unwrap();
    let labels: Vec<String> = own.iter().map(YsfOwn::label).collect();
    assert_eq!(labels, ["US-MyRoom", "XX-Test_1", "32453"]);
    assert_eq!((own[0].line, own[1].port, own[2].line), (3, 42001, 5));
    assert_eq!(own[2].target, Target::Id("32453".into()));
    assert_eq!(
        messages(&["US-MyRoom 192.0.2.1 42000", "# note"]),
        Vec::<String>::new()
    );
}

#[test]
fn a_bad_line_is_refused_with_its_number() {
    let name = |n: &str| {
        format!(
            "line 1: the name {n} must be a listed reflector's 5-digit ID, or two letters, - and \
             letters, digits, - or _, 16 characters at most, like US-MyRoom"
        )
    };
    for bad in [
        "MyRoom",
        "USA-Room",
        "U1-Room",
        "US-",
        "US-My.Room",
        "US-ThisNameIsLong",
        "1234",
        "123456",
    ] {
        assert_eq!(
            messages(&[&format!("{bad} 192.0.2.1 42000")]),
            [name(bad)],
            "{bad}"
        );
    }
    // 16 characters is the longest.
    assert_eq!(
        messages(&["US-ThisNameIsLon 192.0.2.1 42000"]),
        Vec::<String>::new()
    );
    assert_eq!(
        messages(&[
            "US-Room 192.0.2.1",
            "US-Two 192.0.2.1 0",
            "US-Three 0.0.0.0 42000",
            "US-Four a..b 1 x"
        ]),
        [
            "line 1: needs a name, an address and a port, like US-MyRoom 192.0.2.10 42000",
            "line 2: the port 0 must be a number from 1 to 65535",
            "line 3: the address can't be all zeros",
            "line 4: has text after the port; a comment starts with #",
        ]
    );
    // A name or ID once, whatever its case.
    let repeat = crate::validate(&config(&["US-Room 192.0.2.1 1", "us-ROOM 192.0.2.2 2"]));
    assert_eq!(repeat[0].message, "line 2: US-ROOM is already on line 1");
    assert_eq!(repeat[0].list_line.as_ref().unwrap().other_line, Some(1));
}

#[test]
fn renders_the_list_ysfgateway_reads_only_with_entries_of_your_own() {
    let mut rt = Runtime::new("pw");
    rt.rendered_dir = "/tmp/rendered".into();
    let rendered = |c: &Config| {
        let files = render_all(c, &rt).unwrap();
        let get = |name: &str| (files.iter().find(|f| f.name == name)).map(|f| f.contents.clone());
        (get("YSFGateway.ini").unwrap(), get(YSF_OWN_HOSTS_FILE))
    };
    let (ini, own) = rendered(&config(&["# mine", "us-MyRoom ysf.example.org 42000"]));
    assert!(
        ini.contains("Hosts=/tmp/rendered/YSFHosts-merged.json\n"),
        "{ini}"
    );
    let own = own.unwrap();
    let entries: Vec<&str> = own.lines().filter(|l| !l.starts_with('#')).collect();
    assert_eq!(entries, ["US-MyRoom ysf.example.org 42000"]);

    for c in [config(&[]), config(&["# nothing yet"])] {
        let (ini, own) = rendered(&c);
        assert!(
            ini.contains("Hosts=/data/hostfiles/YSFHosts.json\n"),
            "{ini}"
        );
        assert_eq!(own, None);
    }
    let mut off = config(&["US-MyRoom 192.0.2.1 42000"]);
    off.ysf.enabled = false;
    assert_eq!(ysf_own_hosts_file(&off), None);
}

#[test]
fn yours_replace_by_name_or_id_and_add_new_ones() {
    let (list, left_out, doc) = merge(
        Some(DOWNLOADED),
        &[
            "us-kcwide ysf.example.org 42010",
            "99999 v6.example.org 42011",
            "US-MyRoom 203.0.113.4 42012",
            "XX-Other 203.0.113.5 42013",
        ],
    );
    assert_eq!(left_out, []);
    assert_eq!(doc["_attribution"], "DVRef", "the credit stays");
    // Replaced by name: the addresses (first of each family) and port are
    // yours, the rest is the listed one's.
    assert_eq!(
        list[0],
        json!({"designator": "32453", "country": "US", "name": "KCWide", "use_xx_prefix": false,
               "description": "Kansas City", "ipv4": "198.51.100.9", "ipv6": "2001:db8::9",
               "port": 42010, "user_count": "010"})
    );
    // Replaced by ID, an IPv6-only name.
    assert_eq!(
        (&list[1]["ipv4"], &list[1]["ipv6"]),
        (&Value::Null, &json!("2001:db8::6"))
    );
    // New: the free IDs below 99999 (taken by the download).
    assert_eq!(
        list[2],
        json!({"designator": "99998", "country": "US", "name": "MyRoom", "use_xx_prefix": false,
               "description": null, "ipv4": "203.0.113.4", "ipv6": null, "port": 42012,
               "user_count": "000"})
    );
    assert_eq!(
        (&list[3]["designator"], &list[3]["use_xx_prefix"]),
        (&json!("99997"), &json!(true))
    );
    let hosts = crate::hosts::YsfHosts::parse(&serde_json::to_string(&doc).unwrap()).unwrap();
    assert_eq!(hosts.find("XX-Other").unwrap().id, "99997");
}

#[test]
fn an_entry_without_an_address_or_a_listing_is_left_out() {
    let (list, left_out, _) = merge(
        Some(DOWNLOADED),
        &[
            "# first",
            "US-KCWide gone.example.org 42000",
            "12345 192.0.2.9 42000",
        ],
    );
    assert_eq!(
        left_out,
        [
            LeftOut {
                line: 2,
                entry: "US-KCWide".into(),
                why: Why::NoAddress("gone.example.org".into())
            },
            LeftOut {
                line: 3,
                entry: "12345".into(),
                why: Why::NotListed
            },
        ]
    );
    // The listed one it would have replaced stays as downloaded.
    assert_eq!((list.len(), &list[0]["ipv4"]), (2, &json!("192.0.2.1")));
    // An IP address is never looked up.
    let mut asked = Vec::new();
    let own = parse_ysf(&lines(&["US-A 192.0.2.1 1", "US-B ysf.example.org 1"])).unwrap();
    merged_hosts(Some(DOWNLOADED), &own, &mut dns(&mut asked));
    assert_eq!(asked, ["ysf.example.org"]);
}

#[test]
fn yours_alone_without_a_downloaded_list_and_after_its_update() {
    for downloaded in [None, Some("{"), Some(r#"{"reflectors": 1}"#)] {
        let (list, _, _) = merge(downloaded, &["US-MyRoom 203.0.113.4 42012"]);
        assert_eq!(list.len(), 1, "{downloaded:?}");
        assert_eq!(list[0]["designator"], "99999");
    }
    // A newer download: yours are merged into it again, the rest is new.
    let newer = DOWNLOADED.replace("Kansas City", "KC, Missouri");
    let (list, _, _) = merge(Some(&newer), &["US-KCWide 203.0.113.4 42012"]);
    assert_eq!(
        (&list[0]["description"], &list[0]["ipv4"]),
        (&json!("KC, Missouri"), &json!("203.0.113.4"))
    );
}
