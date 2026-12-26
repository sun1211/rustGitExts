//! The right-click menu of a file in the Diff tab (`diff-tab.tsx` `buildFileMenu`), with the entries the app can run. The list selects one file, so the menu acts on that one.

use egui::{Context, Pos2, Rect, Vec2};
use gx_ui_kit::widgets::popover_menu::{self, menu_origin, popover_size, Entry, Lead, Row};

/// Where the listed file's change lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source<'a> {
    Commit(&'a str),
    Worktree,
    Index,
    /// What changed going from the first commit to the second.
    Compare {
        from: &'a str,
        to: &'a str,
    },
}

/// What a row does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Stage,
    Unstage,
    Reset,
    QuickLook,
    CopyPath,
    Reveal,
    Open,
    Difftool,
    History,
    Blame,
    Ignore,
    Assume,
    Skip,
    StopTracking,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Open,
    Closed,
    Picked(Pick),
}

const ALL: [(Pick, &str, &str); 14] = [
    (Pick::Stage, "stage", "Stage selected"),
    (Pick::Unstage, "unstage", "Unstage selected"),
    (Pick::Reset, "reset", "Reset file(s)…"),
    (Pick::QuickLook, "quick-look", "Quick Look"),
    (Pick::CopyPath, "copy-path", "Copy path(s)"),
    (Pick::Reveal, "show-in-folder", "Show in folder"),
    (Pick::Open, "open", "Open working directory file"),
    (Pick::Difftool, "difftool", "Open in difftool"),
    (Pick::History, "history", "File history"),
    (Pick::Blame, "blame", "Blame"),
    (Pick::Ignore, "ignore", "Add file to .gitignore"),
    (Pick::Assume, "assume", "Assume unchanged"),
    (Pick::Skip, "skip", "Skip worktree"),
    (Pick::StopTracking, "stop-tracking", "Stop tracking this file"),
];

/// What of the file's change the rules look at: it removes the file, or the file is new (added or untracked).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub deleted: bool,
    pub new: bool,
}

/// The original's `hidden` rules.
fn shown(pick: Pick, source: Source<'_>, change: Change) -> bool {
    let worktree = source == Source::Worktree;
    match pick {
        Pick::Stage | Pick::Reset | Pick::Assume | Pick::Skip => worktree,
        Pick::Unstage => source == Source::Index,
        Pick::Blame | Pick::Open => !change.deleted,
        // The system's preview is a Mac's.
        Pick::QuickLook => cfg!(target_os = "macos") && !change.deleted,
        Pick::Ignore => change.new,
        Pick::StopTracking => worktree || source == Source::Index,
        Pick::CopyPath | Pick::Reveal | Pick::Difftool | Pick::History => true,
    }
}

/// The rows in the original's order, a rule between its groups.
pub fn rows(source: Source<'_>, change: Change) -> Vec<Entry> {
    let mut entries = Vec::new();
    for (pick, id, label) in ALL {
        // The groups start at Quick Look, Difftool and Ignore.
        if matches!(pick, Pick::QuickLook | Pick::Difftool | Pick::Ignore)
            && !matches!(entries.last(), None | Some(Entry::Rule))
        {
            entries.push(Entry::Rule);
        }
        if shown(pick, source, change) {
            entries.push(Entry::Row(Row {
                id: id.to_owned(),
                test_id: format!("diff-file-menu-{id}"),
                label: label.to_owned(),
                lead: Lead::Check(false),
                shortcut: None,
                enabled: true,
                tooltip: None,
            }));
        }
    }
    if matches!(entries.last(), Some(Entry::Rule)) {
        entries.pop();
    }
    entries
}

/// `buildDifftoolRequest`: a commit's own change is `<id>^!` (a root commit too), the index is compared with HEAD.
pub fn difftool_params(source: Source<'_>, path: &str) -> serde_json::Value {
    match source {
        Source::Commit(id) => serde_json::json!({ "revisions": [format!("{id}^!")], "path": path }),
        Source::Index => serde_json::json!({ "cached": true, "path": path }),
        // Unlike the original, which had no request for two commits and showed the working tree's change (owner, 2026-12-25).
        Source::Compare { from, to } => serde_json::json!({ "revisions": [from, to], "path": path }),
        Source::Worktree => serde_json::json!({ "path": path }),
    }
}

/// Draws the menu with its corner at `at` and says what happened.
pub fn show(ctx: &Context, at: Pos2, source: Source<'_>, change: Change) -> Outcome {
    let entries = rows(source, change);
    let width = crate::commit_dialog::menu_width(ctx, &entries);
    let size = popover_size(width, &entries);
    let origin = menu_origin(at, size, ctx.screen_rect().size(), None);
    let shown = popover_menu::show_placed(
        ctx,
        "diff-file-menu",
        origin,
        Rect::from_min_size(at, Vec2::ZERO),
        width,
        &entries,
        &mut [],
        false,
        egui::Order::Foreground,
    );
    match shown.chosen {
        Some(id) => ALL
            .iter()
            .find(|(_, row, _)| *row == id)
            .map_or(Outcome::Closed, |(pick, _, _)| Outcome::Picked(*pick)),
        None if shown.close => Outcome::Closed,
        None => Outcome::Open,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(source: Source<'_>, deleted: bool) -> Vec<String> {
        rows(source, Change { deleted, new: false })
            .iter()
            .map(|e| match e {
                Entry::Row(r) => r.label.clone(),
                _ => "-".to_owned(),
            })
            .collect()
    }

    // Spec `buildFileMenu`: the entries each source shows, and the difftool request.
    #[test]
    fn the_entries_follow_where_the_change_lives() {
        // Quick Look is a Mac's (`os-integration.ts`: "a no-op off macOS"): it is the first row there and absent elsewhere.
        let mut commit = labels(Source::Commit("abc"), false);
        if cfg!(target_os = "macos") {
            assert_eq!(commit.remove(0), "Quick Look");
        }
        assert_eq!(
            commit,
            [
                "Copy path(s)",
                "Show in folder",
                "Open working directory file",
                "-",
                "Open in difftool",
                "File history",
                "Blame"
            ]
        );
        assert_eq!(
            labels(Source::Worktree, true),
            [
                "Stage selected",
                "Reset file(s)…",
                "-",
                "Copy path(s)",
                "Show in folder",
                "-",
                "Open in difftool",
                "File history",
                "-",
                "Assume unchanged",
                "Skip worktree",
                "Stop tracking this file"
            ]
        );
        assert_eq!(labels(Source::Index, false)[0], "Unstage selected");
        let new = Change {
            deleted: false,
            new: true,
        };
        assert!(rows(Source::Worktree, new)
            .iter()
            .any(|e| matches!(e, Entry::Row(r) if r.id == "ignore")));
        assert_eq!(
            difftool_params(Source::Commit("abc"), "a"),
            serde_json::json!({ "revisions": ["abc^!"], "path": "a" })
        );
        assert_eq!(difftool_params(Source::Index, "a")["cached"], true);
        // Owner, 2026-12-25: two commits are compared with each other (the original showed the working tree's change).
        assert_eq!(
            difftool_params(
                Source::Compare {
                    from: "abc",
                    to: "def"
                },
                "a"
            ),
            serde_json::json!({ "revisions": ["abc", "def"], "path": "a" })
        );
    }
}
