//! The scrub's blanking rules (#721): positions, addresses, device
//! identifiers and secrets get fixed placeholders, not pseudonyms.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde_json::Value;

use super::{Edit, Fail, ScrubError, State, words};

const POSITION_KEYS: &[&str] = &[
    "lat",
    "latitude",
    "lon",
    "lng",
    "longitude",
    "alt",
    "altitude",
];
const REDACT_KEYS: &[&str] = &[
    "password", "passwd", "secret", "token", "apikey", "api_key", "key", "ssid", "hostname",
    "host", "mac", "serial",
];
/// `<word>: <value>` / `<word>=<value>` in text: `true` replaces the value
/// with `REDACTED`, `false` with zeros of the same length.
const TEXT_KEYS: &[(&str, bool)] = &[
    ("password", true),
    ("passwd", true),
    ("secret", true),
    ("token", true),
    ("apikey", true),
    ("ssid", true),
    ("hostname", true),
    ("udid", false),
];
/// Words after which every decimal number in a line is a coordinate.
const POSITION_WORDS: &[&str] = &["gps", "position", "latitude", "longitude", "aprs"];
const BY_ID: &str = "/dev/serial/by-id/";
const MAC: &str = "02:00:00:00:00:00";

fn zero_digits(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect()
}

impl State {
    /// A JSON value whose key says it is a position, a secret or a device
    /// identifier; `true` when it was handled here.
    pub(super) fn blank_value(&self, lk: &str, v: &mut Value) -> bool {
        let new: Value = match &*v {
            Value::Number(n) if POSITION_KEYS.contains(&lk) => {
                if n.is_f64() {
                    0.0.into()
                } else {
                    0.into()
                }
            }
            Value::String(_) if REDACT_KEYS.contains(&lk) => "REDACTED".into(),
            Value::String(s) if POSITION_KEYS.contains(&lk) => zero_digits(s).into(),
            Value::String(s) if lk == "udid" => "0".repeat(s.len()).into(),
            _ => return false,
        };
        if self.replace {
            *v = new;
        }
        true
    }

    /// Edits for the secrets, device paths, coordinates and addresses in
    /// free text.
    pub(super) fn blank_text(&mut self, s: &str, edits: &mut Vec<Edit>) -> Result<(), Fail> {
        let lower = s.to_ascii_lowercase();
        for &(word, redact) in TEXT_KEYS {
            for (at, _) in lower.match_indices(word) {
                let rest = s.get(at + word.len()..).unwrap_or("");
                let sep = rest.len() - rest.trim_start_matches([' ', ':', '=', '"', '\'']).len();
                if !rest.get(..sep).is_some_and(|p| p.contains([':', '='])) {
                    continue;
                }
                let a = at + word.len() + sep;
                let value = s.get(a..).unwrap_or("");
                let b = a + value.find([' ', '"', '\'', ',']).unwrap_or(value.len());
                let fill = if redact {
                    "REDACTED".to_owned()
                } else {
                    "0".repeat(b - a)
                };
                edits.push((a, b, fill));
            }
        }
        for (at, _) in s.match_indices(BY_ID) {
            let a = at + BY_ID.len();
            let rest = s.get(a..).unwrap_or("");
            let b = a + rest.find([' ', '"', '\'', ',', ')']).unwrap_or(rest.len());
            edits.push((a, b, "usb-REDACTED".to_owned()));
        }
        if let Some(from) = POSITION_WORDS.iter().filter_map(|w| lower.find(w)).min() {
            // `43.123456`, and APRS's `4903.50N`: the digits on both sides of
            // a decimal point.
            let ws = words(s);
            for (&(int_at, int), &(frac_at, frac)) in ws.iter().zip(ws.iter().skip(1)) {
                let int_end = int_at + int.len();
                if int_at > from
                    && s.get(int_end..frac_at) == Some(".")
                    && int.bytes().all(|c| c.is_ascii_digit())
                {
                    let digits = frac.bytes().take_while(u8::is_ascii_digit).count();
                    edits.push((int_at, int_end, "0".repeat(int.len())));
                    edits.push((frac_at, frac_at + digits, "0".repeat(digits)));
                }
            }
        }
        self.addresses(s, edits).map_err(Fail::Scrub)
    }

    fn ip(&mut self, ip: IpAddr) -> Result<IpAddr, ScrubError> {
        if kept(ip) {
            return Ok(ip);
        }
        if let Some(m) = self.ips.get(&ip) {
            return Ok(*m);
        }
        let n = u8::try_from(10 + self.ips.len())
            .ok()
            .filter(|n| *n <= 250)
            .ok_or(ScrubError::AddressesExhausted)?;
        let m = match ip {
            IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::new(192, 0, 2, n)),
            IpAddr::V6(_) => IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, n.into())),
        };
        self.ips.insert(ip, m);
        Ok(m)
    }

    /// IP and MAC addresses ([`find_addresses`]). Ours are mapped to
    /// documentation addresses in order of appearance.
    fn addresses(&mut self, s: &str, edits: &mut Vec<Edit>) -> Result<(), ScrubError> {
        for (a, b, found) in find_addresses(s) {
            match found {
                Found::Ip(ip) => {
                    let m = self.ip(ip)?;
                    if m != ip {
                        edits.push((a, b, m.to_string()));
                    }
                }
                Found::Mac => edits.push((a, b, MAC.to_owned())),
            }
        }
        Ok(())
    }
}

/// Whether the scrub leaves an address as it is: loopback, unspecified, or
/// the RFC 5737 / RFC 3849 documentation ranges it maps addresses to.
fn kept(ip: IpAddr) -> bool {
    let doc = match ip {
        IpAddr::V4(a) => a.octets()[..3] == [192, 0, 2],
        IpAddr::V6(a) => a.segments()[..2] == [0x2001, 0xdb8],
    };
    doc || ip.is_loopback() || ip.is_unspecified()
}

enum Found {
    Ip(IpAddr),
    Mac,
}

/// The IP and MAC addresses in `s` as byte ranges, a port left out: runs
/// of hex digits, dots and colons. A run that isn't an address is tried
/// again after each colon, for an address glued to a word (`Feed:10.1.2.3`).
fn find_addresses(s: &str) -> Vec<(usize, usize, Found)> {
    let is_addr = |c: char| c.is_ascii_hexdigit() || c == '.' || c == ':';
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in s.char_indices().chain(std::iter::once((s.len(), ' '))) {
        match (is_addr(c), start) {
            (true, None) => start = Some(i),
            (false, Some(mut a)) => {
                start = None;
                loop {
                    let run = s.get(a..i).unwrap_or("");
                    a += run.len() - run.trim_start_matches(['.', ':']).len();
                    let tok = run.trim_matches(['.', ':']);
                    if let Some((len, found)) = address(tok) {
                        out.push((a, a + len, found));
                        break;
                    }
                    let Some(colon) = tok.find(':') else { break };
                    a += colon + 1;
                }
            }
            _ => {}
        }
    }
    out
}

/// `tok` as an address: its length without a port, and what it is.
fn address(tok: &str) -> Option<(usize, Found)> {
    if let Ok(ip) = tok.parse::<IpAddr>() {
        return Some((tok.len(), Found::Ip(ip)));
    }
    if let Some((h, _port)) = tok.rsplit_once(':')
        && let Ok(ip) = h.parse::<Ipv4Addr>()
    {
        return Some((h.len(), Found::Ip(IpAddr::V4(ip))));
    }
    let mac = tok.split(':').count() == 6
        && tok
            .split(':')
            .all(|p| p.len() == 2 && p.bytes().all(|c| c.is_ascii_hexdigit()));
    mac.then_some((tok.len(), Found::Mac))
}

/// The addresses in `text` that a committed capture may not hold: an IP
/// address the scrub would have mapped, or a MAC address other than its
/// placeholder. The guard test uses this, so the scrub and the guard can't
/// find addresses differently.
#[must_use]
pub fn offending_addresses(text: &str) -> Vec<String> {
    find_addresses(text)
        .into_iter()
        .filter_map(|(a, b, found)| {
            let tok = text.get(a..b).unwrap_or("");
            let bad = match found {
                Found::Ip(ip) => !kept(ip),
                Found::Mac => tok != MAC,
            };
            bad.then(|| tok.to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::tests::one;
    use super::*;

    #[test]
    fn json_fields_by_key() {
        let out = one(
            r#"{"GPS":{"latitude":43.1,"lon":-89,"alt":"3"},"Modem":{"udid":"ab12","host":"pi"}}"#,
        );
        assert_eq!(
            out.unwrap(),
            r#"{"GPS":{"alt":"0","latitude":0.0,"lon":0},"Modem":{"host":"REDACTED","udid":"0000"}}"#
        );
    }

    #[test]
    fn overlapping_edits_and_words_that_only_look_like_keys() {
        let out = one(r#""no password here, hostname=10.1.2.3 at 192.0.2.5 and 127.0.0.1""#);
        assert_eq!(
            out.unwrap(),
            r#""no password here, hostname=REDACTED at 192.0.2.5 and 127.0.0.1""#
        );
    }

    #[test]
    fn m17_gnss_is_zeroed() {
        let out = one(
            r#"{"M17GNSS":{"timestamp":"t4","source":"rf","src_callsign":"XX0ABC",
                "data_source":1,"station_type":2,"latitude":39.5,"longitude":-98.35,
                "altitude":39,"speed":62,"bearing":35}}"#,
        );
        assert_eq!(
            out.unwrap(),
            r#"{"M17GNSS":{"altitude":0,"bearing":35,"data_source":1,"latitude":0.0,"longitude":0.0,"source":"rf","speed":62,"src_callsign":"X1AAAB","station_type":2,"timestamp":"t4"}}"#
        );
    }

    #[test]
    fn addresses_with_ports_or_glued_to_a_word() {
        let out = one(r#""Feed:10.1.2.3 to 172.16.5.4:62031 [fd12::7]:62030 at 192.0.2.99:62031""#);
        assert_eq!(
            out.unwrap(),
            r#""Feed:192.0.2.10 to 192.0.2.11:62031 [2001:db8::c]:62030 at 192.0.2.99:62031""#
        );
        assert_eq!(
            offending_addresses("15:29:29.290 Feed:10.1.2.3 aa:bb:cc:dd:ee:ff 02:00:00:00:00:00"),
            ["10.1.2.3", "aa:bb:cc:dd:ee:ff"]
        );
    }

    #[test]
    fn addresses_run_out() {
        let ips: Vec<_> = (0..242)
            .map(|i| format!("10.0.{}.{}", i / 200, i % 200))
            .collect();
        assert_eq!(
            one(&format!("{:?}", ips.join(" "))),
            Err(ScrubError::AddressesExhausted)
        );
        assert_eq!(
            one(r#""fd00::1 fd00::1""#).unwrap(),
            r#""2001:db8::a 2001:db8::a""#
        );
    }
}
