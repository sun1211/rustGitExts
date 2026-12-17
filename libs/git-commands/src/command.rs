//! A structured git invocation. Ported: $SRC packages/core/src/git/commands/types.ts.

/// What a command does, derived from its two flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitCommandKind {
    Read,
    Mutate,
    Remote,
}

/// One git call as data: argv plus the two accurate flags the operation pipeline relies on
/// (process UI, credential flow, repo-changed notification; convention §11.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitCommand {
    /// Built only by `ArgBuilder` / `GitArgBuilder`; never string concatenation. No `git` at index 0.
    pub argv: Vec<String>,
    /// True when the command talks to a remote (needs credentials, shows network progress).
    pub accesses_remote: bool,
    /// True when the command can change refs, the index or the working tree.
    pub changes_repo_state: bool,
    pub kind: GitCommandKind,
}

fn git_command(argv: Vec<String>, accesses_remote: bool, changes_repo_state: bool) -> GitCommand {
    // 1. Remote wins over mutate, mutate wins over read.
    let kind = if accesses_remote {
        GitCommandKind::Remote
    } else if changes_repo_state {
        GitCommandKind::Mutate
    } else {
        GitCommandKind::Read
    };
    GitCommand {
        argv,
        accesses_remote,
        changes_repo_state,
        kind,
    }
}

/// A read-only local command: no network access, no repo-state change.
pub fn read_command(argv: Vec<String>) -> GitCommand {
    git_command(argv, false, false)
}

/// A local command that mutates refs / index / working tree but never touches the network.
pub fn mutate_command(argv: Vec<String>) -> GitCommand {
    git_command(argv, false, true)
}

/// A command that accesses a remote; almost always also changes repo state (fetch updates tracking refs).
pub fn remote_command(argv: Vec<String>, changes_repo_state: bool) -> GitCommand {
    git_command(argv, true, changes_repo_state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_follow_the_flags() {
        assert_eq!(read_command(vec![]).kind, GitCommandKind::Read);
        assert_eq!(mutate_command(vec![]).kind, GitCommandKind::Mutate);
        assert_eq!(remote_command(vec![], true).kind, GitCommandKind::Remote);
        // Edge: a remote command that changes nothing is still remote, with the flag false.
        let c = remote_command(vec![], false);
        assert_eq!(
            (c.kind, c.changes_repo_state, c.accesses_remote),
            (GitCommandKind::Remote, false, true)
        );
    }
}
