use std::sync::Mutex;

use serde_json::Value;

use super::*;
use crate::apply::coverage_tests::{HOSTS, with_startup, write_hosts};
use crate::apply::tests::{EXAMPLE, Recorder, TempLayout};
use crate::apply::{apply, check_ysf_startup, reconcile};

/// The example config with these YSF lines of your own.
fn own(config: &str, lines: &[&str]) -> String {
    let quoted: Vec<String> = lines.iter().map(|l| format!("{l:?}")).collect();
    format!("{config}\n[hostfiles.own]\nysf = [{}]\n", quoted.join(", "))
}

fn merged(t: &TempLayout) -> Option<Value> {
    let text = std::fs::read_to_string(t.paths.rendered_dir.join(YSF_MERGED_HOSTS_FILE)).ok()?;
    Some(serde_json::from_str(&text).unwrap())
}

fn names(doc: &Value) -> Vec<String> {
    (doc["reflectors"].as_array().unwrap().iter())
        .map(|r| format!("{} {}", r["designator"].as_str().unwrap(), r["ipv4"]))
        .collect()
}

/// A resolver for the tests: `ysf.example.org` only.
fn look(host: &str) -> Vec<IpAddr> {
    if host == "ysf.example.org" {
        vec![IpAddr::from([198, 51, 100, 9])]
    } else {
        Vec::new()
    }
}

fn load(text: &str) -> Config {
    ferrospot_config::load_toml(text).unwrap()
}

#[test]
fn an_apply_builds_the_list_yours_restart_ysfgateway_and_link_by_name() {
    let t = TempLayout::new("own-ysf");
    write_hosts(&t, HOSTS);
    let text = own(
        &with_startup("US-MyRoom"),
        &["US-MyRoom 203.0.113.4 42000", "US-KCWide 203.0.113.5 42001"],
    );
    // The startup names one of yours: no refusal, no warning.
    assert_eq!(
        check_ysf_startup(&load(&text), &t.paths),
        StartupCheck::default()
    );
    let svc = Recorder::default();
    let report = apply(&text, &t.paths, &svc).unwrap();
    assert!(
        report.changed.contains(&"YSFHosts-own.txt".to_owned()),
        "{report:?}"
    );
    let ini = std::fs::read_to_string(t.paths.rendered_dir.join("YSFGateway.ini")).unwrap();
    assert!(
        ini.contains(&format!(
            "Hosts={}",
            t.paths.rendered_dir.join(YSF_MERGED_HOSTS_FILE).display()
        )),
        "{ini}"
    );
    let doc = merged(&t).unwrap();
    assert_eq!(
        names(&doc),
        ["32453 \"203.0.113.5\"", "99999 \"203.0.113.4\""]
    );
    assert_eq!(
        hosts_file(&t.paths),
        t.paths.rendered_dir.join(YSF_MERGED_HOSTS_FILE)
    );

    // A change of yours only restarts YSFGateway.
    let svc = Recorder::default();
    let changed = own(&with_startup("US-MyRoom"), &["US-MyRoom 203.0.113.6 42000"]);
    apply(&changed, &t.paths, &svc).unwrap();
    assert_eq!(*svc.restarted.lock().unwrap(), ["ysfgateway"]);
    assert_eq!(
        names(&merged(&t).unwrap()),
        ["32453 null", "99999 \"203.0.113.6\""]
    );

    // None left: the list and the file go, YSFGateway reads the download.
    apply(EXAMPLE, &t.paths, &Recorder::default()).unwrap();
    assert_eq!(merged(&t), None);
    assert_eq!(
        hosts_file(&t.paths),
        t.paths.hostfiles_dir.join(YSF_HOSTS_FILE)
    );
}

#[test]
fn the_startup_check_counts_yours_with_and_without_a_downloaded_list() {
    let t = TempLayout::new("own-ysf-startup");
    let mine = |startup: &str| load(&own(&with_startup(startup), &["XX-Mine 192.0.2.7 42000"]));
    // No downloaded list: yours is known; another name stays unchecked.
    assert_eq!(
        check_ysf_startup(&mine("XX-Mine"), &t.paths),
        StartupCheck::default()
    );
    let other = check_ysf_startup(&mine("US-KCWide"), &t.paths);
    assert_eq!((other.error, other.warning.is_some()), (None, true));
    // With one: both are known, a name in neither is refused.
    write_hosts(&t, HOSTS);
    assert_eq!(
        check_ysf_startup(&mine("US-KCWide"), &t.paths),
        StartupCheck::default()
    );
    assert!(
        check_ysf_startup(&mine("US-Nowhere"), &t.paths)
            .error
            .is_some()
    );
    // One that can't be read counts as none.
    write_hosts(&t, "{");
    let unread = check_ysf_startup(&mine("US-KCWide"), &t.paths);
    assert_eq!((unread.error, unread.warning.is_some()), (None, true));
}

#[test]
fn a_rebuild_follows_the_download_and_leaves_out_what_has_no_address() {
    let t = TempLayout::new("own-ysf-refresh");
    write_hosts(&t, HOSTS);
    let text = own(
        EXAMPLE,
        &[
            "US-MyRoom ysf.example.org 42000",
            "US-Gone gone.example.org 42000",
        ],
    );
    let config = load(&text);
    std::fs::create_dir_all(&t.paths.rendered_dir).unwrap();
    let left = refresh_with(&config, &t.paths, &look).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!((left[0].line, left[0].entry.as_str()), (2, "US-Gone"));
    assert_eq!(
        left_out_note(&left[0]),
        "[hostfiles.own] ysf line 2: US-Gone is left out of the YSF list: gone.example.org has no address right now"
    );
    assert_eq!(
        names(&merged(&t).unwrap()),
        ["32453 null", "99999 \"198.51.100.9\""]
    );
    // A newer download reaches the list at the next rebuild.
    write_hosts(&t, &HOSTS.replace("32453", "11111"));
    refresh_with(&config, &t.paths, &look).unwrap();
    assert_eq!(names(&merged(&t).unwrap())[0], "11111 null");
    // Each name is asked once, however many lines use it.
    let asked = Mutex::new(Vec::new());
    let twice = load(&own(
        EXAMPLE,
        &["US-A ysf.example.org 1", "US-B ysf.example.org 2"],
    ));
    refresh_with(&twice, &t.paths, &|h: &str| {
        asked.lock().unwrap().push(h.to_owned());
        look(h)
    })
    .unwrap();
    assert_eq!(*asked.lock().unwrap(), ["ysf.example.org"]);
    // An ID that isn't listed is said in words.
    let note = left_out_note(&LeftOut {
        line: 4,
        entry: "12345".into(),
        why: Why::NotListed,
    });
    assert!(note.ends_with("no listed reflector has that ID"), "{note}");
}

#[test]
fn a_rebuild_reads_the_config_on_disk_and_reports_a_failed_write() {
    let t = TempLayout::new("own-ysf-once");
    // No config, or none of yours: nothing is written.
    assert!(once(&t.paths).is_ok());
    std::fs::create_dir_all(t.paths.config.parent().unwrap()).unwrap();
    std::fs::write(
        &t.paths.config,
        own(EXAMPLE, &["US-MyRoom 192.0.2.4 42000"]),
    )
    .unwrap();
    assert!(reconcile(&t.paths, &Recorder::default()).unwrap().is_some());
    assert_eq!(names(&merged(&t).unwrap()), ["99999 \"192.0.2.4\""]);
    assert!(once(&t.paths).is_ok());
    // A directory where the list goes: the write fails, and so does removal.
    let blocked = TempLayout::new("own-ysf-blocked");
    std::fs::create_dir_all(blocked.paths.rendered_dir.join(YSF_MERGED_HOSTS_FILE)).unwrap();
    let config = load(&own(EXAMPLE, &["US-MyRoom 192.0.2.4 42000"]));
    assert!(refresh(&config, &blocked.paths).is_err());
    assert!(refresh(&load(EXAMPLE), &blocked.paths).is_err());
    // The apply goes on and only logs it.
    assert!(
        apply(
            &own(EXAMPLE, &["US-MyRoom 192.0.2.4 42000"]),
            &blocked.paths,
            &Recorder::default()
        )
        .is_ok()
    );
}

#[tokio::test(start_paused = true)]
async fn the_loop_rebuilds_on_its_interval() {
    let t = TempLayout::new("own-ysf-loop");
    std::fs::create_dir_all(t.paths.config.parent().unwrap()).unwrap();
    std::fs::create_dir_all(&t.paths.rendered_dir).unwrap();
    std::fs::write(
        &t.paths.config,
        own(EXAMPLE, &["US-MyRoom 192.0.2.4 42000"]),
    )
    .unwrap();
    let task = tokio::spawn(run(t.paths.clone(), Duration::from_secs(60)));
    // The first tick is the apply's; the next one builds it.
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_secs(61)).await;
        if merged(&t).is_some() {
            break;
        }
    }
    assert!(merged(&t).is_some());
    task.abort();

    // A rebuild that can't write goes on to the next one.
    let blocked = TempLayout::new("own-ysf-loop-blocked");
    std::fs::create_dir_all(blocked.paths.config.parent().unwrap()).unwrap();
    std::fs::create_dir_all(blocked.paths.rendered_dir.join(YSF_MERGED_HOSTS_FILE)).unwrap();
    std::fs::write(
        &blocked.paths.config,
        own(EXAMPLE, &["US-MyRoom 192.0.2.4 42000"]),
    )
    .unwrap();
    let task = tokio::spawn(run(blocked.paths.clone(), Duration::from_secs(60)));
    for _ in 0..3 {
        tokio::time::sleep(Duration::from_secs(61)).await;
    }
    assert!(!task.is_finished());
    task.abort();
}

#[test]
fn the_system_resolver_finds_an_address_and_not_a_bad_name() {
    assert!(lookup("localhost").iter().any(IpAddr::is_loopback));
    assert_eq!(lookup("no-such-host.invalid"), Vec::<IpAddr>::new());
}
