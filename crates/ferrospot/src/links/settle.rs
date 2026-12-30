//! When an M17 link change becomes the startup link (#930, decision 144):
//! only once m17-gateway's feed (#275) reports the outcome asked for.
//!
//! - A **link** is saved once m17-gateway reports it `linking` with reason
//!   `established` (the reflector accepted it). A `failed` for it (a NACK, a
//!   link timer), another link established instead, a newer M17 request, or
//!   no answer within [`Saves::wait`] saves nothing: the startup link stays
//!   what it was, so a restart goes back to a link a reflector accepted.
//! - An **unlink** is saved once m17-gateway reports no link (`unlinked` or
//!   `failed`, or already none), and still so [`Saves::settle`] later with
//!   no newer request: *Try again* (#819) unlinks and links again at once,
//!   and that unlink must not make "no link" the startup link.
//!
//! Each time the feed changes, the wait reads m17-gateway's latest link
//! report, so of two reports closer together than the wait wakes (a few
//! milliseconds; a reflector answers in seconds) the later one counts.
//!
//! The live path saves only then; the restart path saves first (that is how
//! m17-gateway gets the link) and puts the earlier startup link back when it
//! isn't established.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::app::State;
use crate::feed::M17GatewayLink;

/// How long a link change may take to be established: m17-gateway holds it
/// until no call is on air (as long as an apply waits for idle, 10 min), and
/// the reflector then has its link timer to answer.
pub const WAIT: Duration = Duration::from_mins(15);

/// How long an unlink must stand before it is saved.
pub const SETTLE: Duration = Duration::from_secs(2);

/// The M17 link changes waiting to be saved, in the app state.
#[derive(Debug)]
pub struct Saves {
    /// The latest M17 request's number: an older one waiting gives up.
    seq: AtomicU64,
    /// [`WAIT`]; shorter in tests.
    pub wait: Duration,
    /// [`SETTLE`]; shorter in tests.
    pub settle: Duration,
}

impl Default for Saves {
    fn default() -> Self {
        Self {
            seq: AtomicU64::new(0),
            wait: WAIT,
            settle: SETTLE,
        }
    }
}

impl Saves {
    /// A new M17 request: any older one still waiting gives up.
    pub(super) fn next(&self) -> u64 {
        self.seq.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn latest(&self, seq: u64) -> bool {
        self.seq.load(Ordering::SeqCst) == seq
    }
}

/// What a request asked m17-gateway for: a reflector and module, or no link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted(pub Option<(String, String)>);

/// How a wait ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// m17-gateway reports what was asked for: save it.
    Done,
    /// A NACK or link timer for this link (`failed`).
    Refused,
    /// A newer M17 request came.
    Replaced,
    TimedOut,
    ShuttingDown,
}

impl Wanted {
    /// What `link` says about this request; `None` while it says nothing
    /// yet.
    fn verdict(&self, link: Option<&M17GatewayLink>) -> Option<Ended> {
        let Some(link) = link else {
            // No link message yet: nothing is linked.
            return self.0.is_none().then_some(Ended::Done);
        };
        let Some((reflector, module)) = &self.0 else {
            return matches!(link.action.as_str(), "unlinked" | "failed").then_some(Ended::Done);
        };
        // Another link established on the way (an earlier request carried
        // out first) doesn't end the wait.
        let this = link.reflector.as_ref() == Some(reflector);
        match (link.action.as_str(), link.reason.as_deref()) {
            ("linking", Some("established")) if this && link.module.as_ref() == Some(module) => {
                Some(Ended::Done)
            }
            ("failed", _) if this && link.module.as_ref().is_none_or(|m| m == module) => {
                Some(Ended::Refused)
            }
            _ => None,
        }
    }
}

/// Wait for m17-gateway to report how request `seq` for `wanted` ended.
/// `before` is its link message from before the request: a link is decided
/// only by a message after it, while an unlink also counts a link that was
/// already down.
pub(super) async fn wait(
    state: &State,
    wanted: &Wanted,
    before: Option<&M17GatewayLink>,
    seq: u64,
) -> Ended {
    let saves = &state.m17_saves;
    let mut changes = state.feed.subscribe();
    let mut shutdown = state.shutdown.clone();
    let mut signals = true;
    let deadline = tokio::time::sleep(saves.wait);
    tokio::pin!(deadline);
    loop {
        if !saves.latest(seq) {
            return Ended::Replaced;
        }
        let now = state.feed.m17_link();
        let fresh = wanted.0.is_none() || now.as_ref() != before;
        match fresh.then(|| wanted.verdict(now.as_ref())).flatten() {
            Some(Ended::Done) if wanted.0.is_none() => {
                // Still unlinked a moment later, with no newer request.
                tokio::time::sleep(saves.settle).await;
                let still = wanted.verdict(state.feed.m17_link().as_ref());
                if !saves.latest(seq) {
                    return Ended::Replaced;
                }
                if still == Some(Ended::Done) {
                    return Ended::Done;
                }
            }
            Some(ended) => return ended,
            None => {}
        }
        tokio::select! {
            r = changes.recv() => {
                if matches!(r, Err(tokio::sync::broadcast::error::RecvError::Closed)) {
                    return Ended::ShuttingDown; // coverage: ignore the feed lives as long as the app state
                }
            }
            () = &mut deadline => return Ended::TimedOut,
            r = shutdown.changed(), if signals => {
                // Without a sender there is nothing more to hear.
                signals = r.is_ok();
                if *shutdown.borrow() {
                    return Ended::ShuttingDown;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(action: &str, reason: &str, reflector: &str, module: Option<&str>) -> M17GatewayLink {
        M17GatewayLink {
            action: action.into(),
            reason: Some(reason.into()),
            reflector: Some(reflector.into()),
            module: module.map(Into::into),
            since: "t".into(),
            previous: None,
        }
    }

    #[test]
    fn a_change_is_decided_by_its_own_reports() {
        let xor_a = Wanted(Some(("M17-XOR".into(), "A".into())));
        let none = Wanted(None);
        let (done, refused) = (Some(Ended::Done), Some(Ended::Refused));
        for (wanted, action, reason, reflector, module, verdict) in [
            (&xor_a, "linking", "established", "M17-XOR", Some("A"), done),
            // Another link on the way (an earlier request): keep waiting.
            (&xor_a, "linking", "established", "M17-XOR", Some("B"), None),
            (&xor_a, "linking", "established", "M17-XOR", None, None),
            (&xor_a, "linking", "established", "M17-M17", Some("A"), None),
            (&xor_a, "failed", "rejected", "M17-XOR", Some("A"), refused),
            (&xor_a, "failed", "timer", "M17-XOR", None, refused),
            (&xor_a, "failed", "rejected", "M17-XOR", Some("B"), None),
            (&xor_a, "failed", "rejected", "M17-M17", Some("C"), None),
            (&xor_a, "linking", "remote", "M17-XOR", Some("A"), None),
            (&xor_a, "unlinked", "remote", "M17-M17", Some("C"), None),
            (&none, "unlinked", "remote", "M17-M17", Some("C"), done),
            (&none, "failed", "rejected", "M17-M17", Some("C"), done),
            (&none, "linking", "established", "M17-M17", Some("C"), None),
            (&none, "linking", "remote", "M17-M17", Some("C"), None),
        ] {
            let l = link(action, reason, reflector, module);
            assert_eq!(wanted.verdict(Some(&l)), verdict, "{wanted:?} {l:?}");
        }
        // No link message yet: nothing linked.
        assert_eq!(xor_a.verdict(None), None);
        assert_eq!(none.verdict(None), done);
    }
}
