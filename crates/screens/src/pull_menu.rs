//! The Fetch button's drop-down: what its rows list and the command each one runs (spec: the `pull` split item of
//! `browse/toolbars.tsx` and `pullWith` / `fetch*` of `browse/commands.tsx`). The drawing is the kit's `popover_menu`.

use gx_feature_refs::RefsState;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::widgets::popover_menu::{Entry, Lead, Row};

/// What a row of the drop-down does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// "Open pull dialog…": the Pull dialog opens; nothing runs yet.
    Dialog,
    Merge,
    Rebase,
    Fetch,
    FetchAll,
    FetchPruneAll,
}

/// A command the drop-down starts: the operation's label (the process sheet's title follows it), the command's id and parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct Operation {
    pub label: String,
    pub command: &'static str,
    pub params: serde_json::Value,
}

/// What the pull rows need to know about the repository: the current branch's upstream (`origin/main`) and the remotes' names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tracking {
    pub upstream: Option<String>,
    pub remotes: Vec<String>,
}

impl Tracking {
    /// Reads them from the repository's overview; nothing known yet leaves both empty.
    pub fn read(view: &ReadView<'_>, session: SessionId) -> Self {
        // 1. No refs yet, or no overview: nothing is known.
        let Some(overview) = view.session::<RefsState>(session).and_then(RefsState::overview) else {
            return Self::default();
        };
        // 2. The upstream of the checked-out branch (`state.overview.tracking.find(name === currentBranch).upstream`).
        let upstream = overview
            .tracking
            .iter()
            .find(|t| Some(&t.name) == overview.current_branch.as_ref())
            .and_then(|t| t.upstream.clone());
        Self {
            upstream,
            remotes: overview.remotes.iter().map(|r| r.name.clone()).collect(),
        }
    }
}

/// One row: its id, its test id, its label and its icon.
fn row(id: &str, test_id: &'static str, label: &str, icon: &'static str) -> Entry {
    Entry::Row(Row {
        id: id.to_owned(),
        test_id: test_id.to_owned(),
        label: label.to_owned(),
        lead: Lead::Icon(icon),
        shortcut: None,
        enabled: true,
        tooltip: None,
    })
}

/// The rows, top to bottom (the mnemonic `&` of the original's labels is not drawn in the mac skin).
pub fn entries() -> Vec<Entry> {
    vec![
        row(
            "pull:dialog",
            "pull-menu-dialog",
            "Open pull dialog…",
            "pull-fetch",
        ),
        Entry::Rule,
        row("pull:merge", "pull-menu-merge", "Pull - merge", "pull-merge"),
        row("pull:rebase", "pull-menu-rebase", "Pull - rebase", "pull-rebase"),
        row("pull:fetch", "pull-menu-fetch", "Fetch", "pull-fetch"),
        row(
            "pull:fetch-all",
            "pull-menu-fetch-all",
            "Fetch all",
            "pull-fetch-all",
        ),
        row(
            "pull:fetch-prune",
            "pull-menu-fetch-prune",
            "Fetch and prune all",
            "pull-fetch-prune-all",
        ),
    ]
}

/// The row with this id (as [`entries`] gives it), when it is one of ours.
pub fn choice_of(row_id: &str) -> Option<Choice> {
    match row_id {
        "pull:dialog" => Some(Choice::Dialog),
        "pull:merge" => Some(Choice::Merge),
        "pull:rebase" => Some(Choice::Rebase),
        "pull:fetch" => Some(Choice::Fetch),
        "pull:fetch-all" => Some(Choice::FetchAll),
        "pull:fetch-prune" => Some(Choice::FetchPruneAll),
        _ => None,
    }
}

/// The command a row starts, or `None` for the one that only opens the dialog.
pub fn operation(choice: Choice, tracking: &Tracking) -> Option<Operation> {
    let fetch = |label: &str, params: serde_json::Value| Operation {
        label: label.to_owned(),
        command: "remote.fetch",
        params,
    };
    match choice {
        Choice::Dialog => None,
        Choice::Merge => Some(pull("merge", tracking)),
        Choice::Rebase => Some(pull("rebase", tracking)),
        Choice::Fetch => Some(fetch("Fetch", serde_json::json!({}))),
        Choice::FetchAll => Some(fetch("Fetch all", serde_json::json!({ "all": true }))),
        Choice::FetchPruneAll => Some(fetch(
            "Fetch and prune all",
            serde_json::json!({ "all": true, "prune": true }),
        )),
    }
}

/// `pullWith(strategy)`: the upstream's remote and branch, else the first remote, else `origin`.
fn pull(strategy: &str, tracking: &Tracking) -> Operation {
    // 1. The remote is what comes before the first slash of the upstream; the branch is what follows it (the whole text when it has
    //    no slash, as `slice(indexOf("/") + 1)` gives).
    let remote = tracking
        .upstream
        .as_deref()
        .and_then(|u| u.split('/').next())
        .map(str::to_owned)
        .or_else(|| tracking.remotes.first().cloned())
        .unwrap_or_else(|| "origin".to_owned());
    let branch = tracking
        .upstream
        .as_deref()
        .map(|u| u.split_once('/').map_or(u, |(_, rest)| rest));
    // 2. The branch is left out when there is no upstream.
    let mut params = serde_json::json!({ "remote": remote, "strategy": strategy });
    if let Some(branch) = branch {
        params["branch"] = serde_json::Value::String(branch.to_owned());
    }
    Operation {
        label: format!("Pull {remote}"),
        command: "remote.pull",
        params,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn labels() -> Vec<String> {
        entries()
            .iter()
            .map(|e| match e {
                Entry::Row(r) => r.label.clone(),
                Entry::Rule => "-".to_owned(),
                Entry::Search(_) => "search".to_owned(),
            })
            .collect()
    }

    fn tracking(upstream: Option<&str>, remotes: &[&str]) -> Tracking {
        Tracking {
            upstream: upstream.map(str::to_owned),
            remotes: remotes.iter().map(|r| (*r).to_owned()).collect(),
        }
    }

    /// Spec (`toolbars.tsx` menu): the dialog, a rule, then Pull - merge, Pull - rebase, Fetch, Fetch all, Fetch and prune all.
    #[test]
    fn the_rows_are_the_originals_in_its_order() {
        assert_eq!(
            labels(),
            [
                "Open pull dialog…",
                "-",
                "Pull - merge",
                "Pull - rebase",
                "Fetch",
                "Fetch all",
                "Fetch and prune all"
            ]
        );
    }

    /// Spec: the icons are PullFetch, PullMerge, PullRebase, PullFetch, PullFetchAll, PullFetchPruneAll.
    #[test]
    fn each_row_has_the_originals_icon() {
        let icons: Vec<&str> = entries()
            .iter()
            .filter_map(|e| match e {
                Entry::Row(Row {
                    lead: Lead::Icon(icon),
                    ..
                }) => Some(*icon),
                _ => None,
            })
            .collect();
        assert_eq!(
            icons,
            [
                "pull-fetch",
                "pull-merge",
                "pull-rebase",
                "pull-fetch",
                "pull-fetch-all",
                "pull-fetch-prune-all"
            ]
        );
    }

    /// Every row's id leads back to its own choice, and an id of another popover leads to none.
    #[test]
    fn a_row_id_leads_to_its_choice() {
        let ids: Vec<Choice> = entries()
            .iter()
            .filter_map(|e| match e {
                Entry::Row(r) => choice_of(&r.id),
                _ => None,
            })
            .collect();
        assert_eq!(
            ids,
            [
                Choice::Dialog,
                Choice::Merge,
                Choice::Rebase,
                Choice::Fetch,
                Choice::FetchAll,
                Choice::FetchPruneAll
            ]
        );
        assert_eq!(choice_of("more:stash"), None);
    }

    /// Spec (`pullWith`): the remote is the upstream's first segment and the branch is what follows the first slash; the label is
    /// `Pull <remote>`.
    #[test]
    fn pull_merge_goes_to_the_upstream() {
        let op = operation(
            Choice::Merge,
            &tracking(Some("origin/main"), &["origin", "backup"]),
        )
        .unwrap();
        assert_eq!(op.label, "Pull origin");
        assert_eq!(op.command, "remote.pull");
        assert_eq!(
            op.params,
            json!({"remote": "origin", "branch": "main", "strategy": "merge"})
        );
    }

    /// A branch name with a slash keeps it: only the first slash separates the remote.
    #[test]
    fn the_branch_keeps_its_own_slashes() {
        let op = operation(
            Choice::Rebase,
            &tracking(Some("backup/feature/login"), &["origin", "backup"]),
        )
        .unwrap();
        assert_eq!(op.label, "Pull backup");
        assert_eq!(
            op.params,
            json!({"remote": "backup", "branch": "feature/login", "strategy": "rebase"})
        );
    }

    /// Spec: with no upstream the remote is the first remote and no branch is named.
    #[test]
    fn without_an_upstream_the_first_remote_is_pulled() {
        let op = operation(Choice::Merge, &tracking(None, &["backup", "origin"])).unwrap();
        assert_eq!(op.label, "Pull backup");
        assert_eq!(op.params, json!({"remote": "backup", "strategy": "merge"}));
    }

    /// Spec: with no remote either, `origin`.
    #[test]
    fn without_any_remote_it_is_origin() {
        let op = operation(Choice::Merge, &tracking(None, &[])).unwrap();
        assert_eq!(op.label, "Pull origin");
        assert_eq!(op.params, json!({"remote": "origin", "strategy": "merge"}));
    }

    /// Spec (`commands.tsx`): Fetch, Fetch all and Fetch and prune all are `remote.fetch` with their own labels and options.
    #[test]
    fn the_fetch_rows_run_a_fetch() {
        let t = tracking(Some("origin/main"), &["origin"]);
        let fetch = operation(Choice::Fetch, &t).unwrap();
        assert_eq!((fetch.label.as_str(), fetch.command), ("Fetch", "remote.fetch"));
        assert_eq!(fetch.params, json!({}));
        let all = operation(Choice::FetchAll, &t).unwrap();
        assert_eq!((all.label.as_str(), all.command), ("Fetch all", "remote.fetch"));
        assert_eq!(all.params, json!({"all": true}));
        let prune = operation(Choice::FetchPruneAll, &t).unwrap();
        assert_eq!(
            (prune.label.as_str(), prune.command),
            ("Fetch and prune all", "remote.fetch")
        );
        assert_eq!(prune.params, json!({"all": true, "prune": true}));
    }

    /// The dialog row starts no command.
    #[test]
    fn the_dialog_row_runs_nothing() {
        assert_eq!(operation(Choice::Dialog, &Tracking::default()), None);
    }
}
