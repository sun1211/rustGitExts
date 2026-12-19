//! The context menus of the Commit dialog's file rows (spec `commit-dialog.tsx` `unstagedMenu`, `stagedMenu`): a right click on a file of
//! the unstaged list offers Stage, Reset changes…, Add to .gitignore and Assume unchanged; on one of the staged list, Unstage.

use gx_ui_kit::widgets::popover_menu::{Entry, Lead, Row};

/// What a row of the menu does to the selected files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextPick {
    Stage,
    /// Throw the working-tree changes away (asks first).
    Reset,
    /// Append the names to `.gitignore`.
    Ignore,
    /// `update-index --assume-unchanged`.
    Assume,
    Unstage,
}

/// The rows of list `which`'s menu (0 the unstaged list, 1 the staged one), in the original's order.
pub fn rows(which: usize) -> Vec<Entry> {
    // The glyphs the icon set has: the original's "Stage", "Unstage" and "ResetFileTo"; it has none for ignoring, and "Assume unchanged"
    // has none there either, so those two rows keep an empty slot.
    let row = |id: &str, label: &str, lead: Lead| {
        Entry::Row(Row {
            id: id.to_owned(),
            test_id: id.to_owned(),
            label: label.to_owned(),
            lead,
            shortcut: None,
            enabled: true,
            tooltip: None,
        })
    };
    if which == 1 {
        return vec![row("unstage", "Unstage", Lead::Icon("circle-minus"))];
    }
    vec![
        row("stage", "Stage", Lead::Icon("circle-plus")),
        row("reset", "Reset changes…", Lead::Icon("rotate-ccw")),
        row("ignore", "Add to .gitignore", Lead::Check(false)),
        row("assume", "Assume unchanged", Lead::Check(false)),
    ]
}

/// The row an id names.
pub fn pick_of(id: &str) -> Option<ContextPick> {
    match id {
        "stage" => Some(ContextPick::Stage),
        "reset" => Some(ContextPick::Reset),
        "ignore" => Some(ContextPick::Ignore),
        "assume" => Some(ContextPick::Assume),
        "unstage" => Some(ContextPick::Unstage),
        _ => None,
    }
}

/// The question that asks before changes are thrown away: "Discard changes to 2 files?".
pub fn reset_question(count: usize) -> String {
    format!(
        "Discard changes to {count} {}?",
        if count == 1 { "file" } else { "files" }
    )
}

/// The words under that question.
pub const RESET_MESSAGE: &str = "The changes are thrown away. This cannot be undone.";

#[cfg(test)]
mod tests {
    use super::*;

    fn rows_of(which: usize) -> Vec<(String, String, bool)> {
        rows(which)
            .into_iter()
            .filter_map(|e| match e {
                Entry::Row(r) => Some((r.id, r.label, r.enabled)),
                _ => None,
            })
            .collect()
    }

    /// Spec (`unstagedMenu`, `stagedMenu`): the unstaged list's menu is Stage, Reset changes…, Add to .gitignore, Assume unchanged; the
    /// staged list's is Unstage alone; every row is enabled.
    #[test]
    fn each_list_has_its_own_rows() {
        let row = |id: &str, label: &str| (id.to_owned(), label.to_owned(), true);
        assert_eq!(
            rows_of(0),
            [
                row("stage", "Stage"),
                row("reset", "Reset changes…"),
                row("ignore", "Add to .gitignore"),
                row("assume", "Assume unchanged"),
            ]
        );
        assert_eq!(rows_of(1), [row("unstage", "Unstage")]);
    }

    /// Spec (the row ids of the original's menus): each id is one pick; anything else is none.
    #[test]
    fn an_id_names_one_pick() {
        assert_eq!(pick_of("stage"), Some(ContextPick::Stage));
        assert_eq!(pick_of("reset"), Some(ContextPick::Reset));
        assert_eq!(pick_of("ignore"), Some(ContextPick::Ignore));
        assert_eq!(pick_of("assume"), Some(ContextPick::Assume));
        assert_eq!(pick_of("unstage"), Some(ContextPick::Unstage));
        assert_eq!(pick_of("history-0"), None);
    }

    /// Spec (`Discard changes to ${n} ${n === 1 ? "file" : "files"}?`).
    #[test]
    fn the_question_counts_the_files() {
        assert_eq!(reset_question(1), "Discard changes to 1 file?");
        assert_eq!(reset_question(3), "Discard changes to 3 files?");
    }
}
