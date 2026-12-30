//! Scrubbing real-hardware captures before they become fixtures (#721, SR-20).
//!
//! Every callsign becomes a pseudonym `X<digit><letters>` of the same length
//! (ITU issues no single-letter `X` prefix, so it can't be a real call), and
//! every station DMR ID one of `99999xx`. Pseudonyms follow the order of first
//! appearance across all the files of one run, never a hash (the callsign
//! space is small enough to reverse a hash), so a station keeps one pseudonym
//! in every file and the same input gives byte-identical output. Names,
//! positions, addresses, device identifiers and secrets are blanked
//! (`blank`).
//!
//! It fails closed: a callsign- or ID-shaped token the scrub didn't learn
//! from a field or log position it knows, or one still left in the output,
//! is an error, and then nothing is written.

use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;

use serde_json::Value;

use crate::capture::{Event, Record};

mod blank;

pub use blank::offending_addresses;

/// Callsign-shaped tokens that are public reference data, not stations: the
/// `MMDVM_HS` hat firmware's author string.
pub const STAYS: &[&str] = &["CA6JAU"];
/// The DMR ID of the station named with `--own`; other stations count up.
pub const OWN_ID: u64 = 9_999_900;
const ID_LAST: u64 = 9_999_999;
/// DMR IDs below this are services (parrot 9990, echo 4000) and stay.
const STATION_ID_MIN: u64 = 1_000_000;
/// Log words after which a callsign or ID is a station.
const BEFORE_STATION: &[&str] = &["from", "to", "at", "by", "via", "callsign", "id"];
/// Log words after which a 7- or 9-digit number is not a station.
const BEFORE_NOT_STATION: &[&str] = &["tg", "loaded"];
/// JSON keys whose values are free text, not one callsign field.
const FREE_TEXT_KEYS: &[&str] = &["message", "description", "value"];

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ScrubError {
    #[error(
        "{file} record {record}: {what} `{token}` in a place the scrub doesn't know, so nothing \
         was written (`--keep` is only for an operator's written consent)"
    )]
    Unknown {
        file: String,
        record: usize,
        what: &'static str,
        token: String,
    },
    #[error("no pseudonym left for {0}-character callsigns")]
    CallsExhausted(usize),
    #[error("more than 99 station DMR IDs: split the capture")]
    IdsExhausted,
    #[error("more than 241 addresses: split the capture")]
    AddressesExhausted,
}

#[derive(Debug, Default)]
pub struct Options {
    /// Our station: it becomes the first pseudonym of its length (`X1AA`
    /// for a 4-character call) and its DMR ID [`OWN_ID`].
    pub own: Option<String>,
    /// Callsigns kept as they are, with written consent (#147).
    pub keep: Vec<String>,
}

#[derive(Debug)]
pub struct Scrubbed {
    /// The scrubbed records, one list per input file, in input order.
    pub files: Vec<Vec<Record>>,
    /// Records that aren't MQTT, passed through unchanged.
    pub not_mqtt: usize,
    /// `real -> pseudonym`, for checking on stderr only, never for the repo.
    pub map: Vec<(String, String)>,
}

/// Whether `t` has the shape of an amateur callsign: a one- or two-character
/// prefix with a letter, one digit, and one to four letters. Upper case only,
/// as the upstream services write them.
#[must_use]
pub fn is_callsign(t: &str) -> bool {
    let b = t.as_bytes();
    if !b
        .iter()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    {
        return false;
    }
    let letters = b
        .iter()
        .rev()
        .take_while(|c| c.is_ascii_uppercase())
        .count();
    let (rest, _) = b.split_at(b.len() - letters);
    let Some((digit, prefix)) = rest.split_last() else {
        return false;
    };
    (1..=4).contains(&letters)
        && digit.is_ascii_digit()
        && (1..=2).contains(&prefix.len())
        && prefix.iter().any(u8::is_ascii_uppercase)
}

/// Whether `t` is in the pseudonym pool `X<1-9><letters>`.
#[must_use]
pub fn is_pseudonym(t: &str) -> bool {
    let b = t.as_bytes();
    matches!(b, [b'X', b'1'..=b'9', rest @ ..] if !rest.is_empty() && rest.iter().all(u8::is_ascii_uppercase))
}

/// Pseudonym number `idx` among those `len` characters long.
fn pseudonym(len: usize, idx: usize) -> Option<String> {
    let k = len.checked_sub(2).filter(|k| *k > 0)?;
    let cap = 26_usize.checked_pow(u32::try_from(k).ok()?)?;
    let digit = 1 + idx / cap;
    if digit > 9 {
        return None;
    }
    let mut n = idx % cap;
    let mut letters = vec!['A'; k];
    for slot in letters.iter_mut().rev() {
        *slot = char::from(b'A' + u8::try_from(n % 26).ok()?);
        n /= 26;
    }
    Some(format!(
        "X{digit}{}",
        letters.into_iter().collect::<String>()
    ))
}

/// The ASCII alphanumeric runs of `s` and their byte offsets.
fn words(s: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in s.char_indices().chain(std::iter::once((s.len(), ' '))) {
        match (c.is_ascii_alphanumeric(), start) {
            (true, None) => start = Some(i),
            (false, Some(st)) => {
                out.push((st, s.get(st..i).unwrap_or_default()));
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// A 7- or 9-digit number (a station ID, or one with a 2-digit hotspot
/// suffix) as its 7-digit station part and the suffix.
fn station_id(w: &str) -> Option<(u64, &str)> {
    if !w.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let (base, suffix) = match w.len() {
        7 => (w, ""),
        9 => w.split_at(7),
        _ => return None,
    };
    base.parse().ok().map(|n| (n, suffix))
}

fn lower_in(w: Option<&str>, list: &[&str]) -> bool {
    w.is_some_and(|w| list.contains(&w.to_ascii_lowercase().as_str()))
}

/// The callsign- and station-ID-shaped tokens of `text` that a committed
/// capture may not hold: not a pseudonym, not on [`STAYS`] or `keep`, or an
/// ID outside `99999xx`. Used by the guard test and on the scrub's output.
#[must_use]
pub fn offenders(text: &str, keep: &[String]) -> Vec<String> {
    let ws = words(text);
    let mut out = Vec::new();
    for (i, &(start, w)) in ws.iter().enumerate() {
        let prev = i.checked_sub(1).and_then(|p| ws.get(p)).map(|p| p.1);
        let after_dot = start > 0 && text.as_bytes().get(start - 1) == Some(&b'.');
        let bad_call = is_callsign(w)
            && !is_pseudonym(w)
            && !STAYS.contains(&w)
            && !keep.iter().any(|k| k == w);
        let bad_id = !after_dot
            && !lower_in(prev, BEFORE_NOT_STATION)
            && station_id(w).is_some_and(|_| !w.starts_with("99999"));
        if bad_call || bad_id {
            out.push(w.to_owned());
        }
    }
    out
}

/// [`offenders`] in the values of a JSON document, never its object keys:
/// upstream message keys such as m17-gateway's `M17GNSS` have the callsign
/// shape. A number under a key that says it isn't a station (`tg`) is
/// checked with that key before it, as in a log line.
#[must_use]
pub fn json_offenders(v: &Value, keep: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    json_walk(v, "", keep, &mut out);
    out
}

fn json_walk(v: &Value, key: &str, keep: &[String], out: &mut Vec<String>) {
    let leaf = |text: &str| {
        if lower_in(Some(key), BEFORE_NOT_STATION) {
            offenders(&format!("{key} {text}"), keep)
        } else {
            offenders(text, keep)
        }
    };
    match v {
        Value::Object(map) => map.iter().for_each(|(k, c)| json_walk(c, k, keep, out)),
        Value::Array(items) => items.iter().for_each(|c| json_walk(c, key, keep, out)),
        Value::String(s) => out.extend(leaf(s)),
        Value::Number(n) => out.extend(leaf(&n.to_string())),
        Value::Bool(_) | Value::Null => {}
    }
}

#[derive(Debug, Default)]
struct State {
    own: Option<String>,
    keep: Vec<String>,
    calls: BTreeMap<String, String>,
    next_call: BTreeMap<usize, usize>,
    id_order: Vec<u64>,
    own_ids: BTreeSet<u64>,
    ids: BTreeMap<u64, u64>,
    ips: BTreeMap<IpAddr, IpAddr>,
    replace: bool,
}

/// An error before it gets its file and record.
type Miss = (&'static str, String);
/// Replace bytes `start..end` of a string with the text.
type Edit = (usize, usize, String);

impl State {
    fn stays(&self, c: &str) -> bool {
        STAYS.contains(&c) || self.keep.iter().any(|k| k == c)
    }

    fn note_call(&mut self, c: &str) -> Result<(), ScrubError> {
        if self.replace || self.stays(c) || self.calls.contains_key(c) {
            return Ok(());
        }
        let idx = self.next_call.entry(c.len()).or_insert(1);
        let p = pseudonym(c.len(), *idx).ok_or(ScrubError::CallsExhausted(c.len()))?;
        *idx += 1;
        self.calls.insert(c.to_owned(), p);
        Ok(())
    }

    fn note_id(&mut self, n: u64) {
        if !self.replace && !self.id_order.contains(&n) {
            self.id_order.push(n);
        }
    }

    fn call(&self, c: &str) -> Result<String, Miss> {
        if self.stays(c) {
            return Ok(c.to_owned());
        }
        self.calls.get(c).cloned().ok_or(("callsign", c.to_owned()))
    }

    fn id(&self, n: u64) -> Result<u64, Miss> {
        self.ids.get(&n).copied().ok_or(("DMR ID", n.to_string()))
    }

    /// Visits one JSON value under `key`; `text` is set inside a `Text`
    /// object, with its `mode`.
    fn value(&mut self, v: &mut Value, key: &str, ctx: &Ctx) -> Result<(), Fail> {
        let lk = key.to_ascii_lowercase();
        if !v.is_object() && !v.is_array() && self.blank_value(&lk, v) {
            return Ok(());
        }
        match v {
            Value::Object(map) => {
                let inner = Ctx {
                    group: map.get("group").and_then(Value::as_str) == Some("yes"),
                    packet: key == "M17Packet",
                    text: (key == "Text").then(|| {
                        map.get("mode")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned()
                    }),
                };
                let info = map.get("src_info").and_then(Value::as_str);
                if let (Some(id), Some(info)) = (map.get("src_id").and_then(Value::as_u64), info)
                    && self.own.as_deref() == info.split_whitespace().next()
                {
                    self.own_ids.insert(id);
                }
                for (k, child) in map.iter_mut() {
                    self.value(child, k, &inner)?;
                }
            }
            Value::Array(items) => {
                for item in items {
                    self.value(item, key, ctx)?;
                }
            }
            Value::Number(n) if lk == "src_id" || (lk == "dst_id" && !ctx.group) => {
                if let Some(id) = n.as_u64().filter(|id| *id >= STATION_ID_MIN) {
                    self.note_id(id);
                    if self.replace {
                        *v = self.id(id)?.into();
                    }
                }
            }
            Value::String(s) => {
                let new = self.string(s, &lk, ctx)?;
                if self.replace {
                    *s = new;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn string(&mut self, s: &str, lk: &str, ctx: &Ctx) -> Result<String, Fail> {
        let first = s.split_whitespace().next().unwrap_or("");
        let lead = words(s).first().filter(|(at, _)| *at == 0).map(|w| w.1);
        Ok(match lk {
            "src_ext" => "R".repeat(s.len()),
            "value" if ctx.text.as_deref() == Some("D-Star") => "X".repeat(s.chars().count()),
            // An M17 SMS is free text like slow data, and a data packet can
            // carry any payload (a position, a name): blanked, length kept.
            "text" if ctx.packet => "X".repeat(s.chars().count()),
            "data" if ctx.packet => "0".repeat(s.len()),
            "value" if ctx.text.is_some() => self.alias(s)?,
            "src_info" if is_callsign(first) => {
                self.note_call(first)?;
                if self.replace {
                    self.call(first)?
                } else {
                    String::new()
                }
            }
            "src_info" => match station_id(first) {
                Some((n, suffix)) => {
                    self.note_id(n);
                    if self.replace {
                        format!("{}{suffix}", self.id(n)?)
                    } else {
                        String::new()
                    }
                }
                None => first.to_owned(),
            },
            _ => {
                if let Some(c) = lead.filter(|c| is_callsign(c) && !FREE_TEXT_KEYS.contains(&lk)) {
                    self.note_call(c)?;
                }
                self.text(s)?
            }
        })
    }

    /// A talker alias becomes its station's pseudonym; the name goes.
    fn alias(&mut self, s: &str) -> Result<String, Fail> {
        match words(s).first().map(|w| w.1).filter(|w| is_callsign(w)) {
            Some(c) => {
                self.note_call(c)?;
                Ok(if self.replace {
                    self.call(c)?
                } else {
                    String::new()
                })
            }
            None => Ok(String::new()),
        }
    }

    /// Scrubs free text (a log line, a message), editing the original
    /// offsets so nothing is scrubbed twice.
    fn text(&mut self, s: &str) -> Result<String, Fail> {
        let lower = s.to_ascii_lowercase();
        let mut edits: Vec<Edit> = Vec::new();
        let quoted = |from: usize| -> Option<(usize, usize)> {
            let (q, open) = s
                .get(from..)?
                .char_indices()
                .find(|c| c.1 == '"' || c.1 == '\'')?;
            let start = from + q + 1;
            let len = s.get(start..)?.find(open)?;
            Some((start, start + len))
        };
        if let Some(at) = lower.find("slow data text")
            && let Some((a, b)) = quoted(at)
        {
            edits.push((a, b, "X".repeat(s.get(a..b).unwrap_or("").chars().count())));
        }
        if let Some(at) = lower.find("talker alias")
            && let Some((a, b)) = quoted(at)
        {
            edits.push((a, b, self.alias(s.get(a..b).unwrap_or(""))?));
        }
        self.blank_text(s, &mut edits)?;
        let ws = words(s);
        let free = |edits: &[Edit], a: usize, b: usize| edits.iter().all(|e| b <= e.0 || a >= e.1);
        let mut suffix_next = false;
        for (i, &(at, w)) in ws.iter().enumerate() {
            let end = at + w.len();
            if !free(&edits, at, end) {
                suffix_next = false;
                continue;
            }
            let prev = i.checked_sub(1).and_then(|p| ws.get(p)).map(|p| p.1);
            let sep = ws
                .get(i.wrapping_sub(1))
                .and_then(|p| s.get(p.0 + p.1.len()..at));
            let after_dot = sep == Some(".");
            if suffix_next && sep.is_some_and(|p| p == "-" || p.trim_start() == "/") {
                edits.push((at, end, "R".repeat(w.len())));
                suffix_next = false;
                continue;
            }
            suffix_next = false;
            if is_callsign(w) {
                if lower_in(prev, BEFORE_STATION) {
                    self.note_call(w)?;
                }
                if self.replace {
                    edits.push((at, end, self.call(w)?));
                }
                suffix_next = true;
            } else if let Some((n, suffix)) = station_id(w)
                && !after_dot
                && !lower_in(prev, BEFORE_NOT_STATION)
            {
                if lower_in(prev, BEFORE_STATION) {
                    self.note_id(n);
                }
                if self.replace {
                    edits.push((at, end, format!("{}{suffix}", self.id(n)?)));
                }
            }
        }
        Ok(apply(s, edits))
    }
}

/// `s` with each `(start, end, text)` edit made; an edit that overlaps an
/// earlier one (a key's value that is also an address) is dropped.
fn apply(s: &str, mut edits: Vec<Edit>) -> String {
    edits.sort_by_key(|e| e.0);
    let mut out = String::with_capacity(s.len());
    let mut pos = 0;
    for (a, b, fill) in edits {
        if a >= pos {
            out.push_str(s.get(pos..a).unwrap_or(""));
            out.push_str(&fill);
            pos = b;
        }
    }
    out.push_str(s.get(pos..).unwrap_or(""));
    out
}

#[derive(Debug, Default)]
struct Ctx {
    group: bool,
    /// Inside m17-gateway's `M17Packet`.
    packet: bool,
    text: Option<String>,
}

#[derive(Debug)]
enum Fail {
    Scrub(ScrubError),
    Miss(Miss),
}

impl From<ScrubError> for Fail {
    fn from(e: ScrubError) -> Self {
        Self::Scrub(e)
    }
}

impl From<Miss> for Fail {
    fn from(m: Miss) -> Self {
        Self::Miss(m)
    }
}

/// Scrubs every file of one run with one shared mapping. `files` are
/// `(name, records)`; nothing comes back unless every record scrubbed clean.
pub fn scrub(files: &[(String, Vec<Record>)], opts: &Options) -> Result<Scrubbed, ScrubError> {
    let mut st = State {
        own: opts.own.clone(),
        keep: opts.keep.clone(),
        ..State::default()
    };
    if let Some(own) = &opts.own {
        let p = pseudonym(own.len(), 0).ok_or(ScrubError::CallsExhausted(own.len()))?;
        st.calls.insert(own.clone(), p);
    }
    let mut out = Vec::new();
    let mut not_mqtt = 0;
    for replace in [false, true] {
        st.replace = replace;
        if replace {
            let mut next = OWN_ID + 1;
            for &n in &st.id_order {
                let id = if st.own_ids.contains(&n) {
                    OWN_ID
                } else {
                    next += 1;
                    next - 1
                };
                if id > ID_LAST {
                    return Err(ScrubError::IdsExhausted);
                }
                st.ids.insert(n, id);
            }
        }
        out.clear();
        for (name, records) in files {
            let mut done = Vec::with_capacity(records.len());
            for (i, rec) in records.iter().enumerate() {
                let mut rec = rec.clone();
                let at = |what, token| ScrubError::Unknown {
                    file: name.clone(),
                    record: i + 1,
                    what,
                    token,
                };
                if let Event::Mqtt { payload, .. } = &mut rec.event {
                    match st.value(payload, "", &Ctx::default()) {
                        Err(Fail::Scrub(e)) => return Err(e),
                        Err(Fail::Miss((what, token))) => return Err(at(what, token)),
                        Ok(()) => {}
                    }
                    if replace && let Some(token) = json_offenders(payload, &st.keep).pop() {
                        return Err(at("token left after the scrub", token));
                    }
                } else if replace {
                    not_mqtt += 1;
                }
                done.push(rec);
            }
            out.push(done);
        }
    }
    let mut map: Vec<_> = st.calls.into_iter().collect();
    map.extend(st.ids.iter().map(|(a, b)| (a.to_string(), b.to_string())));
    Ok(Scrubbed {
        files: out,
        not_mqtt,
        map,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callsign_shapes() {
        for c in [
            "XX0AB", "XX0ABC", "X1AA", "X0A", "XX0ABCD", "C0AB", "0X1AB", "X0AB",
        ] {
            assert!(is_callsign(c), "{c}");
        }
        for w in [
            "P25", "M17", "REF030C", "ADF7021", "CQCQCQ", "22T15", "845Z", "4c8bdfc", "TG", "",
        ] {
            assert!(!is_callsign(w), "{w}");
        }
        assert!(is_pseudonym("X1AA") && is_pseudonym("X9ZZZ"));
        assert!(!is_pseudonym("XX1AB") && !is_pseudonym("X0AB") && !is_pseudonym("X1"));
    }

    #[test]
    fn pseudonyms_count_up_and_run_out() {
        assert_eq!(pseudonym(4, 0).as_deref(), Some("X1AA"));
        assert_eq!(pseudonym(4, 1).as_deref(), Some("X1AB"));
        assert_eq!(pseudonym(4, 26).as_deref(), Some("X1BA"));
        assert_eq!(pseudonym(4, 676).as_deref(), Some("X2AA"));
        assert_eq!(pseudonym(3, 233).as_deref(), Some("X9Z"));
        assert_eq!(pseudonym(3, 234), None);
        assert_eq!(pseudonym(2, 0), None);
    }

    /// Scrubs one record with this payload; its scrubbed payload.
    pub(super) fn one(payload: &str) -> Result<String, ScrubError> {
        let line = format!(r#"{{"t":0,"kind":"mqtt","topic":"x/json","payload":{payload}}}"#);
        let recs = crate::capture::read(line.replace('\n', "").as_bytes()).unwrap();
        let done = scrub(&[("x".to_owned(), recs)], &Options::default())?;
        Ok(done.files[0][0].event.as_mqtt().unwrap().1.to_string())
    }

    #[test]
    fn station_fields_and_aliases() {
        let out = one(
            r#"{"DMR":[{"src_id":9990,"src_info":"9990 Parrot"},{"src_id":9990001,"src_info":"9990001"},
                      {"src_info":"ALL"}],"Text":{"mode":"DMR","value":"hello there"}}"#,
        );
        assert_eq!(
            out.unwrap(),
            r#"{"DMR":[{"src_id":9990,"src_info":"9990"},{"src_id":9999901,"src_info":"9999901"},{"src_info":"ALL"}],"Text":{"mode":"DMR","value":""}}"#
        );
        // Slow data that quotes a talker alias stays one blanked text.
        let out = one(r#""slow data text = \"talker alias 'XX0ABC'\"""#).unwrap();
        let xs = "X".repeat("talker alias 'XX0ABC'".len());
        assert_eq!(out, format!(r#""slow data text = \"{xs}\"""#));
        // A 7-digit talkgroup on a group call isn't a station, but the
        // guard can't tell, so the run fails rather than guess.
        let err = one(r#"{"DMR":{"dst_id":3101234,"group":"yes"}}"#).unwrap_err();
        let left = "token left after the scrub";
        assert!(matches!(err, ScrubError::Unknown { what, .. } if what == left));
    }

    #[test]
    fn m17_records_scrub_clean() {
        // The message key has the callsign shape; only values are checked.
        let gnss = one(
            r#"{"M17GNSS":{"timestamp":"t4","source":"rf","src_callsign":"XX0ABC",
                "data_source":1,"station_type":2,"latitude":39.5,"longitude":-98.35,
                "altitude":39,"speed":62,"bearing":35}}"#,
        )
        .unwrap();
        assert!(gnss.contains(r#""src_callsign":"X1AAAB""#), "{gnss}");
        assert!(!gnss.contains("XX0ABC"), "{gnss}");
        // SMS text and packet data are blanked, keeping their length.
        let sms = one(
            r#"{"M17Packet":{"timestamp":"t2","source":"rf","src_callsign":"XX0ABC",
                "dst_callsign":"XX0DEF","protocol":5,"length":32,
                "text":"Fred here, 555-0100 Springfield","can":0}}"#,
        )
        .unwrap();
        let xs = "X".repeat("Fred here, 555-0100 Springfield".len());
        assert!(sms.contains(&format!(r#""text":"{xs}""#)), "{sms}");
        assert!(!sms.contains("XX0") && !sms.contains("555"), "{sms}");
        let data = one(
            r#"{"M17Packet":{"timestamp":"t3","source":"network","src_callsign":"XX0ABC",
                "dst_callsign":"ALL","protocol":129,"length":3,"data":"81DEAD","can":0}}"#,
        )
        .unwrap();
        assert!(data.contains(r#""data":"000000""#), "{data}");
        assert!(data.contains(r#""dst_callsign":"ALL""#), "{data}");
        // Outside a packet, `text` and `data` are ordinary fields.
        let other = one(r#"{"Other":{"data":"81DEAD","text":"hello"}}"#).unwrap();
        assert_eq!(other, r#"{"Other":{"data":"81DEAD","text":"hello"}}"#);
    }

    #[test]
    fn json_offenders_skip_keys() {
        let v: Value = serde_json::from_str(
            r#"{"M17GNSS":{"src_callsign":"XX0ABC","tg":3101234,"ids":[3204551],"n":0.1234567,"on":true,"off":null}}"#,
        )
        .unwrap();
        assert_eq!(json_offenders(&v, &[]), ["3204551", "XX0ABC"]);
    }

    #[test]
    fn pools_run_out() {
        let text = |items: Vec<String>| format!("{:?}", items.join(" "));
        let letters = || 'A'..='Z';
        let calls = letters().flat_map(|a| letters().map(move |b| format!("from {a}0{b}")));
        let err = one(&text(calls.take(234).collect()));
        assert_eq!(err, Err(ScrubError::CallsExhausted(3)));
        let ids = (0..100).map(|i| format!("from {}", 9_990_100 + i));
        assert_eq!(one(&text(ids.collect())), Err(ScrubError::IdsExhausted));
    }

    #[test]
    fn offenders_skip_fractions_talkgroups_and_counts() {
        let keep = vec!["XX0KEP".to_owned()];
        let text = "0.1234567 TG 3101234 Loaded 3204551 IDs X1AA CA6JAU XX0KEP 9999901";
        assert_eq!(offenders(text, &keep), Vec::<String>::new());
        assert_eq!(
            offenders("from XX0AB id 3101234 x 310123401", &[]),
            ["XX0AB", "3101234", "310123401"]
        );
    }
}
