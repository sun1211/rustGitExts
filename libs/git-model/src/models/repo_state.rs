//! Repository mid-operation state. Ported: $SRC packages/core/src/domain/models/repo-state.ts.

use serde::{Deserialize, Serialize};

/// The repository's current mid-operation state (Original: the `InTheMiddleOf*` family on `GitModule`).
/// An enum, not booleans: only one state is active at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum RepoState {
    Clean,
    Merging {
        has_conflicts: bool,
    },
    Rebasing {
        step: u32,
        total: u32,
        has_conflicts: bool,
    },
    RebasingInteractive {
        step: u32,
        total: u32,
        has_conflicts: bool,
    },
    Bisecting,
    CherryPicking {
        has_conflicts: bool,
    },
    Reverting {
        has_conflicts: bool,
    },
    ApplyingMailbox {
        has_conflicts: bool,
    },
}

/// True for any state other than clean: an operation is in progress.
pub fn is_repo_busy(state: RepoState) -> bool {
    state != RepoState::Clean
}

/// True when the current state has unresolved conflicts blocking a continue / commit.
pub fn has_unresolved_conflicts(state: RepoState) -> bool {
    match state {
        RepoState::Clean | RepoState::Bisecting => false,
        RepoState::Merging { has_conflicts }
        | RepoState::Rebasing { has_conflicts, .. }
        | RepoState::RebasingInteractive { has_conflicts, .. }
        | RepoState::CherryPicking { has_conflicts }
        | RepoState::Reverting { has_conflicts }
        | RepoState::ApplyingMailbox { has_conflicts } => has_conflicts,
    }
}

/// A short, stable label for the state's kind, for logs and UI banners.
pub fn get_repo_state_label(state: RepoState) -> &'static str {
    match state {
        RepoState::Clean => "clean",
        RepoState::Merging { .. } => "merging",
        RepoState::Rebasing { .. } => "rebasing",
        RepoState::RebasingInteractive { .. } => "rebasing (interactive)",
        RepoState::Bisecting => "bisecting",
        RepoState::CherryPicking { .. } => "cherry-picking",
        RepoState::Reverting { .. } => "reverting",
        RepoState::ApplyingMailbox { .. } => "applying a mailbox patch",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ported: $SRC test/domain/models/repo-state.test.ts
    #[test]
    fn busy_is_false_only_for_clean() {
        assert!(!is_repo_busy(RepoState::Clean));
        assert!(is_repo_busy(RepoState::Bisecting));
    }

    #[test]
    fn conflicts_read_from_operation_states() {
        assert!(has_unresolved_conflicts(RepoState::Merging {
            has_conflicts: true
        }));
        assert!(!has_unresolved_conflicts(RepoState::Merging {
            has_conflicts: false
        }));
    }

    #[test]
    fn clean_and_bisecting_have_no_conflicts() {
        assert!(!has_unresolved_conflicts(RepoState::Clean));
        assert!(!has_unresolved_conflicts(RepoState::Bisecting));
    }

    #[test]
    fn label_per_kind() {
        let s = RepoState::RebasingInteractive {
            step: 1,
            total: 3,
            has_conflicts: false,
        };
        assert_eq!(get_repo_state_label(s), "rebasing (interactive)");
    }

    // Edge: the JSON shape equals $SRC's discriminated union (`kind` + camelCase fields).
    #[test]
    fn json_shape_matches_src() {
        let s = RepoState::Rebasing {
            step: 1,
            total: 2,
            has_conflicts: true,
        };
        assert_eq!(
            serde_json::to_string(&s).unwrap(),
            r#"{"kind":"rebasing","step":1,"total":2,"hasConflicts":true}"#
        );
        let parsed: RepoState = serde_json::from_str(r#"{"kind":"clean"}"#).unwrap();
        assert_eq!(parsed, RepoState::Clean);
    }
}
