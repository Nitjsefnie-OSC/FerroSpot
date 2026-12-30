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
        let doc = match ip {
            IpAddr::V4(a) => a.octets()[..3] == [192, 0, 2],
            IpAddr::V6(a) => a.segments()[..2] == [0x2001, 0xdb8],
        };
        if doc || ip.is_loopback() || ip.is_unspecified() {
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

    /// IP and MAC addresses: runs of hex digits, dots and colons. Ours are
    /// mapped to documentation addresses in order of appearance.
    fn addresses(&mut self, s: &str, edits: &mut Vec<Edit>) -> Result<(), ScrubError> {
        let is_addr = |c: char| c.is_ascii_hexdigit() || c == '.' || c == ':';
        let mut start = None;
        for (i, c) in s.char_indices().chain(std::iter::once((s.len(), ' '))) {
            match (is_addr(c), start) {
                (true, None) => start = Some(i),
                (false, Some(st)) => {
                    start = None;
                    let run = s.get(st..i).unwrap_or("");
                    let a = st + (run.len() - run.trim_start_matches(['.', ':']).len());
                    let tok = run.trim_matches(['.', ':']);
                    let host = tok
                        .parse::<IpAddr>()
                        .ok()
                        .map(|ip| (ip, tok.len()))
                        .or_else(|| {
                            let (h, _port) = tok.rsplit_once(':')?;
                            h.parse::<Ipv4Addr>()
                                .ok()
                                .map(|ip| (IpAddr::V4(ip), h.len()))
                        });
                    let mac = tok.split(':').count() == 6
                        && tok
                            .split(':')
                            .all(|p| p.len() == 2 && p.bytes().all(|c| c.is_ascii_hexdigit()));
                    if let Some((ip, len)) = host {
                        let m = self.ip(ip)?;
                        if m != ip {
                            edits.push((a, a + len, m.to_string()));
                        }
                    } else if mac {
                        edits.push((a, a + tok.len(), MAC.to_owned()));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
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
