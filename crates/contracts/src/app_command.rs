//! The 96 app command ids (Contract). Menus, hotkeys and test steps use them, so they never change.
//! Ported: $SRC packages/core/src/domain/app-command.ts

/// Stable ids for every action reachable from a menu entry or a hotkey. Naming: `<area>.<verb>`.
pub const APP_COMMAND_IDS: &[&str] = &[
    // application
    "app.about",
    "app.checkUpdates",
    "app.settings",
    "app.quit",
    "app.commandLog",
    "app.changelog",
    "app.shortcuts",
    "window.dashboard",
    // repository lifecycle
    "repo.create",
    "repo.open",
    "repo.openRecent",
    "repo.openFavorite",
    "repo.clearRecent",
    "repo.clone",
    "repo.close",
    // repository
    "repo.refresh",
    "repo.remotes",
    "repo.submodules",
    "repo.submodulesUpdateAll",
    "repo.submodulesSyncAll",
    "repo.worktrees",
    "repo.sparse",
    "repo.editFile",
    "repo.gc",
    "repo.verify",
    "repo.deleteIndexLock",
    "repo.reveal",
    "repo.openTerminal",
    "repo.settings",
    // edit / list
    "list.find",
    "list.focusFilter",
    "commit.copy",
    // view
    "view.branches",
    "view.toggleReflog",
    "view.toggleFirstParent",
    "view.column",
    "view.toggleLeftPanel",
    "view.toggleLowerPane",
    "view.infoPosition",
    // changes
    "changes.commit",
    "changes.undoLastCommit",
    "changes.reset",
    "changes.clean",
    "changes.addFiles",
    "changes.resolveConflicts",
    "stash.save",
    "stash.saveStaged",
    "stash.pop",
    "stash.apply",
    "stash.manage",
    "patch.format",
    "patch.apply",
    "patch.view",
    // branch
    "branch.create",
    "branch.checkout",
    "branch.delete",
    "branch.merge",
    "branch.rebase",
    "branch.cherryPick",
    "branch.revert",
    "branch.checkoutRevision",
    "branch.archive",
    "tag.create",
    "tag.delete",
    "op.resolve",
    "op.continue",
    "op.skip",
    "op.abort",
    // remote
    "remote.fetch",
    "remote.fetchAll",
    "remote.fetchPruneAll",
    "remote.pull",
    "remote.pullMerge",
    "remote.pullRebase",
    "remote.push",
    // history
    "history.goHead",
    "history.goCommit",
    "history.goParent",
    "history.goChild",
    "history.goMergeBase",
    "history.compareSelected",
    "history.compareCurrent",
    "history.compareWorkingDir",
    "history.compareBranch",
    "history.fileHistory",
    "history.blame",
    "history.grep",
    "history.reflog",
    "history.filterDialog",
    "history.resetFilters",
    "bisect.dialog",
    "bisect.start",
    "bisect.good",
    "bisect.bad",
    "bisect.skip",
    "bisect.stop",
];

/// One app command: an id plus simple scalar arguments (Ported: `AppCommand`, `AppCommandArg`).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AppCommand {
    /// One of [`APP_COMMAND_IDS`].
    pub id: String,
    /// Scalars only, so a command survives crossing a thread or process boundary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<Vec<AppCommandArg>>,
}

/// A scalar command argument: string, number or boolean.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum AppCommandArg {
    Bool(bool),
    Number(f64),
    Text(String),
}

/// True when `value` is a known command id (never trust ids from outside).
pub fn is_app_command_id(value: &str) -> bool {
    // 1. Linear scan: the list has 96 entries and this is not a hot path.
    APP_COMMAND_IDS.contains(&value)
}

/// Validates an untrusted JSON payload into an [`AppCommand`], or `None` when malformed.
/// Ported: `toAppCommand`.
pub fn to_app_command(value: &serde_json::Value) -> Option<AppCommand> {
    // 1. Must be an object with a known string id.
    let obj = value.as_object()?;
    let id = obj.get("id")?.as_str()?;
    if !is_app_command_id(id) {
        return None;
    }
    // 2. No args key: a command without arguments.
    let Some(raw_args) = obj.get("args") else {
        return Some(AppCommand {
            id: id.to_string(),
            args: None,
        });
    };
    // 3. args must be an array whose every element is a string, number or boolean.
    let list = raw_args.as_array()?;
    let mut args = Vec::with_capacity(list.len());
    for item in list {
        let arg = match item {
            serde_json::Value::String(s) => AppCommandArg::Text(s.clone()),
            serde_json::Value::Bool(b) => AppCommandArg::Bool(*b),
            serde_json::Value::Number(n) => AppCommandArg::Number(n.as_f64()?),
            _ => return None,
        };
        args.push(arg);
    }
    Some(AppCommand {
        id: id.to_string(),
        args: Some(args),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // Ported: $SRC test/domain/app-command.test.ts "has unique ids"
    #[test]
    fn has_unique_ids() {
        let mut sorted: Vec<_> = APP_COMMAND_IDS.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), APP_COMMAND_IDS.len());
    }

    // P1-01 done-when: the list has exactly 96 ids.
    #[test]
    fn has_96_ids() {
        assert_eq!(APP_COMMAND_IDS.len(), 96);
    }

    // Ported: "recognizes known ids only"
    #[test]
    fn recognizes_known_ids_only() {
        assert!(is_app_command_id("repo.refresh"));
        assert!(!is_app_command_id("rm -rf"));
        assert!(!is_app_command_id(""));
    }

    // Ported: "validates untrusted payloads"
    #[test]
    fn validates_untrusted_payloads() {
        let with_args = to_app_command(&json!({"id": "repo.openRecent", "args": ["/tmp/x"]}));
        assert_eq!(
            with_args,
            Some(AppCommand {
                id: "repo.openRecent".into(),
                args: Some(vec![AppCommandArg::Text("/tmp/x".into())])
            })
        );
        assert_eq!(
            to_app_command(&json!({"id": "repo.refresh"})),
            Some(AppCommand {
                id: "repo.refresh".into(),
                args: None
            })
        );
        assert_eq!(to_app_command(&json!({"id": "nope"})), None);
        assert_eq!(to_app_command(&json!({"id": "repo.refresh", "args": [{}]})), None);
        assert_eq!(to_app_command(&serde_json::Value::Null), None);
        assert_eq!(to_app_command(&json!({"id": "repo.refresh", "args": "x"})), None);
    }

    // Edge: mixed scalar args and a non-string id.
    #[test]
    fn accepts_mixed_scalars_and_rejects_non_string_id() {
        let ok = to_app_command(&json!({"id": "view.column", "args": ["a", 2, true]}));
        assert!(ok.is_some());
        assert_eq!(to_app_command(&json!({"id": 5})), None);
    }
}
