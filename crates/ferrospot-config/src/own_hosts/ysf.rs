//! Your own YSF reflectors (`[hostfiles.own] ysf`, #740 part D1): one
//! `NAME ADDRESS PORT` line each.
//!
//! YSFGateway reads one host file, `[YSF Network] Hosts`, and has no second
//! one to look in first, so the hotspot builds the merged list itself
//! ([`merged_hosts`]): the downloaded `YSFHosts.json` with your entries
//! replacing the one of the same name or ID, or added. A hostname is looked
//! up when the list is built, because the file takes an address; one with
//! no address is left out ([`LeftOut`]) until it has one.
//!
//! The entries are also rendered as [`YSF_OWN_HOSTS_FILE`] next to
//! `YSFGateway.ini`, so a change to them restarts YSFGateway like any other
//! change to its files, and only then is `Hosts` pointed at the merged list
//! ([`YSF_MERGED_HOSTS_FILE`]) in the rendered directory.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::net::IpAddr;

use serde_json::{Value, json};

use super::{Fault, LineError, LineKind, check_address, check_port, fault, fields, parse_list};
use crate::hosts::YsfHosts;
use crate::model::Config;

/// Your own YSF reflectors as YSFGateway was given them, in the rendered
/// directory: a change to it restarts YSFGateway.
pub const YSF_OWN_HOSTS_FILE: &str = "YSFHosts-own.txt";

/// The downloaded list with your entries, in the rendered directory, which
/// `YSFGateway.ini` names as `Hosts` while you have entries.
pub const YSF_MERGED_HOSTS_FILE: &str = "YSFHosts-merged.json";

/// The longest name YSFGateway compares (it pads or cuts to 16).
const MAX_NAME: usize = 16;

/// The ID a reflector only you have gets: the first free one counting down
/// from here.
const FIRST_OWN_ID: u32 = 99_999;

/// Which reflector a line is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A listed reflector's 5-digit ID (`designator`): only replaces it.
    Id(String),
    /// The name YSFGateway shows, `<country>-<name>` or `XX-<name>`: replaces
    /// the listed reflector of that name, or adds one.
    Name { country: String, name: String },
}

/// One of your own YSF reflectors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YsfOwn {
    /// The line in `[hostfiles.own] ysf`, from 1.
    pub line: usize,
    pub target: Target,
    /// An IPv4 or IPv6 address, or a hostname.
    pub address: String,
    pub port: u16,
}

impl YsfOwn {
    /// The name or ID as the line gives it.
    #[must_use]
    pub fn label(&self) -> String {
        match &self.target {
            Target::Id(id) => id.clone(),
            Target::Name { country, name } => format!("{country}-{name}"),
        }
    }
}

/// One of your entries that isn't in the merged list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    pub line: usize,
    /// [`YsfOwn::label`].
    pub entry: String,
    pub why: Why,
}

/// Why an entry is left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// The hostname has no address right now.
    NoAddress(String),
    /// No listed reflector has that ID, and an ID alone names nothing new.
    NotListed,
}

/// The merged list YSFGateway reads, and your entries it leaves out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merged {
    pub json: String,
    pub left_out: Vec<LeftOut>,
}

/// A name YSFGateway can show: two letters (a country, or `XX`), `-`, then
/// letters, digits, `-` or `_`, 16 characters at most.
fn name(text: &str) -> Option<Target> {
    let (country, rest) = text.split_once('-')?;
    let ok = country.len() == 2
        && country.bytes().all(|b| b.is_ascii_alphabetic())
        && !rest.is_empty()
        && text.len() <= MAX_NAME
        && (rest.bytes()).all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    ok.then(|| Target::Name {
        country: country.to_ascii_uppercase(),
        name: rest.to_owned(),
    })
}

fn ysf_line(line: usize, text: &str) -> Result<Option<YsfOwn>, Fault> {
    let Some((target, address, port)) = fields(text, "US-MyRoom 192.0.2.10 42000")? else {
        return Ok(None);
    };
    let id = target.len() == 5 && target.bytes().all(|b| b.is_ascii_digit());
    let target = if id {
        Target::Id(target.to_owned())
    } else {
        name(target).ok_or_else(|| {
            fault(
                LineKind::Name,
                format!(
                    "the name {target} must be a listed reflector's 5-digit ID, or two letters, \
                     - and letters, digits, - or _, 16 characters at most, like US-MyRoom"
                ),
                Some(target),
            )
        })?
    };
    check_address(address).map_err(|why| fault(LineKind::Address, why, Some(address)))?;
    Ok(Some(YsfOwn {
        line,
        target,
        address: address.to_owned(),
        port: check_port(port)?,
    }))
}

/// Your own YSF reflectors, from the lines of `[hostfiles.own] ysf`, or what
/// is wrong with each bad line. A name or ID may be listed once.
pub fn parse_ysf(lines: &[String]) -> Result<Vec<YsfOwn>, Vec<LineError>> {
    parse_list(lines, ysf_line, YsfOwn::label)
}

/// [`YSF_OWN_HOSTS_FILE`]'s contents, or `None` when the config doesn't run
/// YSF or lists no reflector of its own. The config must already be
/// validated.
#[must_use]
pub fn ysf_own_hosts_file(config: &Config) -> Option<String> {
    if !config.ysf.enabled {
        return None;
    }
    let own = parse_ysf(&config.hostfiles.own.ysf).unwrap_or_default();
    if own.is_empty() {
        return None;
    }
    let mut out = String::from(
        "# Your own YSF reflectors, from [hostfiles.own] ysf in the config.\n\
         # The hotspot merges them into YSFHosts-merged.json, which YSFGateway reads.\n",
    );
    for r in &own {
        let _ = writeln!(out, "{} {} {}", r.label(), r.address, r.port);
    }
    Some(out)
}

/// The downloaded `YSFHosts.json` (`downloaded`; none, or one that can't be
/// read, counts as an empty list) with `own` merged in, in line order:
///
/// - the address of each entry is `resolve`d unless it is an IP address,
///   and the first IPv4 and the first IPv6 address are kept; an entry with
///   neither is left out, and a listed reflector it would replace stays as
///   downloaded;
/// - an entry that names a listed reflector (by ID, or by name as
///   YSFGateway compares it) replaces its addresses and port and keeps the
///   rest;
/// - a new name is added with the first free ID counting down from 99999,
///   no description and no users; a new ID is left out.
///
/// Everything else in the downloaded file, its credit included, is kept.
pub fn merged_hosts(
    downloaded: Option<&str>,
    own: &[YsfOwn],
    resolve: &mut dyn FnMut(&str) -> Vec<IpAddr>,
) -> Merged {
    let parsed = downloaded.and_then(|text| {
        // A file YsfHosts reads has `reflectors` as an array.
        let hosts = YsfHosts::parse(text).ok()?;
        let mut doc: Value = serde_json::from_str(text).ok()?;
        let list = std::mem::take(doc.get_mut("reflectors")?.as_array_mut()?);
        Some((doc, list, hosts))
    });
    let (mut doc, mut list, hosts) =
        parsed.unwrap_or_else(|| (json!({}), Vec::new(), YsfHosts::default()));
    let mut used: BTreeSet<String> = (hosts.reflectors().iter()).map(|r| r.id.clone()).collect();
    let mut left_out = Vec::new();
    let mut next_id = FIRST_OWN_ID;
    for entry in own {
        let leave = |why| LeftOut {
            line: entry.line,
            entry: entry.label(),
            why,
        };
        let found: Vec<IpAddr> = match entry.address.parse::<IpAddr>() {
            Ok(ip) => vec![ip],
            Err(_) => resolve(&entry.address),
        };
        let v4 = found
            .iter()
            .find(|ip| ip.is_ipv4())
            .map(ToString::to_string);
        let v6 = found
            .iter()
            .find(|ip| ip.is_ipv6())
            .map(ToString::to_string);
        if v4.is_none() && v6.is_none() {
            left_out.push(leave(Why::NoAddress(entry.address.clone())));
            continue;
        }
        let id = match &entry.target {
            Target::Id(id) => hosts
                .reflectors()
                .iter()
                .any(|r| r.id == *id)
                .then(|| id.clone()),
            Target::Name { .. } => hosts.find(&entry.label()).map(|r| r.id.clone()),
        };
        let listed = id.and_then(|id| list.iter_mut().find(|r| r["designator"] == id.as_str()));
        if let Some(r) = listed {
            r["ipv4"] = v4.map_or(Value::Null, Value::from);
            r["ipv6"] = v6.map_or(Value::Null, Value::from);
            r["port"] = entry.port.into();
            continue;
        }
        let Target::Name { country, name } = &entry.target else {
            left_out.push(leave(Why::NotListed));
            continue;
        };
        while used.contains(&format!("{next_id:05}")) {
            next_id -= 1;
        }
        let id = format!("{next_id:05}");
        used.insert(id.clone());
        list.push(json!({
            "designator": id,
            "country": country,
            "name": name,
            "use_xx_prefix": country == "XX",
            "description": null,
            "ipv4": v4,
            "ipv6": v6,
            "port": entry.port,
            "user_count": "000",
        }));
    }
    doc["reflectors"] = Value::Array(list);
    Merged {
        json: format!("{doc}\n"),
        left_out,
    }
}

#[cfg(test)]
mod tests;
