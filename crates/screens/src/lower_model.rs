//! What the lower pane shows, as plain data (spec: `browse-window.tsx` tabs, `commit-info.tsx`, `format.ts`).

use chrono::{DateTime, FixedOffset, Local, TimeZone};
use gx_git_model::GitRevision;
use std::borrow::Borrow;

use crate::grid_model::short_id;

/// The lower pane's tabs, in the order the strip shows them (`browse-window.tsx`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LowerTab {
    #[default]
    Commit,
    Diff,
    FileTree,
}

impl LowerTab {
    pub const ALL: [LowerTab; 3] = [LowerTab::Commit, LowerTab::Diff, LowerTab::FileTree];

    /// The tab button's test id (`tab-commit`, `tab-diff`, `tab-tree`).
    pub fn test_id(self) -> &'static str {
        match self {
            LowerTab::Commit => "tab-commit",
            LowerTab::Diff => "tab-diff",
            LowerTab::FileTree => "tab-tree",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            LowerTab::Commit => "Commit",
            LowerTab::Diff => "Diff",
            LowerTab::FileTree => "File tree",
        }
    }

    /// The glyph in front of the title (the original's `CommitSummary`, `Diff`, `FileTree`).
    pub fn icon(self) -> &'static str {
        match self {
            LowerTab::Commit => "check",
            LowerTab::Diff => "diff",
            LowerTab::FileTree => "file-tree",
        }
    }
}

/// `formatFullDate`: `toLocaleString()` in en-US ("3/1/2025, 10:00:00 AM") of unix seconds shown in the zone `offset_seconds`
/// east of UTC. 0 means "not set" and shows nothing.
pub fn format_full_date(unix_seconds: i64, offset_seconds: i32) -> String {
    // 1. An unset time, or one chrono cannot represent, shows nothing.
    if unix_seconds == 0 {
        return String::new();
    }
    let (Some(zone), Some(utc)) = (
        FixedOffset::east_opt(offset_seconds),
        DateTime::from_timestamp(unix_seconds, 0),
    ) else {
        return String::new();
    };
    // 2. Month, day and hour without padding, a twelve-hour clock.
    utc.with_timezone(&zone)
        .format("%-m/%-d/%Y, %-I:%M:%S %p")
        .to_string()
}

/// This machine's zone at `unix_seconds`, in seconds east of UTC (0 when it cannot tell).
pub fn local_offset_seconds(unix_seconds: i64) -> i32 {
    Local
        .timestamp_opt(unix_seconds, 0)
        .single()
        .map_or(0, |time| time.offset().local_minus_utc())
}

/// The loaded commits whose parent is `object_id` (`findChildren`): the history lists children before parents, so the scan
/// stops at the commit itself.
pub fn children_of(rows: &[impl Borrow<GitRevision>], object_id: &str) -> Vec<String> {
    let mut children = Vec::new();
    for revision in rows {
        let revision = revision.borrow();
        // 1. Stop at the commit itself; everything after it is older.
        if revision.object_id.as_str() == object_id {
            break;
        }
        // 2. A commit that names it as a parent is a child.
        let is_child = revision
            .parent_ids
            .as_ref()
            .is_some_and(|parents| parents.iter().any(|p| p.as_str() == object_id));
        if is_child {
            children.push(revision.object_id.as_str().to_owned());
        }
    }
    children
}

/// How many hash characters the hash chip shows (`CHIP_HASH_LENGTH`).
pub const CHIP_HASH_LENGTH: usize = 11;
/// How many characters a parent or child chip shows (`shortId`).
pub const LINK_CHIP_LENGTH: usize = 8;

/// The header's lines (`renderMacHeader`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub author: String,
    pub email: Option<String>,
    /// "authored" when the committer or the commit time differs, else "committed".
    pub caption: &'static str,
    pub when: String,
    /// "Name <email>" of the committer, only when it differs from the author.
    pub committer: Option<String>,
    pub committer_when: String,
    pub hash: String,
    pub parents: Vec<String>,
    pub children: Vec<String>,
}

/// The header of `revision` with its children, shown in the zone `offset_seconds`.
pub fn header(revision: &GitRevision, children: &[String], offset_seconds: i32) -> Header {
    // 1. The committer is spelled out only when it, or the time, differs from the author's.
    let differs =
        revision.committer != revision.author || revision.commit_unix_time != revision.author_unix_time;
    Header {
        author: revision.author.as_deref().unwrap_or("?").to_owned(),
        email: revision.author_email.as_deref().map(str::to_owned),
        caption: if differs { "authored" } else { "committed" },
        when: format_full_date(revision.author_unix_time, offset_seconds),
        committer: differs.then(|| {
            let name = revision.committer.as_deref().unwrap_or_default();
            // Its address follows the name, when the commit has one (`renderEmail`).
            match revision.committer_email.as_deref().filter(|e| !e.is_empty()) {
                Some(email) => format!("{name} <{email}>"),
                None => name.to_owned(),
            }
        }),
        committer_when: format_full_date(revision.commit_unix_time, offset_seconds),
        hash: short_id(revision.object_id.as_str(), CHIP_HASH_LENGTH),
        parents: revision
            .parent_ids
            .iter()
            .flatten()
            .map(|id| short_id(id.as_str(), LINK_CHIP_LENGTH))
            .collect(),
        children: children.iter().map(|id| short_id(id, LINK_CHIP_LENGTH)).collect(),
    }
}

/// The message to show: the row's own body, unless the list only carried a preview of it; then the commit's loaded body.
pub fn full_message(revision: &GitRevision, loaded: Option<&GitRevision>) -> String {
    // 1. A preview gives way to the loaded body when it arrived.
    if revision.is_body_truncated {
        return loaded
            .and_then(|l| l.body.clone())
            .or_else(|| revision.body.clone())
            .unwrap_or_else(|| revision.subject.clone());
    }
    revision.body.clone().unwrap_or_else(|| revision.subject.clone())
}

/// The whole message of `revision` when it is known: the row's own body unless the list only carried a preview of it; then the body of
/// `details` when they are this commit's. `None` while only the preview is known (the original reads it on demand, `loadFullMessage`).
pub fn known_full_message(
    revision: &GitRevision,
    details: Option<&gx_feature_refs::CommitDetails>,
) -> Option<String> {
    // 1. A message that was not cut is complete.
    if !revision.is_body_truncated {
        return Some(revision.body.clone().unwrap_or_else(|| revision.subject.clone()));
    }
    // 2. A cut one needs the loaded details of this very commit.
    details
        .filter(|d| d.object_id == revision.object_id.as_str())
        .and_then(|d| d.revision.as_ref())
        .and_then(|loaded| loaded.body.clone())
}

/// The subject (first line) and the body (the rest, leading blank lines dropped) of a message.
pub fn message_parts(message: &str) -> (String, String) {
    match message.split_once('\n') {
        None => (message.to_owned(), String::new()),
        Some((subject, rest)) => (subject.to_owned(), rest.trim_start_matches('\n').to_owned()),
    }
}

/// The text of the working-tree and index rows (`UncommittedInfo`): the title and the sentence under it.
pub fn uncommitted_text(staged: bool, count: usize) -> (String, String) {
    let title = if staged {
        "Commit index (staged changes)"
    } else {
        "Current working directory (unstaged changes)"
    };
    let noun = if count == 1 { "file" } else { "files" };
    (
        title.to_owned(),
        format!("{count} changed {noun}. Use the Diff tab to review them, or the Commit button to commit."),
    )
}

/// How many names a "Contained in", "Remotes" or "Tags" row lists before "[Show all]" (`MAX_LISTED`).
pub const MAX_LISTED: usize = 10;

/// How many of `total` names the row lists: all of them once "show all" is on, else at most [`MAX_LISTED`] (`renderMacPillRow`).
pub fn listed(total: usize, show_all: bool) -> usize {
    if show_all {
        total
    } else {
        total.min(MAX_LISTED)
    }
}

/// Whether the row has the "[Show all]" link: something was cut and "show all" is not on yet (`renderShowAll`).
pub fn show_all_link(total: usize, show_all: bool) -> bool {
    !show_all && total > MAX_LISTED
}

/// The commit's `git notes` text, when it has some (`renderNotes`): nothing before the details loaded, nothing for an empty note.
pub fn notes_of(loaded: Option<&GitRevision>) -> Option<&str> {
    loaded
        .and_then(|revision| revision.notes.as_deref())
        .filter(|notes| !notes.is_empty())
}

/// Where a wrapping row puts its items.
#[derive(Clone, Debug, PartialEq)]
pub struct Flow {
    /// Per item: the line (0 first) and the x from the row's left edge.
    pub items: Vec<(usize, f32)>,
    /// How many lines the row has.
    pub lines: usize,
}

/// A flex row with `flex-wrap: wrap` and `gap`: the items of `widths` go left to right; one that would pass `room` starts the next
/// line at the left edge (unless it is first on its line: then it stays, however wide it is).
pub fn flow(widths: &[f32], room: f32, gap: f32) -> Flow {
    let mut items = Vec::with_capacity(widths.len());
    let mut line = 0;
    let mut x = 0.0_f32;
    for width in widths {
        // 1. Not the first item of its line and it would pass the right edge: wrap.
        if x > 0.0 && x + width > room {
            line += 1;
            x = 0.0;
        }
        items.push((line, x));
        x += width + gap;
    }
    Flow {
        items,
        lines: if widths.is_empty() { 0 } else { line + 1 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_git_model::GitRevision;
    use serde_json::json;

    fn revision(
        id: char,
        parents: &[char],
        author: &str,
        committer: &str,
        authored: i64,
        committed: i64,
    ) -> GitRevision {
        let full = |c: char| c.to_string().repeat(40);
        serde_json::from_value(json!({
            "objectId": full(id),
            "refs": [],
            "parentIds": parents.iter().map(|p| full(*p)).collect::<Vec<_>>(),
            "treeId": null,
            "author": author,
            "authorEmail": "dev@example.com",
            "authorUnixTime": authored,
            "committer": committer,
            "committerEmail": "dev@example.com",
            "commitUnixTime": committed,
            "subject": "Fix login redirect",
            "body": null,
            "hasMultiLineMessage": false,
            "notes": null,
            "isAutostash": false,
            "reflogSelector": null
        }))
        .unwrap()
    }

    // Spec `formatFullDate` = `toLocaleString()` in en-US: "3/1/2025, 10:00:00 AM". The reference picture shows exactly this for
    // 2025-03-01T10:00:00 in the capture's zone; 1740798000 is that instant in UTC+7 (03:00:00 UTC).
    #[test]
    fn a_full_date_is_month_day_year_with_a_twelve_hour_clock() {
        assert_eq!(format_full_date(1_740_798_000, 7 * 3600), "3/1/2025, 10:00:00 AM");
        assert_eq!(format_full_date(1_740_798_000, 0), "3/1/2025, 3:00:00 AM");
        // Noon, midnight and the last second of the day are the clock's special cases.
        assert_eq!(format_full_date(1_740_830_400, 0), "3/1/2025, 12:00:00 PM");
        assert_eq!(format_full_date(1_740_787_200, 0), "3/1/2025, 12:00:00 AM");
        assert_eq!(
            format_full_date(1_740_787_200 + 86_399, 0),
            "3/1/2025, 11:59:59 PM"
        );
        // The zone can move the date.
        assert_eq!(
            format_full_date(1_740_787_200, -5 * 3600),
            "2/28/2025, 7:00:00 PM"
        );
    }

    // Spec `formatFullDate`: 0 means "not set" and shows nothing.
    #[test]
    fn an_unset_time_shows_nothing() {
        assert_eq!(format_full_date(0, 7 * 3600), "");
    }

    // Spec `findChildren`: the history lists children before parents, so the scan stops at the commit itself.
    #[test]
    fn children_are_the_commits_listed_before_it_that_name_it_as_a_parent() {
        let rows = [
            revision('a', &['x'], "A", "A", 1, 1),
            revision('b', &['y'], "A", "A", 1, 1),
            revision('c', &['x', 'y'], "A", "A", 1, 1),
            revision('x', &[], "A", "A", 1, 1),
            revision('d', &['x'], "A", "A", 1, 1),
        ];
        let x = "x".repeat(40);
        let found: Vec<char> = children_of(&rows, &x)
            .iter()
            .map(|id| id.chars().next().unwrap())
            .collect();
        // `d` comes after `x`, so it is not looked at.
        assert_eq!(found, ['a', 'c']);
    }

    // Spec `renderMacHeader`: "authored" when the committer or the commit time differs, else "committed"; the committer is
    // spelled out only then; the hash chip shows 11 characters (`CHIP_HASH_LENGTH`), parents and children 8 (`shortId`).
    #[test]
    fn the_header_names_the_committer_only_when_it_differs() {
        let same = revision('a', &['b'], "Demo Dev", "Demo Dev", 100, 100);
        let h = header(&same, &["c".repeat(40)], 0);
        assert_eq!(h.caption, "committed");
        assert_eq!(h.committer, None);
        assert_eq!(h.hash, "a".repeat(11));
        assert_eq!(h.parents, ["b".repeat(8)]);
        assert_eq!(h.children, ["c".repeat(8)]);
        let other = revision('a', &[], "Demo Dev", "Release Bot", 100, 200);
        let h = header(&other, &[], 0);
        assert_eq!(h.caption, "authored");
        assert_eq!(h.committer.as_deref(), Some("Release Bot <dev@example.com>"));
        assert_eq!(h.committer_when, "1/1/1970, 12:03:20 AM");
    }

    // Spec `renderMacMessage`: the first line is the subject, the rest (leading blank lines dropped) the body.
    #[test]
    fn the_message_splits_into_subject_and_body() {
        assert_eq!(
            message_parts("Fix login redirect\n\nLong body line explaining the change."),
            (
                "Fix login redirect".to_owned(),
                "Long body line explaining the change.".to_owned()
            )
        );
        assert_eq!(
            message_parts("Just a subject"),
            ("Just a subject".to_owned(), String::new())
        );
    }

    // Spec `getFullMessage`: a list page may carry only a preview of the body; once the details arrive their body wins.
    #[test]
    fn a_truncated_preview_gives_way_to_the_loaded_body() {
        let mut preview = revision('a', &[], "A", "A", 1, 1);
        preview.body = Some("first lines".into());
        preview.is_body_truncated = true;
        let mut loaded = preview.clone();
        loaded.body = Some("the whole message".into());
        assert_eq!(full_message(&preview, Some(&loaded)), "the whole message");
        assert_eq!(full_message(&preview, None), "first lines");
        preview.is_body_truncated = false;
        assert_eq!(full_message(&preview, Some(&loaded)), "first lines");
    }

    // Spec `loadFullMessage` (grid menu "Message (full)"): a complete message is known at once, a cut one only once the details of this very
    // commit have been read, and the details of another commit do not count.
    #[test]
    fn the_whole_message_is_known_when_complete_or_once_its_details_arrived() {
        let mut row = revision('a', &[], "A", "A", 1, 1);
        row.body = Some("first lines".into());
        // 1. Not cut: the row's own body, or the subject when it has none.
        assert_eq!(known_full_message(&row, None).as_deref(), Some("first lines"));
        row.body = None;
        assert_eq!(
            known_full_message(&row, None).as_deref(),
            Some("Fix login redirect")
        );
        // 2. Cut: unknown until the details of this commit are there.
        row.body = Some("first lines".into());
        row.is_body_truncated = true;
        assert_eq!(known_full_message(&row, None), None);
        let mut loaded = row.clone();
        loaded.body = Some("the whole message".into());
        let details = |id: &str, revision: Option<GitRevision>| gx_feature_refs::CommitDetails {
            object_id: id.to_owned(),
            revision,
            describe: None,
            local_branches: Vec::new(),
            remote_branches: Vec::new(),
            tags: Vec::new(),
        };
        let mine = details(row.object_id.as_str(), Some(loaded.clone()));
        assert_eq!(
            known_full_message(&row, Some(&mine)).as_deref(),
            Some("the whole message")
        );
        let other = details(&"b".repeat(40), Some(loaded));
        assert_eq!(
            known_full_message(&row, Some(&other)),
            None,
            "another commit's details"
        );
        let empty = details(row.object_id.as_str(), None);
        assert_eq!(
            known_full_message(&row, Some(&empty)),
            None,
            "details with no revision"
        );
    }

    // Spec `UncommittedInfo`.
    #[test]
    fn the_uncommitted_rows_describe_their_changes() {
        assert_eq!(
            uncommitted_text(false, 2),
            (
                "Current working directory (unstaged changes)".to_owned(),
                "2 changed files. Use the Diff tab to review them, or the Commit button to commit."
                    .to_owned()
            )
        );
        assert_eq!(uncommitted_text(true, 1).0, "Commit index (staged changes)");
        assert!(uncommitted_text(true, 1).1.starts_with("1 changed file. "));
    }

    // Spec `browse-window.tsx`: the tabs are Commit, Diff, File tree, with these test ids (reference dump 004).
    #[test]
    fn the_tabs_have_the_reference_ids_and_titles() {
        let ids: Vec<&str> = LowerTab::ALL.iter().map(|t| t.test_id()).collect();
        assert_eq!(ids, ["tab-commit", "tab-diff", "tab-tree"]);
        let titles: Vec<&str> = LowerTab::ALL.iter().map(|t| t.title()).collect();
        assert_eq!(titles, ["Commit", "Diff", "File tree"]);
    }

    /// Spec (`MAX_LISTED = 10`, `renderMacPillRow`, `renderShowAll`): a row lists at most ten names until "show all" is on, and the
    /// "[Show all]" link is there only when something was cut.
    #[test]
    fn a_pill_row_lists_ten_names_and_offers_the_rest() {
        assert_eq!(listed(0, false), 0);
        assert_eq!(listed(9, false), 9);
        assert_eq!(listed(10, false), 10);
        assert_eq!(listed(11, false), 10);
        assert_eq!(listed(11, true), 11);
        assert!(!show_all_link(10, false));
        assert!(show_all_link(11, false));
        assert!(!show_all_link(11, true));
    }

    /// Spec (`renderNotes`): nothing for a commit with no note, or before the details loaded.
    #[test]
    fn the_notes_block_shows_only_a_note_that_has_text() {
        let mut revision = revision('a', &[], "Ann", "Ann", 0, 0);
        assert_eq!(notes_of(None), None);
        assert_eq!(notes_of(Some(&revision)), None);
        revision.notes = Some(String::new());
        assert_eq!(notes_of(Some(&revision)), None);
        revision.notes = Some("Reviewed".to_owned());
        assert_eq!(notes_of(Some(&revision)), Some("Reviewed"));
    }

    /// Spec (`.cim-pill-row { display: flex; flex-wrap: wrap; gap: 6px }`): items go left to right with the gap between; the one that
    /// does not fit starts the next line at the left edge, and the caption stays on the first line.
    #[test]
    fn pills_flow_left_to_right_and_wrap_at_the_right_edge() {
        // A caption 80 wide and three pills of 50 in 200 px: the second pill ends at 192 and fits, the third would end at 248 and wraps.
        let placed = flow(&[80.0, 50.0, 50.0, 50.0], 200.0, 6.0);
        assert_eq!(placed.items, [(0, 0.0), (0, 86.0), (0, 142.0), (1, 0.0)]);
        assert_eq!(placed.lines, 2);
        // Everything fits in one line.
        let one = flow(&[40.0, 30.0, 30.0], 300.0, 6.0);
        assert_eq!(one.items, [(0, 0.0), (0, 46.0), (0, 82.0)]);
        assert_eq!(one.lines, 1);
        // An item wider than the room stands alone on its line (it is never dropped), and the next one wraps after it.
        let wide = flow(&[40.0, 500.0, 30.0], 300.0, 6.0);
        assert_eq!(wide.items, [(0, 0.0), (1, 0.0), (2, 0.0)]);
        assert_eq!(wide.lines, 3);
        // A row with only its caption.
        assert_eq!(flow(&[40.0], 300.0, 6.0).lines, 1);
        assert_eq!(flow(&[], 300.0, 6.0).lines, 0);
    }
}
