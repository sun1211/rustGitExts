//! The request a domain feature hands to the `operations` feature (ARCHITECTURE §9.4): one or more git steps run as
//! one operation, an optional state guard and the before/after scripts. Data only: features never call each other
//! (I4), they send this as the params of the command `operations.start`.

use serde::{Deserialize, Serialize};

use crate::{GitCommand, GitCommandKind};

/// A script to run around git, ready to start (no tokens left to substitute).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Hook {
    /// Program.
    pub command: String,
    /// Arguments (argv, never a shell line).
    #[serde(default)]
    pub args: Vec<String>,
    /// Working folder; the repository when absent.
    #[serde(default)]
    pub cwd: Option<String>,
    /// A `Before*` script that may stop the operation: a non-zero exit (or a start failure) does.
    #[serde(default)]
    pub cancels: bool,
    /// The script's name, for the question and for what a stop says.
    #[serde(default)]
    pub name: String,
    /// Ask the person before it runs ("ask for confirmation"); a "no" stops a `Before*` script's operation.
    #[serde(default)]
    pub ask: bool,
    /// Start it and do not wait ("run in background"): it can stop nothing.
    #[serde(default)]
    pub background: bool,
}

/// The scripts bound to an operation.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Hooks {
    /// Run before git, in order.
    pub before: Vec<Hook>,
    /// Run after git succeeded, in order.
    pub after: Vec<Hook>,
}

/// One git call of an operation.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Step {
    /// Built by this library; no `git` at index 0.
    pub argv: Vec<String>,
    /// The call talks to a remote.
    pub accesses_remote: bool,
    /// The call can change refs, the index or the working tree.
    pub changes_repo_state: bool,
    /// Runs only when tracked files have local changes (checked once, before the first step): a stash that would
    /// save nothing must not be followed by a pop of an older stash.
    pub when_dirty: bool,
    /// Text written to the command's stdin (`commit -F -`, `apply -`): nothing touches the disk.
    pub stdin: Option<String>,
    /// Run (best effort, newest first) when a LATER step does not succeed: puts back what this step took away, so a
    /// failed checkout does not leave the person's changes only in the stash.
    pub undo: Option<Vec<String>>,
}

impl Step {
    /// The command of this step.
    pub fn command(&self) -> GitCommand {
        // Remote wins over mutate, mutate wins over read (same rule as `libs/git-commands`).
        let kind = if self.accesses_remote {
            GitCommandKind::Remote
        } else if self.changes_repo_state {
            GitCommandKind::Mutate
        } else {
            GitCommandKind::Read
        };
        GitCommand {
            argv: self.argv.clone(),
            accesses_remote: self.accesses_remote,
            changes_repo_state: self.changes_repo_state,
            kind,
        }
    }

    /// The same step with `text` on its stdin.
    pub fn with_stdin(mut self, text: impl Into<String>) -> Self {
        self.stdin = Some(text.into());
        self
    }

    /// The same step with the argv that undoes it should a later step fail.
    pub fn with_undo(mut self, command: GitCommand) -> Self {
        self.undo = Some(command.argv);
        self
    }

    /// The same step, run only when there is something to stash.
    pub fn when_dirty(mut self) -> Self {
        self.when_dirty = true;
        self
    }
}

impl From<GitCommand> for Step {
    fn from(command: GitCommand) -> Self {
        Self {
            argv: command.argv,
            accesses_remote: command.accesses_remote,
            changes_repo_state: command.changes_repo_state,
            when_dirty: false,
            stdin: None,
            undo: None,
        }
    }
}

/// A repository-state rule checked in the job, before git (`repo-state-gating`).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Guard {
    /// Committing: refused while conflicts are unresolved.
    CanCommit,
    /// A new checkout, merge, rebase, cherry-pick or revert: only from a clean state.
    CanStartOperation,
    /// Continue or skip: only while an operation is in progress (and not a bisect).
    CanContinue,
    /// Abort: always offered while an operation is in progress.
    CanAbort,
}

/// What `operations.start` takes.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct OperationSpec {
    /// Display name ("Push", "Checkout main").
    pub label: String,
    /// Run in order; the first that does not succeed ends the operation with its result.
    pub steps: Vec<Step>,
    /// Announce `RepoChanged` also when the last step failed (merge, rebase: a conflict is a change).
    pub notify_on_failure: bool,
    /// A state rule; a refused one ends the operation as `blocked` before any step.
    pub guard: Option<Guard>,
    /// Scripts around git.
    #[serde(flatten)]
    pub hooks: Hooks,
}

impl OperationSpec {
    /// A one-step operation.
    pub fn single(label: impl Into<String>, command: GitCommand) -> Self {
        Self {
            label: label.into(),
            steps: vec![command.into()],
            ..Self::default()
        }
    }

    /// The params of `operations.start`.
    pub fn to_params(&self) -> serde_json::Value {
        // A plain struct of strings, bools and lists always has a JSON form.
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mutate_command;

    #[test]
    fn a_spec_round_trips_through_its_params_with_hooks_flattened() {
        let mut spec = OperationSpec::single("Tag", mutate_command(vec!["tag".into(), "v1".into()]));
        spec.hooks.before.push(Hook {
            command: "x".into(),
            args: vec![],
            cwd: None,
            cancels: true,
            name: "x".into(),
            ask: false,
            background: false,
        });
        spec.guard = Some(Guard::CanCommit);
        let params = spec.to_params();
        assert_eq!(params["before"][0]["command"], "x");
        assert_eq!(params["guard"], "canCommit");
        assert_eq!(
            serde_json::from_value::<OperationSpec>(params).unwrap_or_default(),
            spec
        );
    }

    #[test]
    fn a_step_gets_the_kind_its_flags_say() {
        let step = Step {
            argv: vec!["push".into()],
            accesses_remote: true,
            changes_repo_state: true,
            ..Step::default()
        };
        assert_eq!(step.command().kind, GitCommandKind::Remote);
        let read = Step::default();
        assert_eq!(read.command().kind, GitCommandKind::Read);
    }
}
