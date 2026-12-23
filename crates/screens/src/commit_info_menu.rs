//! The Commit tab's context menu (spec: `browse/commit-info/commit-info.tsx` `menuEntries`, `buildCopyText`): a right click on the tab of a
//! commit offers its info and hash for the clipboard, the two "show all" switches of the "Contained in" rows, and "Add notes…".

use egui::{Context, Pos2, Rect, Vec2};
use gx_ui_kit::widgets::popover_menu::{self, menu_origin, popover_size, Entry, Lead, Row};

/// What a row of the menu does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// The commit's author, date, hash and message as text.
    CopyInfo,
    /// The commit's hash (the original's "link" is the object id).
    CopyLink,
    /// Switch "Show all branches containing this commit" (the "Contained in" and "Remotes" rows).
    ToggleBranches,
    /// Switch "Show all tags containing this commit".
    ToggleTags,
    /// Open the Edit notes dialog.
    AddNotes,
}

/// What the menu did this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Still open.
    Open,
    /// Escape or a press outside closed it.
    Closed,
    /// A row was chosen (the menu is closed too).
    Picked(Pick),
}

/// The rows, in the original's order; `branches` and `tags` are the two check rows' states.
pub fn rows(branches: bool, tags: bool) -> Vec<Entry> {
    // Every row has the check slot (`.ui-menu-check`), empty unless the row is a check row that is on.
    let row = |id: &str, label: &str, lead: Lead| {
        Entry::Row(Row {
            id: id.to_owned(),
            test_id: format!("commit-info-menu-{id}"),
            label: label.to_owned(),
            lead,
            shortcut: None,
            enabled: true,
            tooltip: None,
        })
    };
    vec![
        row("copy-info", "Copy commit info", Lead::Check(false)),
        row("copy-link", "Copy link", Lead::Check(false)),
        Entry::Rule,
        row(
            "show-all-branches",
            "Show all branches containing this commit",
            Lead::Check(branches),
        ),
        row(
            "show-all-tags",
            "Show all tags containing this commit",
            Lead::Check(tags),
        ),
        Entry::Rule,
        row("add-notes", "Add notes…", Lead::Check(false)),
    ]
}

/// What the row `id` does.
pub fn pick_of(id: &str) -> Option<Pick> {
    match id {
        "copy-info" => Some(Pick::CopyInfo),
        "copy-link" => Some(Pick::CopyLink),
        "show-all-branches" => Some(Pick::ToggleBranches),
        "show-all-tags" => Some(Pick::ToggleTags),
        "add-notes" => Some(Pick::AddNotes),
        _ => None,
    }
}

/// The text "Copy commit info" puts on the clipboard (`buildCopyText`): the labels are padded to one column.
pub fn copy_info_text(
    author: Option<&str>,
    email: Option<&str>,
    date: &str,
    hash: &str,
    message: &str,
) -> String {
    [
        format!(
            "Author:      {} <{}>",
            author.unwrap_or_default(),
            email.unwrap_or_default()
        ),
        format!("Date:        {date}"),
        format!("Commit hash: {hash}"),
        String::new(),
        message.to_owned(),
    ]
    .join("\n")
}

/// Draws the menu with its corner at `at` (where the pointer was) and says what happened.
pub fn show(ctx: &Context, at: Pos2, branches: bool, tags: bool) -> Outcome {
    let entries = rows(branches, tags);
    let width = crate::commit_dialog::menu_width(ctx, &entries);
    // The box slides inside the window (`clampToViewport`).
    let size = popover_size(width, &entries);
    let origin = menu_origin(at, size, ctx.screen_rect().size(), None);
    let shown = popover_menu::show_placed(
        ctx,
        "commit-info-menu",
        origin,
        Rect::from_min_size(at, Vec2::ZERO),
        width,
        &entries,
        &mut [],
        false,
        egui::Order::Foreground,
    );
    match shown.chosen {
        Some(id) => pick_of(&id).map_or(Outcome::Closed, Outcome::Picked),
        None if shown.close => Outcome::Closed,
        None => Outcome::Open,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_ui_kit::widgets::popover_menu::{Entry, Lead};

    fn labels(entries: &[Entry]) -> Vec<String> {
        entries
            .iter()
            .map(|e| match e {
                Entry::Row(r) => r.label.clone(),
                _ => "-".to_owned(),
            })
            .collect()
    }

    /// Spec (`menuEntries`): "Copy commit info", "Copy link", a rule, the two "Show all … containing this commit" check rows, a rule and
    /// "Add notes…", in that order.
    #[test]
    fn the_menu_has_the_originals_seven_entries_in_order() {
        let entries = rows(false, false);
        assert_eq!(
            labels(&entries),
            [
                "Copy commit info",
                "Copy link",
                "-",
                "Show all branches containing this commit",
                "Show all tags containing this commit",
                "-",
                "Add notes…"
            ]
        );
        let ids: Vec<String> = entries
            .iter()
            .filter_map(|e| match e {
                Entry::Row(r) => Some(r.id.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            ids,
            [
                "copy-info",
                "copy-link",
                "show-all-branches",
                "show-all-tags",
                "add-notes"
            ]
        );
    }

    /// Spec (`checked: showAllBranches`, `checked: showAllTags`): the two rows show their state, the other rows have no check slot's mark.
    #[test]
    fn the_check_rows_show_what_is_on() {
        let lead_of = |entries: &[Entry], id: &str| {
            entries.iter().find_map(|e| match e {
                Entry::Row(r) if r.id == id => Some(r.lead.clone()),
                _ => None,
            })
        };
        let off = rows(false, false);
        assert_eq!(lead_of(&off, "show-all-branches"), Some(Lead::Check(false)));
        assert_eq!(lead_of(&off, "show-all-tags"), Some(Lead::Check(false)));
        let on = rows(true, false);
        assert_eq!(lead_of(&on, "show-all-branches"), Some(Lead::Check(true)));
        assert_eq!(lead_of(&on, "show-all-tags"), Some(Lead::Check(false)));
        let both = rows(true, true);
        assert_eq!(lead_of(&both, "show-all-tags"), Some(Lead::Check(true)));
    }

    /// Each row does its own thing.
    #[test]
    fn each_row_picks_its_own_action() {
        assert_eq!(pick_of("copy-info"), Some(Pick::CopyInfo));
        assert_eq!(pick_of("copy-link"), Some(Pick::CopyLink));
        assert_eq!(pick_of("show-all-branches"), Some(Pick::ToggleBranches));
        assert_eq!(pick_of("show-all-tags"), Some(Pick::ToggleTags));
        assert_eq!(pick_of("add-notes"), Some(Pick::AddNotes));
        assert_eq!(pick_of("nothing"), None);
    }

    /// Spec (`buildCopyText`): four lines, a blank one, then the message; the labels are padded so the values line up.
    #[test]
    fn the_copied_info_is_the_originals_text() {
        assert_eq!(
            copy_info_text(Some("Ann"), Some("ann@example.com"), "12/23/2026, 9:30:24 AM", "abc123", "Subject\n\nBody"),
            "Author:      Ann <ann@example.com>\nDate:        12/23/2026, 9:30:24 AM\nCommit hash: abc123\n\nSubject\n\nBody"
        );
        // A missing author or e-mail is an empty string (`?? ""`).
        assert_eq!(
            copy_info_text(None, None, "", "abc", "m"),
            "Author:       <>\nDate:        \nCommit hash: abc\n\nm"
        );
    }
}
