//! Parks the repository tabs that are not on screen, and gives back what an idle tab on screen costs.
//! Ported: `$SRC` `apps/desktop/src/main/session-parking.ts` (the class `SessionParking`).
//!
//! A pure state machine: it never sets a timer or touches a watcher itself. Each call gets the time and returns the
//! [`Action`]s the feature must carry out (pause a watcher, release a session's streams, set or cancel a timer). That
//! keeps it testable without a kernel, and the feature turns the actions into events and kernel timers.
//!
//! - **At once** when a tab leaves the screen: its watcher is paused ([`Action::Pause`]).
//! - **After `PARK_RELEASE_MS`** in the background: its `git log` streams and search index are released.
//! - **The Dashboard** (no current repository) parks every tab.
//! - **The tab on screen, once the app is idle**: no request for `IDLE_RELEASE_MS` releases its streams; for
//!   `INDEX_IDLE_FACTOR` times as long its search index too. Its watcher keeps running.

use std::collections::{BTreeSet, HashSet};

use gx_kernel::SessionId;

/// How long a tab stays in the background before its processes and memory are released.
pub const PARK_RELEASE_MS: i64 = 5 * 60_000;
/// How long the app sits with no request before the current tab's `git log` processes are stopped.
pub const IDLE_RELEASE_MS: i64 = 5 * 60_000;
/// The current tab's search index goes after this many times [`IDLE_RELEASE_MS`] without a request.
pub const INDEX_IDLE_FACTOR: i64 = 3;

/// The timers the machine uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TimerKind {
    /// A parked tab's release wait.
    Release(SessionId),
    /// The current tab's idle wait.
    Idle,
}

/// What the feature must do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Stop the tab's watcher from reporting (changes are remembered).
    Pause(SessionId),
    /// Let the tab's watcher report again (one notification if something changed meanwhile).
    Resume(SessionId),
    /// Stop the tab's `git log` processes (they reopen on demand).
    ReleaseStreams(SessionId),
    /// Drop the tab's search index (rebuilt on the next search).
    ReleaseIndex(SessionId),
    /// Run `Parking::on_*_timer` after `after_ms`; replaces a timer of the same kind.
    SetTimer(TimerKind, i64),
    /// Stop the timer.
    CancelTimer(TimerKind),
}

/// What the current tab's idle release has given back so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IdleStage {
    None,
    Streams,
    All,
}

/// The parking state.
#[derive(Debug, Clone)]
pub struct Parking {
    release_ms: i64,
    /// `0` turns the idle release of the current tab off.
    idle_release_ms: i64,
    current: Option<SessionId>,
    /// When the window last sent a request.
    last_activity: i64,
    idle_armed: bool,
    release_timers: HashSet<SessionId>,
    released: BTreeSet<SessionId>,
    idle_stage: IdleStage,
}

impl Parking {
    /// A machine with the given waits (milliseconds).
    pub fn new(release_ms: i64, idle_release_ms: i64) -> Self {
        Self {
            release_ms,
            idle_release_ms,
            current: None,
            last_activity: 0,
            idle_armed: false,
            release_timers: HashSet::new(),
            released: BTreeSet::new(),
            idle_stage: IdleStage::None,
        }
    }

    /// The current tab's idle time (0 turns it off); it counts from the next activity or tab change.
    pub fn set_idle_release(&mut self, ms: i64) {
        self.idle_release_ms = ms;
    }

    /// The tab on screen.
    pub fn current(&self) -> Option<SessionId> {
        self.current
    }

    /// True when the tab's streams (and index) were released while in the background or idle.
    pub fn is_released(&self, id: SessionId) -> bool {
        self.released.contains(&id)
    }

    /// The window sent a request: the current tab is in use.
    pub fn on_activity(&mut self, now: i64) -> Vec<Action> {
        let mut out = Vec::new();
        // 1. Only a time is stored (this runs for every request); the idle timer finds out when it fires.
        self.last_activity = now;
        self.idle_stage = IdleStage::None;
        // 2. In use again: no longer counted as released, and its idle wait starts (unless one is already running).
        if let Some(current) = self.current {
            self.released.remove(&current);
            self.arm_idle(now, &mut out);
        }
        out
    }

    /// The current repository changed (`None`: the Dashboard).
    pub fn on_current_changed(&mut self, next: Option<SessionId>, now: i64) -> Vec<Action> {
        let mut out = Vec::new();
        let previous = self.current;
        self.current = next;
        // 1. The tab that left is parked.
        if let Some(previous) = previous {
            if Some(previous) != next {
                self.park(previous, &mut out);
            }
        }
        // 2. The tab that arrived is woken; arriving is a use of it, so its idle wait starts now.
        if let Some(next) = next {
            if Some(next) != previous {
                self.unpark(next, &mut out);
                self.last_activity = now;
                self.idle_stage = IdleStage::None;
                self.cancel_idle(&mut out);
                self.arm_idle(now, &mut out);
            }
        }
        // 3. The Dashboard: no current tab to watch for idleness (every tab is parked instead).
        if next.is_none() {
            self.cancel_idle(&mut out);
        }
        out
    }

    /// A tab opened behind the current one: it rests from the start, like any tab that is not in front.
    pub fn on_opened_behind(&mut self, id: SessionId) -> Vec<Action> {
        let mut out = Vec::new();
        self.park(id, &mut out);
        out
    }

    /// A tab was closed: nothing left to release.
    pub fn on_session_closed(&mut self, id: SessionId) -> Vec<Action> {
        let mut out = Vec::new();
        self.cancel_release(id, &mut out);
        self.released.remove(&id);
        // The current tab closed: nothing on screen to watch for idleness.
        if self.current == Some(id) {
            self.current = None;
            self.cancel_idle(&mut out);
        }
        out
    }

    /// A parked tab's release wait ended. `exists` is false when the session is gone.
    pub fn on_release_timer(&mut self, id: SessionId, exists: bool) -> Vec<Action> {
        let mut out = Vec::new();
        self.release_timers.remove(&id);
        // 1. Gone, or back on screen just as the timer fired: nothing to release.
        if !exists || self.current == Some(id) {
            return out;
        }
        // 2. The session stays (switching back is instant); only what costs a process or memory goes.
        out.push(Action::ReleaseStreams(id));
        out.push(Action::ReleaseIndex(id));
        self.released.insert(id);
        out
    }

    /// The current tab's idle wait ended. `exists` is false when the current session is gone.
    pub fn on_idle_timer(&mut self, now: i64, exists: bool) -> Vec<Action> {
        let mut out = Vec::new();
        self.idle_armed = false;
        // 1. The Dashboard or a closed tab: nothing to release.
        let Some(current) = self.current else {
            return out;
        };
        if !exists {
            return out;
        }
        let idle_for = now - self.last_activity;
        // 2. Idle long enough for the first stage: the streams go (the watcher keeps running).
        if self.idle_stage == IdleStage::None && idle_for >= self.idle_release_ms {
            out.push(Action::ReleaseStreams(current));
            self.idle_stage = IdleStage::Streams;
            self.released.insert(current);
        }
        // 3. Idle long enough for the second: the search index goes too.
        if self.idle_stage == IdleStage::Streams && idle_for >= self.idle_release_ms * INDEX_IDLE_FACTOR {
            out.push(Action::ReleaseIndex(current));
            self.idle_stage = IdleStage::All;
        }
        // 4. A request came in meanwhile, or the index is still to come: wait for the next deadline.
        self.arm_idle(now, &mut out);
        out
    }

    /// Pauses the tab and starts its release wait.
    fn park(&mut self, id: SessionId, out: &mut Vec<Action>) {
        out.push(Action::Pause(id));
        self.cancel_release(id, out);
        self.release_timers.insert(id);
        out.push(Action::SetTimer(TimerKind::Release(id), self.release_ms));
    }

    /// Cancels the tab's release wait, forgets it was released and lets its watcher report again.
    fn unpark(&mut self, id: SessionId, out: &mut Vec<Action>) {
        self.cancel_release(id, out);
        self.released.remove(&id);
        out.push(Action::Resume(id));
    }

    /// Starts the idle wait for the next stage, unless one is running, the release is off or all is given back.
    fn arm_idle(&mut self, now: i64, out: &mut Vec<Action>) {
        if self.idle_release_ms <= 0 || self.idle_armed || self.idle_stage == IdleStage::All {
            return;
        }
        // The next stage's deadline: the streams first, then the index.
        let delay = if self.idle_stage == IdleStage::None {
            self.idle_release_ms
        } else {
            self.idle_release_ms * INDEX_IDLE_FACTOR
        };
        let wait = (self.last_activity + delay - now).max(0);
        self.idle_armed = true;
        out.push(Action::SetTimer(TimerKind::Idle, wait));
    }

    fn cancel_idle(&mut self, out: &mut Vec<Action>) {
        // Only a running wait has something to stop.
        if self.idle_armed {
            self.idle_armed = false;
            out.push(Action::CancelTimer(TimerKind::Idle));
        }
    }

    fn cancel_release(&mut self, id: SessionId, out: &mut Vec<Action>) {
        if self.release_timers.remove(&id) {
            out.push(Action::CancelTimer(TimerKind::Release(id)));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashMap};

    use super::*;

    /// A fake clock that carries out the actions: timers fire when `advance` passes their time.
    struct Harness {
        parking: Parking,
        now: i64,
        timers: BTreeMap<u64, (i64, TimerKind)>,
        by_kind: HashMap<TimerKind, u64>,
        next: u64,
        /// What happened, per kind of action and session.
        log: Vec<Action>,
    }

    const A: SessionId = SessionId(1);
    const B: SessionId = SessionId(2);
    const C: SessionId = SessionId(3);

    impl Harness {
        fn new(idle_ms: i64) -> Self {
            Self {
                parking: Parking::new(PARK_RELEASE_MS, idle_ms),
                now: 0,
                timers: BTreeMap::new(),
                by_kind: HashMap::new(),
                next: 1,
                log: Vec::new(),
            }
        }
        fn apply(&mut self, actions: Vec<Action>) {
            for action in actions {
                match action {
                    Action::SetTimer(kind, after) => {
                        // Same kind replaces the older timer (what the kernel's keyed timers do).
                        if let Some(old) = self.by_kind.remove(&kind) {
                            self.timers.remove(&old);
                        }
                        let id = self.next;
                        self.next += 1;
                        self.timers.insert(id, (self.now + after, kind));
                        self.by_kind.insert(kind, id);
                    }
                    Action::CancelTimer(kind) => {
                        if let Some(old) = self.by_kind.remove(&kind) {
                            self.timers.remove(&old);
                        }
                    }
                    other => self.log.push(other),
                }
            }
        }
        fn current(&mut self, next: Option<SessionId>) {
            let a = self.parking.on_current_changed(next, self.now);
            self.apply(a);
        }
        fn activity(&mut self) {
            let a = self.parking.on_activity(self.now);
            self.apply(a);
        }
        fn closed(&mut self, id: SessionId) {
            let a = self.parking.on_session_closed(id);
            self.apply(a);
        }
        /// Like the original: timers due at the new time fire, those they set wait for the next advance.
        fn advance(&mut self, ms: i64) {
            self.now += ms;
            let due: Vec<(u64, TimerKind)> = self
                .timers
                .iter()
                .filter(|(_, (at, _))| *at <= self.now)
                .map(|(id, (_, kind))| (*id, *kind))
                .collect();
            for (id, kind) in due {
                // A timer cancelled by an earlier callback of this round does not fire.
                if self.timers.remove(&id).is_none() {
                    continue;
                }
                self.by_kind.remove(&kind);
                let a = match kind {
                    TimerKind::Release(s) => self.parking.on_release_timer(s, true),
                    TimerKind::Idle => self.parking.on_idle_timer(self.now, true),
                };
                self.apply(a);
            }
        }
        fn count(&self, action: Action) -> usize {
            self.log.iter().filter(|a| **a == action).count()
        }
        fn pending(&self) -> usize {
            self.timers.len()
        }
    }

    #[test]
    fn opening_the_first_repository_wakes_it_and_parks_nothing() {
        let mut h = Harness::new(0);
        h.current(Some(A));
        assert_eq!(h.count(Action::Resume(A)), 1);
        assert_eq!(h.count(Action::Pause(A)), 0);
    }

    #[test]
    fn switching_a_to_b_pauses_a_and_resumes_b() {
        let mut h = Harness::new(0);
        h.current(Some(A));
        h.current(Some(B));
        assert_eq!(h.count(Action::Pause(A)), 1);
        assert_eq!(h.count(Action::Resume(B)), 1);
    }

    #[test]
    fn switching_back_to_a_resumes_it() {
        let mut h = Harness::new(0);
        h.current(Some(A));
        h.current(Some(B));
        h.current(Some(A));
        assert_eq!(h.count(Action::Resume(A)), 2);
        assert_eq!(h.count(Action::Pause(B)), 1);
    }

    #[test]
    fn opening_the_same_repository_again_changes_nothing() {
        let mut h = Harness::new(0);
        h.current(Some(A));
        h.current(Some(A));
        assert_eq!(h.count(Action::Resume(A)), 1);
        assert_eq!(h.count(Action::Pause(A)), 0);
    }

    #[test]
    fn a_tab_in_the_background_is_released_after_five_minutes() {
        let mut h = Harness::new(0);
        h.current(Some(A));
        h.current(Some(B));
        h.advance(PARK_RELEASE_MS - 1);
        assert_eq!(h.count(Action::ReleaseStreams(A)), 0);
        h.advance(1);
        assert_eq!(h.count(Action::ReleaseStreams(A)), 1);
        assert_eq!(h.count(Action::ReleaseIndex(A)), 1);
        assert!(h.parking.is_released(A));
        // The tab on screen keeps everything.
        assert_eq!(h.count(Action::ReleaseStreams(B)), 0);
    }

    #[test]
    fn switching_back_before_the_five_minutes_cancels_the_release() {
        let mut h = Harness::new(0);
        h.current(Some(A));
        h.current(Some(B));
        h.advance(PARK_RELEASE_MS - 1000);
        h.current(Some(A));
        h.advance(PARK_RELEASE_MS);
        assert_eq!(h.count(Action::ReleaseStreams(A)), 0);
        assert!(!h.parking.is_released(A));
    }

    #[test]
    fn each_parked_tab_has_its_own_timer_and_coming_back_restarts_the_wait() {
        let mut h = Harness::new(0);
        h.current(Some(A));
        h.current(Some(B));
        h.advance(2 * 60_000);
        h.current(Some(C));
        // A has waited 2 minutes, B none; A releases 3 minutes from now, B 5.
        h.advance(3 * 60_000);
        assert_eq!(h.count(Action::ReleaseStreams(A)), 1);
        assert_eq!(h.count(Action::ReleaseStreams(B)), 0);
        h.advance(2 * 60_000);
        assert_eq!(h.count(Action::ReleaseStreams(B)), 1);
        // Back to A: it is awake again.
        h.current(Some(A));
        assert!(!h.parking.is_released(A));
    }

    #[test]
    fn the_dashboard_parks_every_tab() {
        let mut h = Harness::new(0);
        h.current(Some(A));
        h.current(Some(B));
        h.current(None);
        assert_eq!(h.count(Action::Pause(B)), 1);
        h.advance(PARK_RELEASE_MS);
        assert_eq!(h.count(Action::ReleaseStreams(A)), 1);
        assert_eq!(h.count(Action::ReleaseStreams(B)), 1);
    }

    #[test]
    fn a_closed_tab_has_nothing_left_to_release() {
        let mut h = Harness::new(0);
        h.current(Some(A));
        h.current(Some(B));
        h.closed(A);
        h.advance(PARK_RELEASE_MS * 2);
        assert_eq!(h.count(Action::ReleaseStreams(A)), 0);
        assert_eq!(h.pending(), 0);
    }

    #[test]
    fn closing_the_current_tab_ends_the_current_repository() {
        let mut h = Harness::new(0);
        h.current(Some(A));
        h.closed(A);
        assert_eq!(h.parking.current(), None);
        // Opening another afterwards is a fresh arrival, not a switch from a closed tab.
        h.current(Some(B));
        assert_eq!(h.count(Action::Pause(A)), 0);
    }

    #[test]
    fn a_session_that_became_current_as_its_timer_fired_is_not_released() {
        let mut p = Parking::new(PARK_RELEASE_MS, 0);
        p.on_current_changed(Some(A), 0);
        p.on_current_changed(Some(B), 0);
        // The user is back on A when the (not yet cancelled) timer's callback runs.
        p.current = Some(A);
        assert!(p.on_release_timer(A, true).is_empty());
    }

    #[test]
    fn a_session_that_no_longer_exists_is_not_released() {
        let mut p = Parking::new(PARK_RELEASE_MS, 0);
        p.on_current_changed(Some(A), 0);
        p.on_current_changed(Some(B), 0);
        assert!(p.on_release_timer(A, false).is_empty());
        assert!(!p.is_released(A));
    }

    #[test]
    fn the_idle_tab_gives_back_streams_then_the_index_and_keeps_its_watcher() {
        let mut h = Harness::new(IDLE_RELEASE_MS);
        h.current(Some(A));
        h.activity();
        h.advance(IDLE_RELEASE_MS - 1);
        assert_eq!(h.count(Action::ReleaseStreams(A)), 0);
        h.advance(1);
        // 1. First stage: streams go, the index stays, the watcher was never paused.
        assert_eq!(h.count(Action::ReleaseStreams(A)), 1);
        assert_eq!(h.count(Action::ReleaseIndex(A)), 0);
        assert_eq!(h.count(Action::Pause(A)), 0);
        assert!(h.parking.is_released(A));
        // 2. Second stage, INDEX_IDLE_FACTOR times the delay after the last request.
        h.advance(IDLE_RELEASE_MS * (INDEX_IDLE_FACTOR - 1) - 1);
        assert_eq!(h.count(Action::ReleaseIndex(A)), 0);
        h.advance(1);
        assert_eq!(h.count(Action::ReleaseIndex(A)), 1);
        // 3. Idle for longer: nothing more to give back, and no timer left running.
        h.advance(IDLE_RELEASE_MS * 10);
        assert_eq!(h.count(Action::ReleaseStreams(A)), 1);
        assert_eq!(h.pending(), 0);
    }

    #[test]
    fn every_request_moves_both_deadlines() {
        let mut h = Harness::new(IDLE_RELEASE_MS);
        h.current(Some(A));
        // 1. A request every 4 minutes: never idle for 5.
        for _ in 0..5 {
            h.advance(4 * 60_000);
            h.activity();
        }
        assert_eq!(h.count(Action::ReleaseStreams(A)), 0);
        // 2. Quiet: the streams go 5 minutes after the last request.
        h.advance(IDLE_RELEASE_MS);
        assert_eq!(h.count(Action::ReleaseStreams(A)), 1);
        // 3. In use again before the index's turn: it is kept, and the wait starts from this request.
        h.activity();
        assert!(!h.parking.is_released(A));
        h.advance(IDLE_RELEASE_MS * INDEX_IDLE_FACTOR - 1);
        assert_eq!(h.count(Action::ReleaseIndex(A)), 0);
        assert_eq!(h.count(Action::ReleaseStreams(A)), 2);
        h.advance(1);
        assert_eq!(h.count(Action::ReleaseIndex(A)), 1);
    }

    #[test]
    fn the_dashboard_and_a_closed_current_tab_stop_the_wait_and_a_switch_restarts_it() {
        let mut h = Harness::new(IDLE_RELEASE_MS);
        h.current(Some(A));
        h.current(None);
        // 1. On the Dashboard only the parking delay runs.
        h.advance(PARK_RELEASE_MS);
        assert_eq!(h.count(Action::ReleaseStreams(A)), 1);
        assert_eq!(h.pending(), 0);
        // 2. A closed current tab leaves no idle timer behind.
        h.current(Some(B));
        h.closed(B);
        assert_eq!(h.pending(), 0);
        // 3. A switch restarts the wait for the tab that arrived.
        h.current(Some(C));
        h.advance(4 * 60_000);
        h.current(Some(A));
        h.advance(4 * 60_000);
        assert_eq!(h.count(Action::ReleaseStreams(A)), 1);
        h.advance(60_000);
        assert_eq!(h.count(Action::ReleaseStreams(A)), 2);
    }

    #[test]
    fn an_idle_wait_of_zero_turns_the_idle_release_off() {
        let mut h = Harness::new(0);
        h.current(Some(A));
        h.activity();
        assert_eq!(h.pending(), 0);
        h.advance(IDLE_RELEASE_MS * 10);
        assert_eq!(h.count(Action::ReleaseStreams(A)), 0);
    }
}
