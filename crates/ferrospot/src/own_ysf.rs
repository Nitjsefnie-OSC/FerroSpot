//! The YSF list with your own reflectors (#740 part D1,
//! `ferrospot_config::own_hosts::ysf`): built in the rendered directory
//! when the config is applied, and again every [`REFRESH`] so a newer
//! downloaded `YSFHosts.json` or a hostname's new address reaches it.
//!
//! YSFGateway reads the file again within the hour (`ReloadTime`), so a
//! rebuild never restarts it; a change to your entries does, through
//! `YSFHosts-own.txt` beside `YSFGateway.ini`. FerroSpot's own readers (YSF
//! link control, the startup reflector check, the YSF picker) read the
//! merged file while it exists, so they see what YSFGateway sees.

use std::collections::BTreeMap;
use std::net::{IpAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

use ferrospot_config::hosts::{StartupCheck, YSF_HOSTS_FILE, YsfHosts, check_ysf_startup};
use ferrospot_config::model::Config;
use ferrospot_config::own_hosts::ysf::{
    LeftOut, Why, YSF_MERGED_HOSTS_FILE, merged_hosts, parse_ysf, ysf_own_hosts_file,
};

use crate::apply::Paths;

/// How often the merged list is built again.
pub const REFRESH: Duration = Duration::from_secs(600);

/// Most hostnames looked up at once.
const LOOKUPS_AT_ONCE: usize = 8;

/// The YSF host file YSFGateway reads now: the merged list while it
/// exists, else the downloaded one.
#[must_use]
pub fn hosts_file(paths: &Paths) -> PathBuf {
    let merged = paths.rendered_dir.join(YSF_MERGED_HOSTS_FILE);
    if merged.is_file() {
        merged
    } else {
        paths.hostfiles_dir.join(YSF_HOSTS_FILE)
    }
}

/// `ysf.default_link` checked against the reflectors YSFGateway will know for
/// `config` when it has YSF reflectors of its own: the downloaded list at
/// `downloaded` with yours merged in, by name, none of them looked up.
/// Without a downloaded list a startup that isn't one of yours stays
/// unchecked, as without any. `None` without any of your own.
#[must_use]
pub fn check_startup(config: &Config, downloaded: &Path) -> Option<StartupCheck> {
    ysf_own_hosts_file(config)?;
    let own = parse_ysf(&config.hostfiles.own.ysf).unwrap_or_default();
    let text = std::fs::read_to_string(downloaded)
        .ok()
        .filter(|text| YsfHosts::parse(text).is_ok());
    // An address stands in for each name: only the names are compared.
    let stand_in = IpAddr::from([192, 0, 2, 1]);
    let merged = merged_hosts(text.as_deref(), &own, &mut |_| vec![stand_in]);
    let hosts = YsfHosts::parse(&merged.json).unwrap_or_default();
    let startup = config.ysf.default_link.as_deref().unwrap_or_default();
    let known = text.is_some() || hosts.find(startup).is_some();
    Some(check_ysf_startup(config, known.then_some(&hosts)))
}

/// The addresses of `host` (port 0: only the name is looked up).
fn lookup(host: &str) -> Vec<IpAddr> {
    (host, 0)
        .to_socket_addrs()
        .map_or_else(|_| Vec::new(), |found| found.map(|a| a.ip()).collect())
}

/// Build the merged list for `config` and write it when it changed; remove
/// it when the config has no YSF reflectors of its own. `look` finds a
/// hostname's addresses (each name once, [`LOOKUPS_AT_ONCE`] at a time).
/// Returns your entries that were left out; each is logged when the file
/// changes.
pub fn refresh_with(
    config: &Config,
    paths: &Paths,
    look: &(dyn Fn(&str) -> Vec<IpAddr> + Sync),
) -> std::io::Result<Vec<LeftOut>> {
    let path = paths.rendered_dir.join(YSF_MERGED_HOSTS_FILE);
    if ysf_own_hosts_file(config).is_none() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(Vec::new()),
        };
    }
    let own = parse_ysf(&config.hostfiles.own.ysf).unwrap_or_default();
    let mut hosts: Vec<&str> = (own.iter())
        .map(|o| o.address.as_str())
        .filter(|a| a.parse::<IpAddr>().is_err())
        .collect();
    hosts.sort_unstable();
    hosts.dedup();
    let mut found = BTreeMap::new();
    for batch in hosts.chunks(LOOKUPS_AT_ONCE) {
        std::thread::scope(|s| {
            let asked: Vec<_> = (batch.iter()).map(|h| (*h, s.spawn(|| look(h)))).collect();
            for (host, job) in asked {
                found.insert(host.to_owned(), job.join().unwrap_or_default());
            }
        });
    }
    let downloaded = std::fs::read_to_string(paths.hostfiles_dir.join(YSF_HOSTS_FILE)).ok();
    let merged = merged_hosts(downloaded.as_deref(), &own, &mut |host| {
        found.get(host).cloned().unwrap_or_default()
    });
    if std::fs::read_to_string(&path).ok().as_deref() != Some(merged.json.as_str()) {
        crate::apply::write_private(&path, merged.json.as_bytes())
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        for left in &merged.left_out {
            let msg = left_out_note(left);
            tracing::warn!("{msg}");
        }
    }
    Ok(merged.left_out)
}

/// [`refresh_with`] with the system's resolver.
pub fn refresh(config: &Config, paths: &Paths) -> std::io::Result<Vec<LeftOut>> {
    refresh_with(config, paths, &lookup)
}

/// The log line for an entry that was left out.
fn left_out_note(left: &LeftOut) -> String {
    let LeftOut { line, entry, why } = left;
    match why {
        Why::NoAddress(host) => format!(
            "[hostfiles.own] ysf line {line}: {entry} is left out of the YSF list: {host} has no address right now"
        ),
        Why::NotListed => format!(
            "[hostfiles.own] ysf line {line}: {entry} is left out of the YSF list: no listed reflector has that ID"
        ),
    }
}

/// Build the list again every `every`, from the config on disk, while the
/// process runs.
pub async fn run(paths: Paths, every: Duration) {
    let mut tick = tokio::time::interval(every);
    tick.tick().await; // The apply at start built it.
    loop {
        tick.tick().await;
        let paths = paths.clone();
        let done = tokio::task::spawn_blocking(move || once(&paths)).await;
        if let Ok(Err(e)) = done {
            let msg = format!("the YSF list with your own reflectors wasn't written: {e}");
            tracing::error!("{msg}");
        }
    }
}

/// One rebuild from the config on disk; nothing without a valid one.
fn once(paths: &Paths) -> std::io::Result<()> {
    let config = std::fs::read_to_string(&paths.config)
        .ok()
        .and_then(|text| ferrospot_config::load_toml(&text).ok());
    match config {
        Some(config) => refresh(&config, paths).map(drop),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests;
