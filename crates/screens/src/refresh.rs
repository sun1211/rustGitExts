//! The toolbar's Refresh as the original does it (`refreshAndFocusHead` in `browse-window.tsx`): fetch every remote (a failure is
//! not shown: offline, Refresh still refreshes what is local), then reload the history, the refs and the status, then go back to
//! HEAD's row when the person did not pick another meanwhile. `git fetch --all` only updates remote-tracking refs: it never merges
//! or moves the current branch or the working tree.
//!
//! This module is the waiting rule: the fetch is an operation that runs on a job, so the window follows it the way the process sheet
//! follows its operation (`OperationsState` ids), and reloads when it ended, however it ended; a fetch that failed is told in a notice.

use std::collections::BTreeSet;

/// How long a Refresh waits for its fetch to show up as an operation before it stops waiting (the kernel may have refused it, for
/// instance while another operation of the repository runs); then it reloads what is local, as for a failed fetch.
pub const START_GRACE_SECONDS: f64 = 5.0;

/// A Refresh whose fetch has not ended yet.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingRefresh {
    /// The ids of the operations that existed when Refresh was pressed (none of them is its fetch).
    known: BTreeSet<String>,
    /// When it was pressed, in seconds.
    started: f64,
}

/// What a pending Refresh does now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The fetch is still running (or has not started yet): keep waiting.
    Wait,
    /// The fetch ended, or never started: reload.
    Reload,
}

/// What the notice after a failed fetch says.
pub const FETCH_FAILED: &str = "Couldn't fetch from the remotes; showing the local state.";

impl PendingRefresh {
    /// A Refresh pressed at `now` while operations `known` exist.
    pub fn begin(known: BTreeSet<String>, now: f64) -> Self {
        Self { known, started: now }
    }

    /// Whether the operation `id` began after the press.
    pub fn is_new(&self, id: &str) -> bool {
        !self.known.contains(id)
    }

    /// Decides from the operations there are now (`running` ids, `finished` ids) at `now`.
    pub fn step(&self, running: &[String], finished: &[String], now: f64) -> Step {
        let is_new = |id: &String| self.is_new(id);
        // 1. An operation that began after the press and has ended is the fetch (any outcome): reload.
        if finished.iter().any(is_new) {
            return Step::Reload;
        }
        // 2. One that is running now is the fetch: wait for it.
        if running.iter().any(is_new) {
            return Step::Wait;
        }
        // 3. None showed up: the fetch was refused or has not begun; give it a moment, then show what is local.
        if now - self.started > START_GRACE_SECONDS {
            Step::Reload
        } else {
            Step::Wait
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    fn pending() -> PendingRefresh {
        PendingRefresh::begin(ids(&["op-1"]).into_iter().collect(), 100.0)
    }

    /// Spec: Refresh reloads after the fetch ended, whatever the outcome; the operation that existed before the press is not its fetch.
    #[test]
    fn waits_for_its_own_fetch_and_reloads_when_it_ended() {
        let p = pending();
        assert_eq!(
            p.step(&[], &ids(&["op-1"]), 100.5),
            Step::Wait,
            "an old finished operation is not the fetch"
        );
        assert_eq!(
            p.step(&ids(&["op-2"]), &ids(&["op-1"]), 101.0),
            Step::Wait,
            "the fetch is running"
        );
        assert_eq!(
            p.step(&[], &ids(&["op-1", "op-2"]), 102.0),
            Step::Reload,
            "the fetch ended"
        );
    }

    /// A fetch that never shows up (refused) must not keep Refresh waiting forever: after the grace the local state is reloaded.
    #[test]
    fn stops_waiting_for_a_fetch_that_never_started() {
        let p = pending();
        assert_eq!(
            p.step(&[], &ids(&["op-1"]), 100.0 + START_GRACE_SECONDS - 0.1),
            Step::Wait
        );
        assert_eq!(
            p.step(&[], &ids(&["op-1"]), 100.0 + START_GRACE_SECONDS + 0.1),
            Step::Reload
        );
    }

    /// A fetch that is running longer than the grace is still waited for (a slow remote).
    #[test]
    fn a_slow_fetch_is_waited_for() {
        let p = pending();
        assert_eq!(p.step(&ids(&["op-2"]), &ids(&["op-1"]), 100.0 + 60.0), Step::Wait);
    }
}
