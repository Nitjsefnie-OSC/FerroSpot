//! Which slots are named, the lookup, the feed's calls, and the follower
//! against real files.

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;

use super::{Names, Naming, Slot, follow, named_slots};
use crate::dmrid::fetch::AddressPolicy;
use crate::feed::Feed;
use crate::talkgroups::{GROUPS_FILE, Source};

const BM: &str = "3102.master.brandmeister.network";
const TGIF: &str = "tgif.network";
const BOTH: &str = "pass_all_tg = [1, 2]";

/// `(address, enabled, extra TOML lines)` of a `[[dmr.networks]]` entry.
type Net<'a> = (&'a str, bool, &'a str);

/// The example config with DMR on, `duplex` as given, and these networks.
fn config(duplex: bool, networks: &[Net]) -> ferrospot_config::Config {
    let mut text = crate::apply::tests::EXAMPLE.to_owned();
    for (i, (address, enabled, extra)) in networks.iter().enumerate() {
        write!(
            text,
            "\n[[dmr.networks]]\nname = \"Net{i}\"\naddress = \"{address}\"\nenabled = {enabled}\n\
             password = \"secret\"\n{extra}\n"
        )
        .unwrap();
    }
    let mut config = ferrospot_config::load_toml(&text).unwrap();
    config.dmr.enabled = true;
    config.station.duplex = duplex;
    config
}

/// The named slots of a duplex hotspot with these networks.
fn named(networks: &[Net]) -> Vec<Slot> {
    named_slots(&config(true, networks))
}

fn slot(slot: u8, except: &[u32]) -> Slot {
    let except = except.to_vec();
    Slot { slot, except }
}

fn plain(slots: &[u8]) -> Vec<Slot> {
    slots.iter().map(|&s| slot(s, &[])).collect()
}

#[test]
fn a_slot_that_passes_everything_to_brandmeister_is_named() {
    let bm = config(true, &[(BM, true, BOTH)]);
    assert_eq!(named_slots(&bm), plain(&[1, 2]));
    // The follower gets them with the rest of the config's answer.
    assert_eq!(Source::from_config(&bm).named, plain(&[1, 2]));
    // Simplex is slot 2 alone.
    let simplex = config(false, &[(BM, true, BOTH)]);
    assert_eq!(named_slots(&simplex), plain(&[2]));
    // Only the slots it carries.
    let two = "pass_all_tg = [2]";
    assert_eq!(named(&[(BM, true, two)]), plain(&[2]));
    // A second BrandMeister network changes nothing.
    assert_eq!(named(&[(BM, true, BOTH), (BM, true, two)]), plain(&[1, 2]));
}

#[test]
fn no_names_without_dmr_or_a_brandmeister_carrier() {
    let mut off = config(true, &[(BM, true, BOTH)]);
    off.dmr.enabled = false;
    assert_eq!(named_slots(&off), []);
    assert_eq!(named(&[]), [], "no network");
    assert_eq!(named(&[(BM, true, "")]), [], "nothing carried");
    assert_eq!(named(&[(BM, false, BOTH)]), [], "turned off");
    assert_eq!(named(&[(TGIF, true, BOTH)]), [], "another network's");
    // A turned-off network doesn't count against the slot either.
    let networks = [(BM, true, BOTH), (TGIF, false, BOTH)];
    assert_eq!(named(&networks), plain(&[1, 2]));
}

/// TG 91 on a slot two networks carry may be either network's.
#[test]
fn a_slot_shared_with_another_network_is_not_named() {
    let networks = [(BM, true, BOTH), (TGIF, true, "pass_all_tg = [2]")];
    assert_eq!(named(&networks), plain(&[1]));
    let rule = "tg_dyn_rewrite = [[1, 1, 4000, 5000, 9, 9999999]]";
    assert_eq!(named(&[(BM, true, BOTH), (TGIF, true, rule)]), plain(&[2]));
}

#[test]
fn a_slot_whose_group_calls_are_renumbered_is_not_named() {
    for rule in [
        "tg_rewrite = [[2, 8, 2, 91, 1]]",
        "type_rewrite = [[2, 9990, 2, 9990, 1]]",
        // A network's private call that comes out as a talkgroup on slot 2.
        "src_rewrite = [[1, 9990, 2, 9, 1]]",
    ] {
        let one = format!("{BOTH}\n{rule}");
        assert_eq!(named(&[(BM, true, &one)]), plain(&[1]), "{rule}");
        // Also when the rule is another enabled network's.
        let on = [(BM, true, BOTH), (TGIF, true, rule)];
        assert_eq!(named(&on), plain(&[1]), "{rule}");
        let off = [(BM, true, BOTH), (TGIF, false, rule)];
        assert_eq!(named(&off), plain(&[1, 2]), "{rule}");
    }
}

/// *Radio and web* (decision 107): the slot's talkgroups reach
/// `BrandMeister` as they are, but TG 9 on the radio is whichever one was
/// selected last.
#[test]
fn a_dynamic_rule_names_the_slot_except_its_radio_side_talkgroup() {
    let rule = "pass_all_tg = [1]\n\
                tg_dyn_rewrite = [[2, 1, 4000, 5000, 9, 9999999], [2, 1, 4000, 5000, 8, 10, 91]]";
    assert_eq!(named(&[(BM, true, rule)]), [slot(1, &[]), slot(2, &[8, 9])]);
}

fn naming() -> Naming {
    Naming {
        slots: vec![slot(2, &[9])],
        names: Names::new(vec![
            (9, "Local".to_owned()),
            (91, "World-wide".to_owned()),
            (3100, "USA Nationwide".to_owned()),
        ]),
    }
}

#[test]
fn a_group_call_on_a_named_slot_gets_the_lists_name() {
    let n = naming();
    assert_eq!(n.name(Some(2), "TG 91"), Some("World-wide"));
    assert_eq!(n.name(Some(2), "TG 3100"), Some("USA Nationwide"));
    assert_eq!(n.name(Some(2), "TG 313136"), None, "not in the list");
    assert_eq!(n.name(Some(2), "TG 9"), None, "stands for another one");
    assert_eq!(n.name(Some(1), "TG 91"), None, "another slot");
    assert_eq!(n.name(None, "TG 91"), None, "no slot");
    assert_eq!(n.name(Some(2), "91"), None, "a private call to 91");
    assert_eq!(n.name(Some(2), "TG x"), None);
    assert_eq!(n.name(Some(2), "DG-ID 0"), None);
}

fn dmr_start(slot: u8, dst: u32, group: &str) -> String {
    format!(
        r#"{{"DMR":{{"timestamp":"2026-12-16T16:40:0{slot}.000Z","source":"network","action":"start","slot":{slot},"src_id":1234567,"dst_id":{dst},"group":"{group}","src_info":"N0CALL"}}}}"#
    )
}

#[tokio::test]
async fn the_feed_names_calls_as_they_start_and_sends_the_name() {
    let feed = Feed::default();
    feed.apply("mmdvm-host", dmr_start(2, 91, "yes").as_bytes(), "now");
    assert_eq!(feed.snapshot().last_heard[0].to_name, None, "no list yet");

    feed.set_talkgroups(Some(Arc::new(naming())));
    // The call already listed keeps its number alone.
    assert_eq!(feed.snapshot().last_heard[0].to_name, None);
    // Nor does a later message name it: only the one that starts a call.
    let mode = r#"{"MMDVM":{"timestamp":"t1","mode":"DMR"}}"#;
    feed.apply("mmdvm-host", mode.as_bytes(), "now");
    assert_eq!(feed.snapshot().last_heard[0].state, "start");
    assert_eq!(feed.snapshot().last_heard[0].to_name, None);
    feed.apply("mmdvm-host", dmr_start(2, 3100, "yes").as_bytes(), "now");
    let s = feed.snapshot();
    assert_eq!(s.last_heard[0].to, "TG 3100");
    assert_eq!(s.last_heard[0].to_name.as_deref(), Some("USA Nationwide"));
    assert_eq!(s.last_heard[1].to_name, None, "the superseded call is left");
    let json = serde_json::to_value(&s).unwrap();
    assert_eq!(json["last_heard"][0]["to_name"], "USA Nationwide");
    assert!(json["last_heard"][1].get("to_name").is_none(), "{json}");
    // The name stays when the call ends.
    let end = r#"{"DMR":{"timestamp":"t9","action":"end","slot":2,"duration":5.1}}"#;
    feed.apply("mmdvm-host", end.as_bytes(), "now");
    let s = feed.snapshot();
    assert_eq!(s.last_heard[0].state, "end");
    assert_eq!(s.last_heard[0].to_name.as_deref(), Some("USA Nationwide"));

    // A private call, a slot that isn't named and an unknown talkgroup.
    feed.apply("mmdvm-host", dmr_start(2, 91, "no").as_bytes(), "now");
    assert_eq!(feed.snapshot().last_heard[0].to_name, None);
    feed.apply("mmdvm-host", dmr_start(1, 91, "yes").as_bytes(), "now");
    assert_eq!(feed.snapshot().last_heard[0].to_name, None);
    feed.apply("mmdvm-host", dmr_start(2, 313_136, "yes").as_bytes(), "now");
    assert_eq!(feed.snapshot().last_heard[0].to_name, None);

    // Without a list again, new calls have no name; named ones keep theirs.
    feed.set_talkgroups(None);
    feed.apply("mmdvm-host", dmr_start(2, 91, "yes").as_bytes(), "now");
    let s = feed.snapshot();
    assert_eq!(s.last_heard[0].to_name, None);
    assert!(s.last_heard.iter().any(|c| c.to_name.is_some()));
}

/// The name reaches the typed stream's `call` event too.
#[tokio::test]
async fn the_stream_carries_the_name() {
    let feed = Feed::default();
    feed.set_talkgroups(Some(Arc::new(naming())));
    feed.apply("mmdvm-host", dmr_start(2, 91, "yes").as_bytes(), "now");
    let (_, snapshot) = feed.snapshot_event(crate::stream::Topics::DEFAULT);
    assert!(snapshot.contains(r#""to_name":"World-wide""#), "{snapshot}");
}

struct Rig {
    dir: std::path::PathBuf,
    feed: Arc<Feed>,
    tx: watch::Sender<Option<Source>>,
    task: tokio::task::JoinHandle<()>,
    calls: u32,
}

impl Rig {
    fn start(tag: &str, named: Vec<Slot>) -> Self {
        let dir = std::env::temp_dir().join(format!("fsp-tgnames-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let feed = Arc::new(Feed::default());
        let (tx, rx) = watch::channel(Some(source(named)));
        let task = tokio::spawn(follow(
            Arc::clone(&feed),
            dir.clone(),
            rx,
            Duration::from_millis(10),
        ));
        Self {
            dir,
            feed,
            tx,
            task,
            calls: 0,
        }
    }

    fn write(&self, text: &str) {
        std::fs::write(self.dir.join(GROUPS_FILE), text).unwrap();
    }

    /// The name a call to TG 91 on slot 2 gets now.
    fn name(&mut self) -> Option<String> {
        self.calls += 1;
        let now = format!("t{}", self.calls);
        self.feed
            .apply("mmdvm-host", dmr_start(2, 91, "yes").as_bytes(), &now);
        self.feed.snapshot().last_heard[0].to_name.clone()
    }

    async fn until(&mut self, want: Option<&str>) {
        for _ in 0..300 {
            if self.name().as_deref() == want {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("timed out waiting for the name {want:?}");
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.task.abort();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn source(named: Vec<Slot>) -> Source {
    Source {
        enabled: false,
        url: String::new(),
        callsign: "N0CALL".into(),
        needed: false,
        named,
        addresses: AddressPolicy::Any,
    }
}

#[tokio::test]
async fn the_follower_reads_the_file_when_it_appears_and_when_it_changes() {
    let mut rig = Rig::start("file", plain(&[2]));
    tokio::time::sleep(Duration::from_millis(40)).await;
    assert_eq!(rig.name(), None, "no file yet");

    rig.write(r#"{"91": "World-wide"}"#);
    rig.until(Some("World-wide")).await;
    // The user's own file, in the line form (a different size: a new stamp).
    rig.write("91 Worldwide talk\n");
    rig.until(Some("Worldwide talk")).await;
    // Unreadable: no names, rather than the old ones.
    rig.write("{\"91\": ");
    rig.until(None).await;
    rig.write(r#"{"91": "Back"}"#);
    rig.until(Some("Back")).await;
    std::fs::remove_file(rig.dir.join(GROUPS_FILE)).unwrap();
    rig.until(None).await;
}

#[tokio::test]
async fn the_follower_follows_the_config_and_ends_with_its_channel() {
    let mut rig = Rig::start("config", Vec::new());
    rig.write(r#"{"91": "World-wide"}"#);
    tokio::time::sleep(Duration::from_millis(40)).await;
    assert_eq!(rig.name(), None, "no slot is named");

    rig.tx.send_replace(Some(source(plain(&[2]))));
    rig.until(Some("World-wide")).await;
    rig.tx.send_replace(Some(source(plain(&[1]))));
    rig.until(None).await;
    rig.tx.send_replace(None);
    rig.until(None).await;

    let (tx, rx) = watch::channel(None);
    let task = tokio::spawn(follow(
        Arc::clone(&rig.feed),
        rig.dir.clone(),
        rx,
        Duration::from_secs(3600),
    ));
    drop(tx);
    tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .expect("the task ends")
        .unwrap();
}

/// The talkgroup link control selected, as the link state names it.
fn selected(feed: &Feed) -> std::collections::BTreeMap<u8, String> {
    feed.snapshot().dmr_selected_tg_names
}

async fn until_selected(feed: &Feed, want: &[(u8, &str)]) {
    let want: std::collections::BTreeMap<u8, String> =
        want.iter().map(|&(s, n)| (s, n.to_owned())).collect();
    for _ in 0..300 {
        if selected(feed) == want {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("timed out waiting for {want:?}, have {:?}", selected(feed));
}

/// #245: the selected talkgroup's name follows the config and the list,
/// not only the selection.
#[tokio::test]
async fn the_selected_talkgroups_name_follows_the_config_and_the_list() {
    let bm = named(&[(BM, true, BOTH)]);
    let mut rig = Rig::start("selected", bm.clone());
    // Selected before the list arrives (first start): named once it does.
    rig.feed.set_dmr_selected(2, Some(91));
    tokio::time::sleep(Duration::from_millis(40)).await;
    assert_eq!(selected(&rig.feed), [].into());
    rig.write(r#"{"91": "World-wide"}"#);
    until_selected(&rig.feed, &[(2, "World-wide")]).await;

    // A config apply that adds another network on the slot: no name, and a
    // `link` event that says so.
    let mut rx = rig.feed.hub().subscribe();
    let shared = named(&[(BM, true, BOTH), (TGIF, true, "pass_all_tg = [2]")]);
    rig.tx.send_replace(Some(source(shared)));
    until_selected(&rig.feed, &[]).await;
    let event = rx.try_recv().unwrap();
    assert_eq!(event.kind, crate::stream::Kind::Link);
    let data: serde_json::Value = serde_json::from_str(&event.data).unwrap();
    assert_eq!(data["dmr_selected_tg_names"], serde_json::json!({}));
    assert_eq!(data["dmr_selected_tg"], serde_json::json!({"2": 91}));
    rig.tx.send_replace(Some(source(bm)));
    until_selected(&rig.feed, &[(2, "World-wide")]).await;
    assert_eq!(rig.name().as_deref(), Some("World-wide"));
}

/// A BrandMeister-only hotspot whose rules renumber group calls (the
/// fixture's `tg_dyn_rewrite`, a `tg_rewrite`): the renumbered talkgroups
/// get no name, on a call or in the link state.
#[test]
fn renumbered_talkgroups_get_no_name_on_a_bm_only_hotspot() {
    let names = Names::new(vec![
        (9, "Local".to_owned()),
        (3100, "USA Nationwide".to_owned()),
    ]);
    let dynamic =
        "pass_all_tg = [1]\ntg_dyn_rewrite = [[2, 5000090, 5004000, 5005000, 9, 999910, 9990]]";
    let rewrite = "pass_all_tg = [1, 2]\ntg_rewrite = [[2, 9, 2, 3100, 1]]";
    for (rule, tg9, selected_3100) in [
        (dynamic, None, Some("USA Nationwide")),
        (rewrite, None, None),
    ] {
        let feed = Feed::default();
        let naming = Naming {
            slots: named(&[(BM, true, rule)]),
            names: names.clone(),
        };
        feed.set_talkgroups(Some(Arc::new(naming)));
        feed.apply("mmdvm-host", dmr_start(2, 9, "yes").as_bytes(), "now");
        assert_eq!(
            feed.snapshot().last_heard[0].to_name.as_deref(),
            tg9,
            "{rule}"
        );
        feed.set_dmr_selected(2, Some(3100));
        let want = selected_3100.map(|n| (2, n.to_owned()));
        assert_eq!(selected(&feed), want.into_iter().collect(), "{rule}");
        feed.set_dmr_selected(2, Some(9));
        assert_eq!(selected(&feed), [].into(), "{rule}");
    }
}
