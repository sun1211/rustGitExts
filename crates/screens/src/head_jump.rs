//! The grid follows HEAD: once the checked-out branch or commit changes (a checkout, a commit, a fetch that moved the branch, or
//! the same made in a terminal and seen by the watcher) the grid selects the new HEAD's row a single time, unless the person picked
//! another row after the change. Pure, so it is unit-testable.
//!
//! Spec: `browse/head-jump-guard.ts` (`HeadJumpGuard`), the HEAD-key effect of `browse-window.tsx` (`getHeadKey`, `lastHeadKeyRef`,
//! `headJumpGuard`). Not built here: the scroll to the row (the grid has no scroll-to-row yet), the widening of the loaded page for a HEAD
//! beyond it (`locateRevision`), and the "That revision is not in the list" notice.

use std::collections::BTreeSet;

/// Decides whether the automatic jump to a new HEAD may still take the selection (`HeadJumpGuard`).
///
/// The rule: a pick made AFTER the change was seen keeps the selection; a change seen after a pick still jumps (a commit made in the
/// Commit dialog selects the new commit, whatever was selected before). While the repository is still opening (until the first HEAD has
/// settled) nothing is a "change" yet: a row picked meanwhile keeps the selection too.
#[derive(Clone, Debug)]
pub struct HeadJumpGuard {
    picked_since_change: bool,
    is_opening: bool,
}

impl Default for HeadJumpGuard {
    fn default() -> Self {
        Self {
            picked_since_change: false,
            is_opening: true,
        }
    }
}

impl HeadJumpGuard {
    /// The checked-out commit or branch changed in the loaded data.
    pub fn head_changed(&mut self) {
        // 1. The first HEAD of a repository is its opening, not a change after a pick.
        if !self.is_opening {
            self.picked_since_change = false;
        }
    }

    /// The first HEAD has settled (the open-time jump has been decided): later HEAD changes are changes.
    pub fn opening_finished(&mut self) {
        self.is_opening = false;
    }

    /// The person picked rows (a click, a key, a context menu).
    pub fn user_picked(&mut self) {
        self.picked_since_change = true;
    }

    /// True when the jump to the new HEAD may select it: nothing was picked since the change.
    pub fn allows_jump(&self) -> bool {
        !self.picked_since_change
    }
}

/// What one repository's grid remembers to follow HEAD: the last HEAD it saw, the guard, and the selection it left (so a different
/// selection in the next frame is a pick of the person's).
#[derive(Clone, Debug, Default)]
pub struct HeadFollow {
    guard: HeadJumpGuard,
    /// The checked-out branch (`None` when detached) and commit of the last frame that knew both.
    last: Option<(Option<String>, String)>,
    /// The selection after the last frame's own changes.
    seen: BTreeSet<String>,
}

impl HeadFollow {
    /// A new frame starts with `selected`: when it differs from what the last frame left, the person picked it.
    pub fn note_selection(&mut self, selected: &BTreeSet<String>) {
        if *selected != self.seen {
            self.guard.user_picked();
            self.seen.clone_from(selected);
        }
    }

    /// The frame's own changes are done: `selected` is what it leaves (a jump or the opening's pick is not the person's).
    pub fn leave_selection(&mut self, selected: &BTreeSet<String>) {
        self.seen.clone_from(selected);
    }

    /// Looks at HEAD (`branch` is `None` while detached, `head` is `None` while no commit is checked out or loaded): true when the
    /// selection should move to HEAD's row now.
    pub fn observe(&mut self, branch: Option<&str>, head: Option<&str>) -> bool {
        // 1. Nothing to follow until a commit is checked out.
        let Some(head) = head else {
            return false;
        };
        let key = (branch.map(str::to_owned), head.to_owned());
        // 2. The same HEAD as before.
        if self.last.as_ref() == Some(&key) {
            return false;
        }
        // 3. It changed. The first one is the opening (the initial selection picks the row); later ones are changes.
        self.guard.head_changed();
        let opening = self.last.is_none();
        self.last = Some(key);
        let jump = !opening && self.guard.allows_jump();
        self.guard.opening_finished();
        jump
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    /// Ported from `head-jump-guard.test.ts`: nobody picked anything, so the jump is allowed.
    #[test]
    fn allows_the_jump_when_nobody_picked_anything() {
        let mut guard = HeadJumpGuard::default();
        guard.opening_finished();
        guard.head_changed();
        assert!(guard.allows_jump());
    }

    /// A row picked after the new HEAD arrived keeps the selection (the jump must not land on top of the click).
    #[test]
    fn keeps_a_row_picked_after_the_new_head_arrived() {
        let mut guard = HeadJumpGuard::default();
        guard.opening_finished();
        guard.head_changed();
        guard.user_picked();
        assert!(!guard.allows_jump());
    }

    /// A HEAD that changed after the last pick still jumps (a commit made in the Commit dialog).
    #[test]
    fn still_jumps_for_a_head_that_changed_after_the_last_pick() {
        let mut guard = HeadJumpGuard::default();
        guard.opening_finished();
        guard.user_picked();
        guard.head_changed();
        assert!(guard.allows_jump());
    }

    /// A pick is forgotten each time HEAD changes again.
    #[test]
    fn forgets_a_pick_each_time_head_changes_again() {
        let mut guard = HeadJumpGuard::default();
        guard.opening_finished();
        guard.head_changed();
        guard.user_picked();
        guard.head_changed();
        assert!(guard.allows_jump());
    }

    /// Before any change or pick, at open, the jump is allowed.
    #[test]
    fn allows_the_jump_at_open() {
        assert!(HeadJumpGuard::default().allows_jump());
    }

    /// A row picked while the repository is still opening is kept: the open-time jump must not take it.
    #[test]
    fn keeps_a_row_picked_while_the_repository_is_still_opening() {
        let mut guard = HeadJumpGuard::default();
        guard.user_picked();
        guard.head_changed();
        guard.head_changed();
        assert!(!guard.allows_jump());
    }

    /// A HEAD change after the opening is a change again.
    #[test]
    fn treats_a_head_change_after_the_opening_as_a_change_again() {
        let mut guard = HeadJumpGuard::default();
        guard.user_picked();
        guard.head_changed();
        guard.opening_finished();
        guard.head_changed();
        assert!(guard.allows_jump());
    }

    /// The first HEAD is the opening: no jump from here (the initial selection picks the row), whatever follows.
    #[test]
    fn the_first_head_is_the_opening_and_the_same_head_again_is_nothing() {
        let mut follow = HeadFollow::default();
        assert!(!follow.observe(Some("main"), Some("c2")));
        assert!(!follow.observe(Some("main"), Some("c2")));
    }

    /// A new commit on the same branch (a checkout, a commit, a reset) moves the selection once.
    #[test]
    fn a_new_commit_jumps_once() {
        let mut follow = HeadFollow::default();
        follow.observe(Some("main"), Some("c2"));
        assert!(follow.observe(Some("main"), Some("c1")));
        assert!(!follow.observe(Some("main"), Some("c1")), "a single time");
    }

    /// Switching to a branch at the same commit still jumps: the key is the branch and the commit (`getHeadKey`).
    #[test]
    fn another_branch_at_the_same_commit_jumps() {
        let mut follow = HeadFollow::default();
        follow.observe(Some("main"), Some("c2"));
        assert!(follow.observe(Some("develop"), Some("c2")));
    }

    /// A detached HEAD is a HEAD of its own: leaving a branch for its commit is a change.
    #[test]
    fn a_detached_head_is_a_change() {
        let mut follow = HeadFollow::default();
        follow.observe(Some("main"), Some("c2"));
        assert!(follow.observe(None, Some("c2")));
    }

    /// No commit checked out (or none loaded): nothing to follow, and the next real HEAD is still compared with the last known one.
    #[test]
    fn no_head_is_nothing_to_follow() {
        let mut follow = HeadFollow::default();
        follow.observe(Some("main"), Some("c2"));
        assert!(!follow.observe(Some("main"), None));
        assert!(!follow.observe(Some("main"), Some("c2")));
    }

    /// A selection that is not the one the last frame left is a pick, and a pick after the change keeps it; the next change jumps again.
    #[test]
    fn a_pick_before_the_change_does_not_stop_the_jump_but_one_after_it_does() {
        let mut follow = HeadFollow::default();
        follow.observe(Some("main"), Some("c2"));
        follow.leave_selection(&set(&["c2"]));
        // The person picks another row; then HEAD changes: the change is seen after the pick, so it jumps.
        follow.note_selection(&set(&["c1"]));
        assert!(follow.observe(Some("main"), Some("c0")));
        follow.leave_selection(&set(&["c0"]));
        // The jump's own selection is not a pick.
        follow.note_selection(&set(&["c0"]));
        assert!(follow.guard.allows_jump());
        // A pick, then the branch part of the key settles late: this change is seen after the pick, which resets it (as in the original).
        follow.note_selection(&set(&["c1"]));
        assert!(!follow.guard.allows_jump());
    }
}
