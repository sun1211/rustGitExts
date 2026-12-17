//! Which operations a repo state allows. Ported: $SRC packages/core/src/domain/rules/repo-state-gating.ts.

use crate::models::repo_state::{has_unresolved_conflicts, RepoState};

/// Whether committing is allowed: git refuses to commit with unresolved conflicts.
pub fn can_commit(state: RepoState) -> bool {
    !has_unresolved_conflicts(state)
}

/// Whether starting a NEW checkout / merge / rebase / cherry-pick / revert is allowed (only from clean).
pub fn can_start_new_operation(state: RepoState) -> bool {
    state == RepoState::Clean
}

/// Whether "continue" is offered for the current operation (any in-progress operation except bisect).
pub fn can_continue_operation(state: RepoState) -> bool {
    !matches!(state, RepoState::Clean | RepoState::Bisecting)
}

/// Whether "abort" is offered. Safety rule (convention §11.4): always available while an operation runs.
pub fn can_abort_operation(state: RepoState) -> bool {
    state != RepoState::Clean
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ported: $SRC test/domain/rules/repo-state-gating.test.ts
    #[test]
    fn commit_blocked_only_while_conflicts_unresolved() {
        assert!(!can_commit(RepoState::Merging { has_conflicts: true }));
        assert!(can_commit(RepoState::Merging { has_conflicts: false }));
        assert!(can_commit(RepoState::Clean));
    }

    #[test]
    fn new_operation_only_from_clean() {
        assert!(can_start_new_operation(RepoState::Clean));
        assert!(!can_start_new_operation(RepoState::Rebasing {
            step: 1,
            total: 2,
            has_conflicts: false
        }));
    }

    #[test]
    fn continue_offered_except_bisect_and_clean() {
        assert!(can_continue_operation(RepoState::CherryPicking {
            has_conflicts: true
        }));
        assert!(!can_continue_operation(RepoState::Bisecting));
        assert!(!can_continue_operation(RepoState::Clean));
    }

    #[test]
    fn abort_always_available_while_in_progress() {
        assert!(can_abort_operation(RepoState::RebasingInteractive {
            step: 1,
            total: 5,
            has_conflicts: true
        }));
        assert!(can_abort_operation(RepoState::Bisecting));
        assert!(!can_abort_operation(RepoState::Clean));
    }
}
