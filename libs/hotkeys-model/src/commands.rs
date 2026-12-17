//! Hotkey-able command ids, grouped by scope. Ported: $SRC `features/hotkeys/commands.ts` (reduced from the
//! original's per-form command list to what the desktop UI wires: 35 commands in 4 scopes).

/// Defines a string enum with its wire names, `ALL`, `as_str` and a parser.
macro_rules! wire_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name { $($variant),+ }
        impl $name {
            /// Every value, in declaration order (the order of the `$SRC` `as const` array).
            pub const ALL: &'static [$name] = &[$($name::$variant),+];
            /// The wire name.
            pub fn as_str(self) -> &'static str {
                match self { $($name::$variant => $text),+ }
            }
            /// The value with that wire name.
            pub fn parse(text: &str) -> Option<$name> {
                match text { $($text => Some($name::$variant),)+ _ => None }
            }
        }
    };
}

wire_enum!(
    /// Which part of the app a binding is active in.
    HotkeyScope { Browse = "Browse", RevisionGrid = "RevisionGrid", Commit = "Commit", FileViewer = "FileViewer" }
);

wire_enum!(
    /// Every command a key can be bound to (the 28 Browse commands, 3 RevisionGrid, 2 Commit, 2 FileViewer).
    HotkeyCommand {
        Refresh = "refresh",
        Fetch = "fetch",
        Pull = "pull",
        Push = "push",
        Stash = "stash",
        PopStash = "popStash",
        Commit = "commit",
        OpenTools = "openTools",
        OpenSettings = "openSettings",
        CheckoutBranch = "checkoutBranch",
        GoToCommit = "goToCommit",
        GoToCurrentRevision = "goToCurrentRevision",
        FindInList = "findInList",
        CommandLog = "commandLog",
        OpenRepository = "openRepository",
        FileExplorer = "fileExplorer",
        NewRepository = "newRepository",
        CloneRepository = "cloneRepository",
        CloseRepository = "closeRepository",
        ShowDashboard = "showDashboard",
        FilterCommits = "filterCommits",
        ToggleSidebar = "toggleSidebar",
        ToggleDetails = "toggleDetails",
        OpenTerminal = "openTerminal",
        NewBranch = "newBranch",
        MergeBranch = "mergeBranch",
        GoToParent = "goToParent",
        GoToChild = "goToChild",
        CherryPick = "cherryPick",
        RevertCommit = "revertCommit",
        CheckoutRevision = "checkoutRevision",
        CommitCurrent = "commitCurrent",
        AmendCommit = "amendCommit",
        NextHunk = "nextHunk",
        PreviousHunk = "previousHunk",
    }
);

impl HotkeyScope {
    /// The commands of this scope, in the order of `$SRC` `COMMANDS_BY_SCOPE`.
    pub fn commands(self) -> &'static [HotkeyCommand] {
        use HotkeyCommand as C;
        match self {
            HotkeyScope::Browse => &[
                C::Refresh,
                C::Fetch,
                C::Pull,
                C::Push,
                C::Stash,
                C::PopStash,
                C::Commit,
                C::OpenTools,
                C::OpenSettings,
                C::CheckoutBranch,
                C::GoToCommit,
                C::GoToCurrentRevision,
                C::FindInList,
                C::CommandLog,
                C::OpenRepository,
                C::FileExplorer,
                C::NewRepository,
                C::CloneRepository,
                C::CloseRepository,
                C::ShowDashboard,
                C::FilterCommits,
                C::ToggleSidebar,
                C::ToggleDetails,
                C::OpenTerminal,
                C::NewBranch,
                C::MergeBranch,
                C::GoToParent,
                C::GoToChild,
            ],
            HotkeyScope::RevisionGrid => &[C::CherryPick, C::RevertCommit, C::CheckoutRevision],
            HotkeyScope::Commit => &[C::CommitCurrent, C::AmendCommit],
            HotkeyScope::FileViewer => &[C::NextHunk, C::PreviousHunk],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Edge (P2-04): the catalogue has 35 commands in 4 scopes, each in exactly one scope, with unique wire names.
    #[test]
    fn hotkeys_commands_35_in_4_scopes_each_in_one_scope() {
        assert_eq!(HotkeyScope::ALL.len(), 4);
        assert_eq!(HotkeyCommand::ALL.len(), 35);
        let total: usize = HotkeyScope::ALL.iter().map(|s| s.commands().len()).sum();
        assert_eq!(total, 35);
        for command in HotkeyCommand::ALL {
            let owners = HotkeyScope::ALL
                .iter()
                .filter(|s| s.commands().contains(command))
                .count();
            assert_eq!(owners, 1, "{}", command.as_str());
            assert_eq!(HotkeyCommand::parse(command.as_str()), Some(*command));
        }
        assert_eq!(HotkeyCommand::parse("noSuchCommand"), None);
        assert_eq!(HotkeyScope::parse("browse"), None);
    }
}
