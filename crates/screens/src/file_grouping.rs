//! How a changed-files list is grouped, and the "Group files" menu that picks it (spec `file-status-list.tsx`: `FileGroupMode`,
//! `groupMenu`, `usePersistedState("<list>.groupBy", "path-tree")` and `("<list>.dense", true)`).

use gx_ui_kit::widgets::popover_menu::{Entry, Lead, Row};
use serde_json::Value;

/// The id of the "Dense tree" row.
const DENSE_ID: &str = "dense";

/// The six ways to group (`FileGroupMode`); the extension and status ones are the same list whether "tree" or "flat".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupMode {
    PathTree,
    PathFlat,
    ExtensionTree,
    ExtensionFlat,
    StatusTree,
    StatusFlat,
}

impl GroupMode {
    /// The menu's order.
    pub const ALL: [GroupMode; 6] = [
        GroupMode::PathTree,
        GroupMode::PathFlat,
        GroupMode::ExtensionTree,
        GroupMode::ExtensionFlat,
        GroupMode::StatusTree,
        GroupMode::StatusFlat,
    ];

    /// The id the original stores and its menu rows carry.
    pub fn id(self) -> &'static str {
        match self {
            GroupMode::PathTree => "path-tree",
            GroupMode::PathFlat => "path-flat",
            GroupMode::ExtensionTree => "extension-tree",
            GroupMode::ExtensionFlat => "extension-flat",
            GroupMode::StatusTree => "status-tree",
            GroupMode::StatusFlat => "status-flat",
        }
    }

    /// The mode an id names.
    pub fn from_id(id: &str) -> Option<GroupMode> {
        GroupMode::ALL.into_iter().find(|mode| mode.id() == id)
    }

    /// The menu row's text.
    pub fn label(self) -> &'static str {
        match self {
            GroupMode::PathTree => "Group by file path – tree",
            GroupMode::PathFlat => "Group by file path – flat",
            GroupMode::ExtensionTree => "Group by file extension – tree",
            GroupMode::ExtensionFlat => "Group by file extension – flat",
            GroupMode::StatusTree => "Group by file status – tree",
            GroupMode::StatusFlat => "Group by file status – flat",
        }
    }
}

/// A list's grouping: the mode and whether a chain of single-child folders is one row ("Dense tree").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grouping {
    pub mode: GroupMode,
    pub dense: bool,
}

impl Default for Grouping {
    fn default() -> Self {
        Grouping {
            mode: GroupMode::PathTree,
            dense: true,
        }
    }
}

/// What a row of the menu changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Mode(GroupMode),
    Dense(bool),
}

impl Grouping {
    /// The stored choice (`<list>.groupBy`, `<list>.dense`); anything that is not what was stored is the default.
    pub fn from_prefs(mode: Option<&Value>, dense: Option<&Value>) -> Grouping {
        let default = Grouping::default();
        Grouping {
            mode: mode
                .and_then(Value::as_str)
                .and_then(GroupMode::from_id)
                .unwrap_or(default.mode),
            dense: dense.and_then(Value::as_bool).unwrap_or(default.dense),
        }
    }

    /// What the menu row `id` changes: a grouping row selects it, "Dense tree" flips; `None` for any other id.
    pub fn choose(&self, id: &str) -> Option<Change> {
        // "Dense tree" flips what it is now; a grouping row selects its mode.
        if id == DENSE_ID {
            return Some(Change::Dense(!self.dense));
        }
        GroupMode::from_id(id).map(Change::Mode)
    }
}

/// The preference keys of a list (`<persistKey>.groupBy`, `<persistKey>.dense`).
pub fn mode_key(list: &str) -> String {
    format!("{list}.groupBy")
}

/// See [`mode_key`].
pub fn dense_key(list: &str) -> String {
    format!("{list}.dense")
}

/// The key and value `uiPrefs.set` stores for a change in `list`.
pub fn pref_of(list: &str, change: Change) -> (String, Value) {
    match change {
        Change::Mode(mode) => (mode_key(list), Value::String(mode.id().to_owned())),
        Change::Dense(dense) => (dense_key(list), Value::Bool(dense)),
    }
}

/// The menu: the six groupings (the chosen one checked), a rule and "Dense tree" (checked while on).
pub fn menu_rows(grouping: &Grouping) -> Vec<Entry> {
    // 1. The six groupings, the chosen one checked.
    let mut entries: Vec<Entry> = GroupMode::ALL
        .into_iter()
        .map(|mode| {
            Entry::Row(Row {
                id: mode.id().to_owned(),
                test_id: mode.id().to_owned(),
                label: mode.label().to_owned(),
                lead: Lead::Check(grouping.mode == mode),
                shortcut: None,
                enabled: true,
                tooltip: None,
            })
        })
        .collect();
    // 2. A rule, then "Dense tree" with its own check.
    entries.push(Entry::Rule);
    entries.push(Entry::Row(Row {
        id: DENSE_ID.to_owned(),
        test_id: DENSE_ID.to_owned(),
        label: "Dense tree".to_owned(),
        lead: Lead::Check(grouping.dense),
        shortcut: None,
        enabled: true,
        tooltip: None,
    }));
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rows(entries: &[Entry]) -> Vec<(&str, &str, bool)> {
        entries
            .iter()
            .filter_map(|e| match e {
                Entry::Row(r) => Some((
                    r.id.as_str(),
                    r.label.as_str(),
                    matches!(r.lead, Lead::Check(true)),
                )),
                _ => None,
            })
            .collect()
    }

    /// Spec (`groupMenu`, original e2e `lower-pane.test.ts`): the menu's ids are `path-tree`, `path-flat`, `extension-tree`,
    /// `extension-flat`, `status-tree`, `status-flat`, then `dense` after a rule; exactly one grouping is checked and Dense tree is
    /// checked by default.
    #[test]
    fn the_menu_has_six_groupings_a_rule_and_dense_tree() {
        let entries = menu_rows(&Grouping::default());
        assert_eq!(
            rows(&entries),
            [
                ("path-tree", "Group by file path – tree", true),
                ("path-flat", "Group by file path – flat", false),
                ("extension-tree", "Group by file extension – tree", false),
                ("extension-flat", "Group by file extension – flat", false),
                ("status-tree", "Group by file status – tree", false),
                ("status-flat", "Group by file status – flat", false),
                ("dense", "Dense tree", true),
            ]
        );
        assert_eq!(entries.len(), 8, "six rows, a rule, one more row");
        assert!(matches!(entries[6], Entry::Rule));
        // Another mode and Dense off move the checks.
        let other = menu_rows(&Grouping {
            mode: GroupMode::StatusFlat,
            dense: false,
        });
        let checked: Vec<&str> = rows(&other).into_iter().filter(|r| r.2).map(|r| r.0).collect();
        assert_eq!(checked, ["status-flat"]);
    }

    /// Spec (`usePersistedState`): a stored mode and flag are used; a missing or junk value is the default (path tree, dense).
    #[test]
    fn a_stored_choice_is_read_and_anything_else_is_the_default() {
        let got = Grouping::from_prefs(Some(&json!("extension-flat")), Some(&json!(false)));
        assert_eq!(
            got,
            Grouping {
                mode: GroupMode::ExtensionFlat,
                dense: false
            }
        );
        assert_eq!(Grouping::from_prefs(None, None), Grouping::default());
        for junk in [json!("sideways"), json!(3), json!(null), json!(["path-flat"])] {
            assert_eq!(
                Grouping::from_prefs(Some(&junk), Some(&junk)),
                Grouping::default()
            );
        }
    }

    /// A row selects its grouping, "Dense tree" flips the flag, anything else is nothing.
    #[test]
    fn a_row_says_what_it_changes() {
        let g = Grouping::default();
        assert_eq!(
            g.choose("extension-flat"),
            Some(Change::Mode(GroupMode::ExtensionFlat))
        );
        assert_eq!(g.choose("dense"), Some(Change::Dense(false)));
        let off = Grouping { dense: false, ..g };
        assert_eq!(off.choose("dense"), Some(Change::Dense(true)));
        assert_eq!(g.choose("history-0"), None);
        for mode in GroupMode::ALL {
            assert_eq!(GroupMode::from_id(mode.id()), Some(mode));
        }
    }

    /// What is stored: the original's key names and plain JSON values.
    #[test]
    fn a_change_is_stored_under_the_lists_own_keys() {
        assert_eq!(
            pref_of("commit.unstaged", Change::Mode(GroupMode::StatusTree)),
            ("commit.unstaged.groupBy".to_owned(), json!("status-tree"))
        );
        assert_eq!(
            pref_of("commit.staged", Change::Dense(false)),
            ("commit.staged.dense".to_owned(), json!(false))
        );
    }
}
