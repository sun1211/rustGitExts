//! The toolbar's popovers: what the repository, branch and "more" popovers list, and what choosing a row does (spec
//! `repo-popover.tsx`, `branch-popover.tsx`, `more-menu.tsx`, `to-revision-filter.ts`). The drawing is the kit's `popover_menu`.

use egui::Rect;
use gx_contracts::RepoSessionInfo;
use gx_feature_hotkeys::HotkeyState;
use gx_feature_recent::RecentState;
use gx_feature_refs::RefsState;
use gx_feature_status::StatusState;
use gx_hotkeys_model::{find_binding, format_binding, HotkeyCommand, HotkeyScope};
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::widgets::popover_menu::{self, Entry, Lead, Row, SearchSlot};

use crate::browse_filter::{load_params, Branches, BrowseFilter, TextKind};
use crate::Intent;

/// The popover's width per kind (`width={240}`, `230`, `180`).
pub const REPO_WIDTH: f32 = 240.0;
pub const BRANCH_WIDTH: f32 = 230.0;
pub const MORE_WIDTH: f32 = 180.0;
/// The repository popover lists the open repository and at most this many other recent ones.
const OTHER_RECENTS: usize = 5;

/// Which popover is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Repo,
    Branch,
    More,
    /// The Fetch button's drop-down (`pull_menu`).
    Pull,
    /// The funnel button's menu: reset the path filter, reset every filter, "Advanced filter…".
    Filter,
}

/// What a row of the funnel's menu asks the window to do, beyond the reload the popover itself starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterChoice {
    /// "Advanced filter…": the Advanced filter dialog opens.
    Advanced,
    /// "Reset revision filters": the filter is back to its default (`DEFAULT_FILTER_STATE`), which also empties the typed text and
    /// switches the field's toggles off; the popover resets the history's filter, the window the rest.
    ResetAll,
}

/// UI-only state of the popovers.
#[derive(Clone, Debug, Default)]
pub struct PopoverState {
    pub open: Option<Which>,
    /// The branch list's search text; it is forgotten when the popover closes.
    pub query: String,
    /// True until the first frame of a newly opened popover was drawn (its first field takes the keyboard then).
    pub opening: bool,
    /// A dialog a chosen row asks the window to open; the window takes it.
    pub request: Option<crate::branch_dialogs::Request>,
    /// A row of the Fetch drop-down that was chosen; the window starts what it runs (it owns the process sheet).
    pub pull: Option<crate::pull_menu::Choice>,
    /// A row of the funnel's menu that the window carries out; the window takes it.
    pub filter: Option<FilterChoice>,
    /// The Command Log row was chosen; the toolbar takes it.
    pub command_log: bool,
    /// The Open in Terminal row was chosen; the toolbar takes it.
    pub terminal: bool,
    /// A row that stands for a toolbar button that has no room: the toolbar presses it.
    pub press: Option<&'static str>,
}

impl PopoverState {
    /// A press on the popover's button: opens it, or closes it when it is the open one. Opening starts with an empty search
    /// and the keyboard on the first field.
    pub fn toggle(&mut self, which: Which) {
        if self.open == Some(which) {
            self.close();
        } else {
            self.open = Some(which);
            self.query.clear();
            self.opening = true;
        }
    }

    /// Closes the popover and forgets its search text.
    pub fn close(&mut self) {
        self.open = None;
        self.query.clear();
    }
}

/// Where the three buttons that open a popover are.
#[derive(Clone, Copy, Debug)]
pub struct Anchors {
    pub repo: Rect,
    pub branch: Rect,
    pub more: Rect,
    /// How much of the toolbar fits: the other actions are the "More" popover's rows.
    pub level: u8,
    /// The whole Fetch split button: the original anchors its drop-down to it, not to the arrow.
    pub fetch: Rect,
    /// The funnel button.
    pub filter: Rect,
}

/// The shortcut texts the rows show ("⇧⌘D"); `None` when the command is unbound.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shortcuts {
    pub dashboard: Option<String>,
    pub new_branch: Option<String>,
    pub checkout: Option<String>,
}

/// The shortcut of a command as this platform writes it ("⇧⌘D", "Ctrl+Shift+D"), or `None` when unbound. The original always uses the mac
/// style, because there the popover only exists in the mac skin; here Linux has the popover too.
fn shortcut_text(keymap: &[gx_hotkeys_model::HotkeyDefinition], command: HotkeyCommand) -> Option<String> {
    // A command the Hotkeys page cleared keeps its entry with no key: that is unbound, not an empty shortcut.
    find_binding(keymap, HotkeyScope::Browse, command)
        .filter(|b| !b.key.is_empty())
        .map(|b| format_binding(b, crate::commit_keys::platform()))
}

/// What a row does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    OpenRepository(String),
    OpenDashboard,
    Checkout(String),
    Scope(Branches),
    ToggleReflog,
    ToggleFirstParent,
    /// "New Branch…": the Create branch sheet opens, asked for through [`PopoverState::request`].
    NewBranch,
    /// "Checkout…": the Checkout branch sheet opens, asked for through [`PopoverState::request`].
    CheckoutDialog,
    /// "Stash…": the Stash dialog opens, asked for through [`PopoverState::request`].
    StashDialog,
    /// "Reset path filter": the history is no longer narrowed to a path.
    ResetPath,
    /// What the filter field's text is looked for in.
    TextKind(TextKind),
    /// "Reset revision filters" and "Advanced filter…", carried out by the window (see [`FilterChoice`]).
    Filter(FilterChoice),
    /// "Command Log": the window opens, asked for through [`PopoverState::command_log`].
    CommandLog,
    /// "Open in Terminal": asked for through [`PopoverState::terminal`].
    Terminal,
    /// A row with nothing to run.
    NotYet,
}

/// The last folder name of a repository path.
fn base_name(path: &str) -> &str {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
}

/// The other recent repositories shown under the open one: the open one is left out, at most five remain.
pub fn other_recents(recents: &[String], current_path: &str) -> Vec<String> {
    recents
        .iter()
        .filter(|path| path.as_str() != current_path)
        .take(OTHER_RECENTS)
        .cloned()
        .collect()
}

/// The repository popover: the open repository (checked), the other recents, a rule, "Open Dashboard…".
pub fn repo_entries(current_path: &str, others: &[String], shortcuts: &Shortcuts) -> Vec<Entry> {
    let mut entries = vec![Entry::Row(Row {
        id: "repo:current".to_owned(),
        test_id: "repo-popover-item".to_owned(),
        label: base_name(current_path).to_owned(),
        lead: Lead::Check(true),
        shortcut: None,
        enabled: true,
        tooltip: None,
    })];
    for path in others {
        entries.push(Entry::Row(Row {
            id: format!("repo:{path}"),
            test_id: "repo-popover-item".to_owned(),
            label: base_name(path).to_owned(),
            lead: Lead::Check(false),
            shortcut: None,
            enabled: true,
            tooltip: None,
        }));
    }
    entries.push(Entry::Rule);
    entries.push(Entry::Row(Row {
        id: "dashboard".to_owned(),
        test_id: "repo-popover-dashboard".to_owned(),
        label: "Open Dashboard…".to_owned(),
        lead: Lead::Icon("repo-open"),
        shortcut: shortcuts.dashboard.clone(),
        enabled: true,
        tooltip: None,
    }));
    entries
}

/// The branches that match the search: case-insensitive substring of the trimmed text; an empty text keeps all (`filterNames`).
pub fn filter_branches<'a>(names: &'a [String], query: &str) -> Vec<&'a String> {
    let needle = query.trim().to_lowercase();
    names
        .iter()
        .filter(|name| needle.is_empty() || name.to_lowercase().contains(&needle))
        .collect()
}

fn row(id: &str, test_id: &'static str, label: &str, lead: Lead, shortcut: Option<String>) -> Entry {
    Entry::Row(Row {
        id: id.to_owned(),
        test_id: test_id.to_owned(),
        label: label.to_owned(),
        lead,
        shortcut,
        enabled: true,
        tooltip: None,
    })
}

/// The branch popover: search, the matching local branches (the current one checked), New Branch… and Checkout…, the three
/// scopes (and the branch-name field while "Filtered branches" is on), then Show reflog and Show only first parent.
pub fn branch_entries(
    names: &[String],
    current: Option<&str>,
    query: &str,
    filter: &BrowseFilter,
    shortcuts: &Shortcuts,
) -> Vec<Entry> {
    let mut entries = vec![Entry::Search(0)];
    for name in filter_branches(names, query) {
        let lead = Lead::Check(Some(name.as_str()) == current);
        entries.push(row(
            &format!("branch:{name}"),
            "branch-popover-item",
            name,
            lead,
            None,
        ));
    }
    entries.push(Entry::Rule);
    entries.push(row(
        "new-branch",
        "branch-popover-new",
        "New Branch…",
        Lead::Icon("branch-create"),
        shortcuts.new_branch.clone(),
    ));
    entries.push(row(
        "checkout",
        "branch-popover-checkout",
        "Checkout…",
        Lead::Icon("branch-checkout"),
        shortcuts.checkout.clone(),
    ));
    entries.push(Entry::Rule);
    let scope = |scope: Branches, id: &str, test_id: &'static str, label: &str| {
        row(id, test_id, label, Lead::Check(filter.branches == scope), None)
    };
    entries.push(scope(
        Branches::All,
        "scope:all",
        "branch-popover-scope-all",
        "All branches",
    ));
    entries.push(scope(
        Branches::Current,
        "scope:current",
        "branch-popover-scope-current",
        "Current branch only",
    ));
    entries.push(scope(
        Branches::Filtered,
        "scope:filtered",
        "branch-popover-scope-filtered",
        "Filtered branches",
    ));
    // The branch-name field only exists while the scope is "Filtered branches".
    if filter.branches == Branches::Filtered {
        entries.push(Entry::Search(1));
    }
    entries.push(Entry::Rule);
    entries.push(row(
        "reflog",
        "branch-popover-reflog",
        "Show reflog",
        Lead::Check(filter.show_reflog),
        None,
    ));
    entries.push(row(
        "first-parent",
        "branch-popover-first-parent",
        "Show only first parent",
        Lead::Check(filter.first_parent_only),
        None,
    ));
    entries
}

/// The "More" popover: the actions the toolbar has no room for at `level` (`buildMacMainItems`), in this order.
pub fn more_entries(level: u8) -> Vec<Entry> {
    [
        ("stash", "more-menu-stash", "Stash…", "stash", 3),
        ("refresh", "more-menu-refresh", "Refresh", "rotate-cw", 1),
        (
            "file-explorer",
            "more-menu-file-explorer",
            crate::native_toolbar::FILE_EXPLORER,
            "folder-search",
            2,
        ),
        ("terminal", "more-menu-terminal", "Open in Terminal", "console", 3),
        (
            "command-log",
            "more-menu-command-log",
            "Command Log",
            "command-log",
            3,
        ),
        ("settings", "more-menu-settings", "Settings", "settings-gear", 2),
    ]
    .into_iter()
    .filter(|(_, _, _, _, inline_from)| level < *inline_from)
    .map(|(id, test_id, label, icon, _)| row(&format!("more:{id}"), test_id, label, Lead::Icon(icon), None))
    .collect()
}

/// The funnel's menu (spec `buildFilterOptionsItem`): what the filter field matches, with the current one checked, a rule, "Reset path
/// filter", "Reset revision filters", a rule, "Advanced filter…".
pub fn filter_entries(kind: TextKind) -> Vec<Entry> {
    let kinds = [
        (
            "filter:kind-message",
            "filter-menu-kind-message",
            "Message",
            TextKind::Message,
        ),
        (
            "filter:kind-author",
            "filter-menu-kind-author",
            "Author",
            TextKind::Author,
        ),
        (
            "filter:kind-committer",
            "filter-menu-kind-committer",
            "Committer",
            TextKind::Committer,
        ),
        (
            "filter:kind-diff",
            "filter-menu-kind-diff",
            "Diff contains (SLOW)",
            TextKind::Diff,
        ),
    ];
    let mut entries: Vec<Entry> = kinds
        .into_iter()
        .map(|(id, test_id, label, of)| row(id, test_id, label, Lead::Check(of == kind), None))
        .collect();
    entries.push(Entry::Rule);
    entries.extend([
        row(
            "filter:reset-path",
            "filter-menu-reset-path",
            "Reset path filter",
            Lead::Check(false),
            None,
        ),
        row(
            "filter:reset-all",
            "filter-menu-reset-all",
            "Reset revision filters",
            Lead::Check(false),
            None,
        ),
        Entry::Rule,
        row(
            "filter:advanced",
            "filter-menu-advanced",
            "Advanced filter…",
            Lead::Check(false),
            None,
        ),
    ]);
    entries
}

/// What the row with this id does in the popover `which`.
pub fn action_of(id: &str) -> Action {
    if id == "repo:current" {
        // The open repository is already open: choosing it only closes the popover.
        return Action::NotYet;
    }
    if let Some(path) = id.strip_prefix("repo:") {
        return Action::OpenRepository(path.to_owned());
    }
    if let Some(name) = id.strip_prefix("branch:") {
        return Action::Checkout(name.to_owned());
    }
    match id {
        "dashboard" => Action::OpenDashboard,
        "scope:all" => Action::Scope(Branches::All),
        "scope:current" => Action::Scope(Branches::Current),
        "scope:filtered" => Action::Scope(Branches::Filtered),
        "reflog" => Action::ToggleReflog,
        "first-parent" => Action::ToggleFirstParent,
        "new-branch" => Action::NewBranch,
        "checkout" => Action::CheckoutDialog,
        "more:stash" => Action::StashDialog,
        "filter:kind-message" => Action::TextKind(TextKind::Message),
        "filter:kind-author" => Action::TextKind(TextKind::Author),
        "filter:kind-committer" => Action::TextKind(TextKind::Committer),
        "filter:kind-diff" => Action::TextKind(TextKind::Diff),
        "filter:reset-path" => Action::ResetPath,
        "filter:reset-all" => Action::Filter(FilterChoice::ResetAll),
        "filter:advanced" => Action::Filter(FilterChoice::Advanced),
        "more:command-log" => Action::CommandLog,
        "more:terminal" => Action::Terminal,
        _ => Action::NotYet,
    }
}

/// What applying an action changes: the intents to run and whether the popover closes.
#[derive(Debug, Default, PartialEq)]
pub struct Applied {
    pub intents: Vec<Intent>,
    pub close: bool,
}

/// Applies `action`: a filter row edits `filter` and reloads the history (the popover stays open, as `setFilter` leaves it);
/// every other row closes the popover.
pub fn apply(
    action: &Action,
    session: u64,
    current_branch: Option<&str>,
    filter: &mut BrowseFilter,
) -> Applied {
    let on_repo = |id: &str, params: serde_json::Value| Intent::Run {
        id: id.to_owned(),
        params,
        repo: Some(session),
    };
    let reload = |filter: &BrowseFilter| on_repo("revisions.load", load_params(filter));
    match action {
        Action::OpenRepository(path) => Applied {
            intents: vec![Intent::run("workspace.open", serde_json::json!({ "path": path }))],
            close: true,
        },
        Action::OpenDashboard => Applied {
            // Every tab stays open behind the Dashboard, so there is nothing to ask.
            intents: vec![Intent::run("workspace.clearCurrent", serde_json::Value::Null)],
            close: true,
        },
        Action::Checkout(name) => Applied {
            // Choosing the checked-out branch only closes the popover.
            intents: if Some(name.as_str()) == current_branch {
                Vec::new()
            } else {
                vec![on_repo(
                    "branches.checkoutBranch",
                    serde_json::json!({ "name": name }),
                )]
            },
            close: true,
        },
        Action::Scope(scope) => {
            filter.branches = *scope;
            Applied {
                intents: vec![reload(filter)],
                close: false,
            }
        }
        Action::ToggleReflog => {
            filter.show_reflog = !filter.show_reflog;
            Applied {
                intents: vec![reload(filter)],
                close: false,
            }
        }
        Action::ToggleFirstParent => {
            filter.first_parent_only = !filter.first_parent_only;
            Applied {
                intents: vec![reload(filter)],
                close: false,
            }
        }
        Action::TextKind(kind) => {
            let before = load_params(filter);
            filter.text_kind = *kind;
            // With nothing typed the history stays as it is.
            let changed = load_params(filter) != before;
            Applied {
                intents: changed.then(|| reload(filter)).into_iter().collect(),
                close: true,
            }
        }
        Action::ResetPath => {
            filter.path_filter.clear();
            Applied {
                intents: vec![reload(filter)],
                close: true,
            }
        }
        Action::Filter(FilterChoice::ResetAll) => {
            *filter = BrowseFilter::default();
            Applied {
                intents: vec![reload(filter)],
                close: true,
            }
        }
        // The dialog is opened by the caller (it owns the dialogs' state); the popover only closes.
        Action::Filter(FilterChoice::Advanced)
        | Action::NotYet
        | Action::CommandLog
        | Action::Terminal
        | Action::NewBranch
        | Action::CheckoutDialog
        | Action::StashDialog => Applied {
            intents: Vec::new(),
            close: true,
        },
    }
}

/// Draws the open popover (if any) and applies what was chosen in it.
pub fn show_open(
    ctx: &egui::Context,
    view: &ReadView<'_>,
    session: SessionId,
    anchors: &Anchors,
    popover: &mut PopoverState,
    filter: &mut BrowseFilter,
    out: &mut Vec<Intent>,
) {
    // 1. Nothing open, nothing drawn.
    let Some(which) = popover.open else {
        return;
    };
    // 2. What the popover lists, from the kernel's state.
    let current_path = view
        .session::<RepoSessionInfo>(session)
        .map(|info| info.working_dir.clone())
        .unwrap_or_default();
    let current_branch = view
        .session::<StatusState>(session)
        .and_then(|s| s.branch().map(str::to_owned));
    let keymap = view
        .slice::<HotkeyState>()
        .map(HotkeyState::keymap)
        .unwrap_or_default();
    let shortcuts = Shortcuts {
        dashboard: shortcut_text(&keymap, HotkeyCommand::ShowDashboard),
        new_branch: shortcut_text(&keymap, HotkeyCommand::NewBranch),
        checkout: shortcut_text(&keymap, HotkeyCommand::CheckoutBranch),
    };
    let (entries, anchor, width, id) = match which {
        Which::Repo => {
            let recents: Vec<String> = view
                .slice::<RecentState>()
                .map(|r| r.all().into_iter().map(|e| e.path).collect())
                .unwrap_or_default();
            let others = other_recents(&recents, &current_path);
            (
                repo_entries(&current_path, &others, &shortcuts),
                anchors.repo,
                REPO_WIDTH,
                "repo-popover",
            )
        }
        Which::Branch => {
            let mut names: Vec<String> = view
                .session::<RefsState>(session)
                .map(|r| r.branches().iter().map(|b| b.name.clone()).collect())
                .unwrap_or_default();
            names.sort();
            let entries = branch_entries(
                &names,
                current_branch.as_deref(),
                &popover.query,
                filter,
                &shortcuts,
            );
            (entries, anchors.branch, BRANCH_WIDTH, "branch-popover")
        }
        Which::More => (more_entries(anchors.level), anchors.more, MORE_WIDTH, "more-menu"),
        Which::Filter => {
            let entries = filter_entries(filter.text_kind);
            let width = crate::commit_dialog::menu_width(ctx, &entries);
            (entries, anchors.filter, width, "filter-menu")
        }
        Which::Pull => {
            let entries = crate::pull_menu::entries();
            let width = crate::commit_dialog::menu_width(ctx, &entries);
            (entries, anchors.fetch, width, "pull-menu")
        }
    };
    // 3. Draw it; the two search fields edit the popover's query and the filter's branch name.
    let before = filter.branch_filter.clone();
    let outcome = {
        let mut slots = [
            SearchSlot {
                text: &mut popover.query,
                hint: "Search branches…",
                test_id: "branch-popover-filter",
            },
            SearchSlot {
                text: &mut filter.branch_filter,
                hint: "Branch filter",
                test_id: "branch-popover-branch-filter",
            },
        ];
        popover_menu::show(ctx, id, anchor, width, &entries, &mut slots, popover.opening)
    };
    popover.opening = false;
    // 4. Typing in the branch-name field reloads the history when that scope is on.
    if filter.branch_filter != before && filter.branches == Branches::Filtered {
        out.push(Intent::Run {
            id: "revisions.load".to_owned(),
            params: load_params(filter),
            repo: Some(session.0),
        });
    }
    // 5. A chosen row acts; Escape or a press outside closes.
    let mut close = outcome.close;
    if let Some(row) = outcome.chosen {
        // A row of the Fetch drop-down is the window's to run; the popover only closes.
        popover.pull = crate::pull_menu::choice_of(&row);
        let action = action_of(&row);
        // A row of the funnel's menu that the window carries out.
        if let Action::Filter(choice) = action {
            popover.filter = Some(choice);
        }
        // "New Branch…" asks the window to open the Create branch sheet at HEAD (`createBranchDialog()` with no start point).
        if action == Action::NewBranch {
            popover.request = Some(crate::branch_dialogs::Request::Create {
                start: "HEAD".to_owned(),
            });
        }
        // "Checkout…" asks for the Checkout branch sheet, empty, on the local branches.
        if action == Action::CheckoutDialog {
            popover.request = Some(crate::branch_dialogs::Request::Checkout(
                crate::checkout_dialog::Opening {
                    branch: String::new(),
                    source: crate::checkout_dialog::Source::Local,
                },
            ));
        }
        if action == Action::Terminal {
            popover.terminal = true;
        }
        popover.press = match row.as_str() {
            "more:refresh" => Some("toolbar-refresh"),
            "more:file-explorer" => Some("toolbar-file-explorer"),
            "more:settings" => Some("toolbar-settings"),
            _ => None,
        };
        if action == Action::CommandLog {
            popover.command_log = true;
        }
        // "Stash…" asks for the Stash dialog.
        if action == Action::StashDialog {
            popover.request = Some(crate::branch_dialogs::Request::Stash);
        }
        let applied = apply(&action, session.0, current_branch.as_deref(), filter);
        out.extend(applied.intents);
        close |= applied.close;
    }
    if close {
        popover.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(entries: &[Entry]) -> Vec<String> {
        entries
            .iter()
            .map(|e| match e {
                Entry::Row(r) => r.label.clone(),
                Entry::Rule => "-".to_owned(),
                Entry::Search(n) => format!("search{n}"),
            })
            .collect()
    }

    fn shortcuts() -> Shortcuts {
        Shortcuts {
            dashboard: Some("⇧⌘D".to_owned()),
            new_branch: Some("⇧⌘B".to_owned()),
            checkout: Some("⌥⌘B".to_owned()),
        }
    }

    /// The Hotkeys page's Clear stores a binding without a key: the row then shows no shortcut at all.
    #[test]
    fn a_cleared_command_shows_no_shortcut_and_a_bound_one_does() {
        let mut keymap = gx_hotkeys_model::default_hotkeys_mac().to_vec();
        // `formatBinding`: signs on a Mac, words elsewhere.
        let bound = match crate::commit_keys::platform() {
            gx_hotkeys_model::HotkeyPlatform::Mac => "⇧⌘B",
            _ => "Ctrl+Shift+B",
        };
        assert_eq!(
            shortcut_text(&keymap, HotkeyCommand::NewBranch).as_deref(),
            Some(bound)
        );
        keymap = gx_hotkeys_model::set_hotkey_binding(
            &keymap,
            HotkeyScope::Browse,
            HotkeyCommand::NewBranch,
            gx_hotkeys_model::HotkeyBinding::new(""),
        );
        assert_eq!(shortcut_text(&keymap, HotkeyCommand::NewBranch), None);
    }

    /// Dump `010`: the open repository (checked) then a rule then "Open Dashboard…" with its shortcut.
    #[test]
    fn the_repository_popover_lists_the_open_repo_a_rule_and_the_dashboard() {
        let entries = repo_entries("/home/me/demo-repo", &[], &shortcuts());
        assert_eq!(labels(&entries), ["demo-repo", "-", "Open Dashboard…"]);
        let Entry::Row(first) = &entries[0] else {
            panic!("a row")
        };
        assert_eq!(first.lead, Lead::Check(true));
        let Entry::Row(last) = &entries[2] else {
            panic!("a row")
        };
        assert_eq!(last.shortcut.as_deref(), Some("⇧⌘D"));
    }

    /// Spec `repo-popover.tsx`: the open repository is left out of the others and at most five remain, in the given order.
    #[test]
    fn at_most_five_other_recents_follow_the_open_repository() {
        let recents: Vec<String> = ["/r/a", "/r/b", "/r/c", "/r/d", "/r/e", "/r/f", "/r/g"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let others = other_recents(&recents, "/r/c");
        assert_eq!(others, ["/r/a", "/r/b", "/r/d", "/r/e", "/r/f"]);
        let entries = repo_entries("/r/c", &others, &shortcuts());
        assert_eq!(
            labels(&entries),
            ["c", "a", "b", "d", "e", "f", "-", "Open Dashboard…"]
        );
    }

    /// Dump `011` (demo repository): search, `feature/login`, `main` (checked), rule, New Branch…, Checkout…, rule, the three
    /// scopes with "All branches" checked, rule, Show reflog, Show only first parent.
    #[test]
    fn the_branch_popover_lists_what_the_dump_shows() {
        let names = vec!["main".to_owned(), "feature/login".to_owned()];
        let mut sorted = names.clone();
        sorted.sort();
        let entries = branch_entries(&sorted, Some("main"), "", &BrowseFilter::default(), &shortcuts());
        assert_eq!(
            labels(&entries),
            [
                "search0",
                "feature/login",
                "main",
                "-",
                "New Branch…",
                "Checkout…",
                "-",
                "All branches",
                "Current branch only",
                "Filtered branches",
                "-",
                "Show reflog",
                "Show only first parent"
            ]
        );
        let checks: Vec<bool> = entries
            .iter()
            .filter_map(|e| match e {
                Entry::Row(r) => Some(r.lead == Lead::Check(true)),
                _ => None,
            })
            .collect();
        // main and All branches are checked; nothing else is.
        assert_eq!(
            checks,
            [false, true, false, false, true, false, false, false, false]
        );
    }

    /// Spec `filterNames`: the text is trimmed and matched without regard to case as a substring.
    #[test]
    fn the_search_keeps_branches_containing_the_trimmed_text() {
        let names = vec!["feature/login".to_owned(), "main".to_owned()];
        assert_eq!(filter_branches(&names, "  LOG "), [&"feature/login".to_owned()]);
        assert_eq!(filter_branches(&names, "").len(), 2);
        assert!(filter_branches(&names, "zzz").is_empty());
    }

    /// Spec `renderBranchFilterField`: the branch-name field follows the scope rows only while "Filtered branches" is on.
    #[test]
    fn the_branch_name_field_exists_only_for_the_filtered_scope() {
        let names = vec!["main".to_owned()];
        let off = branch_entries(&names, Some("main"), "", &BrowseFilter::default(), &shortcuts());
        assert!(!off.contains(&Entry::Search(1)));
        let on = branch_entries(
            &names,
            Some("main"),
            "",
            &BrowseFilter {
                branches: Branches::Filtered,
                ..BrowseFilter::default()
            },
            &shortcuts(),
        );
        assert!(on.contains(&Entry::Search(1)));
    }

    /// Dump `025` (the standard state): Stash…, Open in Terminal, Command Log. Spec `ToolbarLevel`: 1 adds Finder and Settings, 0 Refresh;
    /// at 3 nothing is folded.
    #[test]
    fn the_more_popover_lists_what_the_toolbar_has_no_room_for() {
        assert_eq!(
            labels(&more_entries(2)),
            ["Stash…", "Open in Terminal", "Command Log"]
        );
        assert_eq!(
            labels(&more_entries(1)),
            [
                "Stash…",
                crate::native_toolbar::FILE_EXPLORER,
                "Open in Terminal",
                "Command Log",
                "Settings"
            ]
        );
        assert_eq!(
            labels(&more_entries(0)),
            [
                "Stash…",
                "Refresh",
                crate::native_toolbar::FILE_EXPLORER,
                "Open in Terminal",
                "Command Log",
                "Settings"
            ]
        );
        assert!(more_entries(3).is_empty());
    }

    /// Spec: choosing another recent opens it; "Open Dashboard…" closes the session; the open repo only closes the popover.
    #[test]
    fn repository_rows_open_a_repository_or_the_dashboard() {
        let mut filter = BrowseFilter::default();
        let opened = apply(&action_of("repo:/r/a"), 4, Some("main"), &mut filter);
        assert_eq!(
            opened,
            Applied {
                intents: vec![Intent::run(
                    "workspace.open",
                    serde_json::json!({ "path": "/r/a" })
                )],
                close: true
            }
        );
        let dashboard = apply(&action_of("dashboard"), 4, Some("main"), &mut filter);
        assert_eq!(
            dashboard.intents,
            vec![Intent::run("workspace.clearCurrent", serde_json::Value::Null)]
        );
        assert_eq!(
            apply(&action_of("repo:current"), 4, None, &mut filter),
            Applied {
                intents: vec![],
                close: true
            }
        );
    }

    /// Spec `choose`: another branch is checked out; the checked-out one only closes the popover.
    #[test]
    fn choosing_a_branch_checks_it_out_unless_it_is_the_current_one() {
        let mut filter = BrowseFilter::default();
        let other = apply(&action_of("branch:feature/login"), 4, Some("main"), &mut filter);
        assert_eq!(
            other.intents,
            vec![Intent::Run {
                id: "branches.checkoutBranch".into(),
                params: serde_json::json!({ "name": "feature/login" }),
                repo: Some(4)
            }]
        );
        assert!(other.close);
        let same = apply(&action_of("branch:main"), 4, Some("main"), &mut filter);
        assert!(same.intents.is_empty() && same.close);
    }

    /// Spec `buildFilterOptionsItem`: what the field matches (the current one checked), the two resets and "Advanced filter…".
    #[test]
    fn the_funnel_menu_lists_the_kinds_two_resets_and_advanced() {
        let entries = filter_entries(TextKind::Author);
        assert!(matches!(&entries[1], Entry::Row(r) if r.lead == Lead::Check(true)));
        assert!(matches!(&entries[0], Entry::Row(r) if r.lead == Lead::Check(false)));
        assert_eq!(
            labels(&entries),
            [
                "Message",
                "Author",
                "Committer",
                "Diff contains (SLOW)",
                "-",
                "Reset path filter",
                "Reset revision filters",
                "-",
                "Advanced filter…"
            ]
        );
    }

    /// Spec: "Reset path filter" is `pathFilter: ""` and nothing else changes; the history is read again and the menu closes.
    #[test]
    fn reset_path_filter_clears_only_the_path() {
        let mut filter = BrowseFilter {
            path_filter: "src".into(),
            first_parent_only: true,
            ..BrowseFilter::default()
        };
        let applied = apply(&action_of("filter:reset-path"), 4, None, &mut filter);
        assert_eq!(filter.path_filter, "");
        assert!(filter.first_parent_only, "the other switches stay");
        assert!(applied.close);
        assert_eq!(
            applied.intents,
            vec![Intent::Run {
                id: "revisions.load".into(),
                params: load_params(&filter),
                repo: Some(4)
            }]
        );
    }

    /// Spec `resetFilters`: "Reset revision filters" is `DEFAULT_FILTER_STATE`: every switch, scope, path and advanced field is back.
    #[test]
    fn reset_revision_filters_gives_back_the_default_filter() {
        let mut filter = BrowseFilter {
            branches: Branches::Current,
            branch_filter: "x".into(),
            show_reflog: true,
            first_parent_only: true,
            path_filter: "src".into(),
            advanced: crate::browse_filter::Advanced {
                author: Some("Ann".into()),
                hide_merges: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let applied = apply(&action_of("filter:reset-all"), 4, None, &mut filter);
        assert_eq!(filter, BrowseFilter::default());
        assert!(applied.close);
        assert_eq!(applied.intents.len(), 1);
    }

    /// "Advanced filter…" only closes the menu: the window opens the dialog.
    #[test]
    fn advanced_filter_only_closes_the_menu() {
        let mut filter = BrowseFilter::default();
        let applied = apply(&action_of("filter:advanced"), 4, None, &mut filter);
        assert!(applied.close);
        assert!(applied.intents.is_empty());
        assert_eq!(filter, BrowseFilter::default());
    }

    /// Spec `setFilter`: the scope, reflog and first-parent rows change the filter, reload the history with it and leave the
    /// popover open.
    #[test]
    fn filter_rows_edit_the_filter_and_reload_the_history() {
        let mut filter = BrowseFilter::default();
        let scope = apply(&action_of("scope:current"), 4, Some("main"), &mut filter);
        assert_eq!(filter.branches, Branches::Current);
        assert!(!scope.close);
        assert_eq!(
            scope.intents,
            vec![Intent::Run {
                id: "revisions.load".into(),
                params: load_params(&filter),
                repo: Some(4)
            }]
        );
        apply(&action_of("reflog"), 4, None, &mut filter);
        assert!(filter.show_reflog);
        apply(&action_of("first-parent"), 4, None, &mut filter);
        assert!(filter.first_parent_only);
        apply(&action_of("reflog"), 4, None, &mut filter);
        assert!(!filter.show_reflog);
    }
}
