//! The rows of the native revision grid, decided without drawing anything: which rows exist (the working-tree and
//! staged rows slot in directly above HEAD), the ref pills of a commit, the relative date and the short id.
//! Ported: $SRC `apps/desktop/src/renderer/browse/browse-window.tsx` (`buildGridRows`), `revision-grid/ref-labels.tsx`,
//! `revision-grid/grid-cells.tsx` and `format.ts` (`formatRelativeDate`, `shortId`).

use std::cmp::Ordering;

use gx_git_model::models::misc::BranchTracking;
use gx_git_model::models::refs::{compute_local_ref_name, GitRef, RefKind};
use gx_graph::{classify_branch_family, BranchFamily, GraphRowHighlight};

/// The id the original gives the working-tree row (`WORK_TREE_ROW_ID`).
pub const WORK_TREE_ROW_ID: &str = "1111111111111111111111111111111111111111";
/// The id the original gives the staged-changes row (`INDEX_ROW_ID`).
pub const INDEX_ROW_ID: &str = "2222222222222222222222222222222222222222";

/// What one grid row stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowSlot {
    /// The commit at this index of the loaded page.
    Commit(usize),
    /// "Uncommitted changes N files".
    Worktree(usize),
    /// "Staged changes N files".
    Index(usize),
}

/// Which rows the grid shows, top to bottom: the loaded commits with the working-tree row and the staged row slotted
/// directly above the checked-out commit (at the very top when HEAD is not in the page).
pub fn plan_rows(
    commit_count: usize,
    head_index: Option<usize>,
    unstaged: usize,
    staged: usize,
) -> Vec<RowSlot> {
    // 1. The artificial rows: working tree first, then the staged ones (`buildGridRows`).
    let mut pseudo = Vec::new();
    if unstaged > 0 {
        pseudo.push(RowSlot::Worktree(unstaged));
    }
    if staged > 0 {
        pseudo.push(RowSlot::Index(staged));
    }
    // 2. They go directly above HEAD wherever it sorts; without HEAD in the page, at the very top.
    let insert_at = head_index.unwrap_or(0).min(commit_count);
    let mut rows = Vec::with_capacity(commit_count + pseudo.len());
    rows.extend((0..insert_at).map(RowSlot::Commit));
    rows.extend(pseudo);
    rows.extend((insert_at..commit_count).map(RowSlot::Commit));
    rows
}

/// "3 minutes ago" text of a commit time; `now_seconds` is the caller's clock.
pub fn relative_date(unix_seconds: i64, now_seconds: i64) -> String {
    const MINUTE: i64 = 60;
    const HOUR: i64 = 3_600;
    const DAY: i64 = 86_400;
    // 1. A time in the future reads as "0 seconds ago", like the original's `Math.max(0, ...)`.
    let seconds = (now_seconds - unix_seconds).max(0);
    // 2. The first unit the age does not exceed: seconds, minutes, hours, days, 30-day months, 365-day years.
    if seconds < MINUTE {
        return plural(seconds, "second");
    }
    if seconds < HOUR {
        return plural(seconds / MINUTE, "minute");
    }
    if seconds < DAY {
        return plural(seconds / HOUR, "hour");
    }
    if seconds < DAY * 30 {
        return plural(seconds / DAY, "day");
    }
    if seconds < DAY * 365 {
        return plural(seconds / (DAY * 30), "month");
    }
    plural(seconds / (DAY * 365), "year")
}

/// Seconds from `now_seconds` until [`relative_date`] of the same commit reads differently.
pub fn until_date_changes(unix_seconds: i64, now_seconds: i64) -> i64 {
    const DAY: i64 = 86_400;
    let age = now_seconds - unix_seconds;
    // 1. A time in the future reads "0 seconds ago" until it is one second old.
    if age < 0 {
        return 1 - age;
    }
    // 2. The unit in use, and the age at which the next bigger unit takes over (the limits of `relative_date`).
    let (unit, next_unit_at) = match age {
        0..60 => (1, 60),
        60..3_600 => (60, 3_600),
        3_600..DAY => (3_600, DAY),
        _ if age < DAY * 30 => (DAY, DAY * 30),
        _ if age < DAY * 365 => (DAY * 30, DAY * 365),
        _ => (DAY * 365, i64::MAX),
    };
    // 3. One unit more, or the next unit when that comes first: 12 months of 30 days end after 5 days, at one year.
    ((age / unit + 1) * unit).min(next_unit_at) - age
}

/// "1 day ago" / "2 days ago".
fn plural(count: i64, unit: &str) -> String {
    if count == 1 {
        return format!("1 {unit} ago");
    }
    format!("{count} {unit}s ago")
}

/// The first `length` characters of an object id.
pub fn short_id(object_id: &str, length: usize) -> String {
    object_id.chars().take(length).collect()
}

/// How a pill is painted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PillKind {
    /// The solid accent "HEAD" pill before the checked-out branch.
    HeadPointer,
    /// A local branch.
    Branch,
    /// A remote-tracking branch.
    Remote,
    /// A tag.
    Tag,
    /// A stash entry.
    Stash,
    /// "N ahead" (to push).
    Ahead,
    /// "N behind" (to pull).
    Behind,
}

/// One rounded label before a commit subject.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pill {
    pub kind: PillKind,
    pub text: String,
    /// The checked-out branch's own pill (bold).
    pub current: bool,
    /// The branch family a `feature/*`-style name belongs to (its colours replace the kind's).
    pub family: Option<BranchFamily>,
}

/// The pills of one commit, in drawing order: `HEAD` before the current branch, then branches, remotes, tags, stashes,
/// each sorted by name, then the ahead/behind badges.
pub fn pills(refs: &[&GitRef], current_branch: Option<&str>, tracking: &[BranchTracking]) -> Vec<Pill> {
    // 1. Only branches, remotes, tags and stashes are labels; the rest is bookkeeping (`isDisplayableRef`).
    let mut shown: Vec<&GitRef> = refs
        .iter()
        .copied()
        .filter(|r| {
            matches!(
                r.kind,
                RefKind::Head | RefKind::Remote | RefKind::Tag | RefKind::Stash
            )
        })
        .collect();
    shown.sort_by(|a, b| compare_refs(a, b));
    let is_current = |r: &GitRef| r.kind == RefKind::Head && Some(r.name.as_str()) == current_branch;
    let mut list = Vec::new();
    // 2. One pill per ref; the checked-out branch gets the solid "HEAD" pill right before its own.
    for r in &shown {
        if is_current(r) {
            list.push(Pill {
                kind: PillKind::HeadPointer,
                text: "HEAD".to_owned(),
                current: false,
                family: None,
            });
        }
        list.push(Pill {
            kind: pill_kind(r.kind),
            text: compute_local_ref_name(false, &r.remote, &r.name),
            current: is_current(r),
            family: family_of(r),
        });
    }
    // 3. After all labels, the ahead/behind badges of local branches that have an upstream.
    for r in shown.iter().filter(|r| r.kind == RefKind::Head) {
        let Some(info) = tracking.iter().find(|t| t.name == r.name && t.upstream.is_some()) else {
            continue;
        };
        if info.ahead > 0 {
            list.push(badge(PillKind::Ahead, format!("{} ahead", info.ahead)));
        }
        if info.behind > 0 {
            list.push(badge(PillKind::Behind, format!("{} behind", info.behind)));
        }
    }
    list
}

/// An ahead/behind badge.
fn badge(kind: PillKind, text: String) -> Pill {
    Pill {
        kind,
        text,
        current: false,
        family: None,
    }
}

/// The pill style of a ref kind (only the four displayable kinds reach here).
fn pill_kind(kind: RefKind) -> PillKind {
    match kind {
        RefKind::Remote => PillKind::Remote,
        RefKind::Tag => PillKind::Tag,
        RefKind::Stash => PillKind::Stash,
        _ => PillKind::Branch,
    }
}

/// Only branches (local and remote) take a branch family's colours.
fn family_of(r: &GitRef) -> Option<BranchFamily> {
    match r.kind {
        RefKind::Head | RefKind::Remote => classify_branch_family(&r.name),
        _ => None,
    }
}

/// `KIND_ORDER` (branch, remote, tag, stash), then by name.
fn compare_refs(a: &GitRef, b: &GitRef) -> Ordering {
    kind_order(a.kind)
        .cmp(&kind_order(b.kind))
        .then_with(|| compare_names(&a.name, &b.name))
}

fn kind_order(kind: RefKind) -> u8 {
    match kind {
        RefKind::Head => 0,
        RefKind::Remote => 1,
        RefKind::Tag => 2,
        _ => 3,
    }
}

/// An approximation of `String.localeCompare`: letters compare ignoring case first, and for names that differ only by
/// case the lower-case one comes first (ICU's default collation).
fn compare_names(a: &str, b: &str) -> Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| b.cmp(a))
}

/// "Uncommitted changes" / "Staged changes" and its file count caption.
pub fn pseudo_caption(slot: RowSlot) -> (&'static str, String) {
    // 1. Which of the two artificial rows, and how many files it covers.
    let (label, count) = match slot {
        RowSlot::Index(count) => ("Staged changes", count),
        RowSlot::Worktree(count) | RowSlot::Commit(count) => ("Uncommitted changes", count),
    };
    // 2. "1 file" / "2 files".
    let noun = if count == 1 { "file" } else { "files" };
    (label, format!("{count} {noun}"))
}

/// Whether a commit row is dimmed (outside the active branch).
pub fn is_dimmed(highlights: Option<&[GraphRowHighlight]>, commit_index: usize) -> bool {
    // No highlight information at all means everything is highlighted.
    highlights
        .and_then(|rows| rows.get(commit_index))
        .is_some_and(|row| !row.is_relative)
}

/// Whether the commit's author is the configured `user.email` (the faint accent tint of "authored" rows).
pub fn is_authored(author_email: Option<&str>, configured: Option<&str>) -> bool {
    match (author_email, configured) {
        (Some(author), Some(configured)) => author.to_lowercase() == configured.to_lowercase(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_git_model::primitives::try_parse_object_id;

    // Spec: `format.ts` `formatRelativeDate`: <60 s seconds, <1 h minutes, <1 day hours, <30 days days, <365 days
    // 30-day months, then 365-day years; singular for exactly 1; a time in the future reads as 0 seconds.
    /// The wait is exact: the text is the same one second before it is over, and another one when it is.
    #[test]
    fn the_next_date_change_is_the_second_the_text_changes() {
        let now = 1_800_000_000;
        let (minute, hour, day) = (60, 3_600, 86_400);
        for age in [
            0,
            59,
            61,
            3_599,
            hour,
            day - 1,
            day * 29,
            day * 31,
            day * 361,
            day * 364,
            day * 365,
            day * 800,
            // A commit from the future reads "0 seconds ago" until its time has passed.
            -5,
            -2 * minute,
        ] {
            let commit = now - age;
            let wait = until_date_changes(commit, now);
            assert!(wait > 0, "age {age}");
            let text = relative_date(commit, now);
            assert_eq!(
                relative_date(commit, now + wait - 1),
                text,
                "age {age}, wait {wait}"
            );
            assert_ne!(relative_date(commit, now + wait), text, "age {age}, wait {wait}");
        }
    }

    #[test]
    fn relative_dates_follow_the_original_units() {
        let now = 1_000_000_000;
        let ago = |seconds: i64| relative_date(now - seconds, now);
        assert_eq!(ago(0), "0 seconds ago");
        assert_eq!(ago(1), "1 second ago");
        assert_eq!(ago(59), "59 seconds ago");
        assert_eq!(ago(60), "1 minute ago");
        assert_eq!(ago(3_599), "59 minutes ago");
        assert_eq!(ago(3_600), "1 hour ago");
        assert_eq!(ago(86_399), "23 hours ago");
        assert_eq!(ago(86_400), "1 day ago");
        assert_eq!(ago(86_400 * 29), "29 days ago");
        assert_eq!(ago(86_400 * 30), "1 month ago");
        assert_eq!(ago(86_400 * 364), "12 months ago");
        assert_eq!(ago(86_400 * 365), "1 year ago");
        assert_eq!(ago(86_400 * 365 * 2 + 5), "2 years ago");
        assert_eq!(relative_date(now + 500, now), "0 seconds ago");
    }

    // Spec: `shortId(objectId, 8)` is a plain slice.
    #[test]
    fn a_short_id_is_the_first_eight_characters() {
        assert_eq!(short_id("7fccb9ee0123456789", 8), "7fccb9ee");
        assert_eq!(short_id("abc", 8), "abc");
    }

    fn git_ref(kind: RefKind, name: &str, remote: &str) -> GitRef {
        let complete = match kind {
            RefKind::Head => format!("refs/heads/{name}"),
            RefKind::Remote => format!("refs/remotes/{name}"),
            RefKind::Tag => format!("refs/tags/{name}"),
            _ => "refs/stash".to_string(),
        };
        GitRef {
            object_id: try_parse_object_id(&"a".repeat(40)).expect("a valid id"),
            complete_name: complete,
            name: name.to_owned(),
            kind,
            remote: remote.to_owned(),
            is_dereference: false,
        }
    }

    fn texts(pills: &[Pill]) -> Vec<&str> {
        pills.iter().map(|p| p.text.as_str()).collect()
    }

    // Reference dump 003: the HEAD row's message cell reads "HEAD main origin/main v1.1 Merge branch ...".
    #[test]
    fn the_head_commit_shows_head_then_branch_then_remote_then_tag() {
        let tag = git_ref(RefKind::Tag, "v1.1", "");
        let remote = git_ref(RefKind::Remote, "origin/main", "origin");
        let head = git_ref(RefKind::Head, "main", "");
        // Given in a different order than they are drawn.
        let list = pills(&[&tag, &remote, &head], Some("main"), &[]);
        assert_eq!(texts(&list), ["HEAD", "main", "origin/main", "v1.1"]);
        assert_eq!(list[0].kind, PillKind::HeadPointer);
        assert!(list[1].current && list[1].kind == PillKind::Branch);
        assert_eq!(list[2].kind, PillKind::Remote);
        assert_eq!(list[3].kind, PillKind::Tag);
    }

    // Spec: only a branch that is the checked-out one gets the HEAD pill; other branches of the commit do not.
    #[test]
    fn only_the_checked_out_branch_gets_a_head_pill() {
        let main = git_ref(RefKind::Head, "main", "");
        let other = git_ref(RefKind::Head, "feature/login", "");
        let list = pills(&[&main, &other], Some("feature/login"), &[]);
        assert_eq!(texts(&list), ["HEAD", "feature/login", "main"]);
        assert!(!list[2].current);
    }

    // Spec: `isDisplayableRef`: bisect markers and other refs are bookkeeping, not labels.
    #[test]
    fn bookkeeping_refs_are_not_labels() {
        let mut bisect = git_ref(RefKind::Head, "x", "");
        bisect.kind = RefKind::Bisect;
        let mut other = git_ref(RefKind::Head, "y", "");
        other.kind = RefKind::Other;
        assert!(pills(&[&bisect, &other], None, &[]).is_empty());
    }

    // Spec: a `feature/*` name uses the family's colours (`classifyBranchFamily`), a plain name does not.
    #[test]
    fn a_family_branch_remembers_its_family() {
        let feature = git_ref(RefKind::Head, "feature/login", "");
        let plain = git_ref(RefKind::Head, "main", "");
        let list = pills(&[&feature, &plain], None, &[]);
        assert_eq!(list[0].family, Some(BranchFamily::Feature));
        assert_eq!(list[1].family, gx_graph::classify_branch_family("main"));
    }

    // Spec: `renderTrackingBadge`: "N ahead" and "N behind" follow a local branch that has an upstream.
    #[test]
    fn tracking_badges_follow_a_branch_with_an_upstream() {
        let main = git_ref(RefKind::Head, "main", "");
        let tracking = [BranchTracking {
            name: "main".into(),
            upstream: Some("origin/main".into()),
            ahead: 2,
            behind: 1,
            is_upstream_gone: false,
        }];
        let list = pills(&[&main], Some("main"), &tracking);
        assert_eq!(texts(&list), ["HEAD", "main", "2 ahead", "1 behind"]);
        let no_upstream = [BranchTracking {
            upstream: None,
            ..tracking[0].clone()
        }];
        assert_eq!(
            texts(&pills(&[&main], Some("main"), &no_upstream)),
            ["HEAD", "main"]
        );
    }

    // Spec: `buildGridRows`: the working-tree row, then the staged row, directly above HEAD; none without changes.
    #[test]
    fn pseudo_rows_sit_directly_above_head() {
        use RowSlot::*;
        assert_eq!(
            plan_rows(4, Some(2), 2, 0),
            [Commit(0), Commit(1), Worktree(2), Commit(2), Commit(3)]
        );
        assert_eq!(
            plan_rows(3, Some(1), 2, 1),
            [Commit(0), Worktree(2), Index(1), Commit(1), Commit(2)]
        );
        assert_eq!(plan_rows(2, Some(1), 0, 0), [Commit(0), Commit(1)]);
    }

    // Spec: HEAD not in the loaded page: the pseudo rows go to the very top so they always show up.
    #[test]
    fn pseudo_rows_go_on_top_when_head_is_not_loaded() {
        use RowSlot::*;
        assert_eq!(plan_rows(2, None, 1, 0), [Worktree(1), Commit(0), Commit(1)]);
    }

    // Reference dump 003: "Uncommitted changes" with the caption "2 files"; singular for one file.
    #[test]
    fn pseudo_rows_read_uncommitted_and_staged_changes() {
        assert_eq!(
            pseudo_caption(RowSlot::Worktree(2)),
            ("Uncommitted changes", "2 files".to_owned())
        );
        assert_eq!(
            pseudo_caption(RowSlot::Worktree(1)),
            ("Uncommitted changes", "1 file".to_owned())
        );
        assert_eq!(
            pseudo_caption(RowSlot::Index(3)),
            ("Staged changes", "3 files".to_owned())
        );
    }

    // Spec: `style.highlights?.get(id)?.isRelative === false` dims the row; no highlight info dims nothing.
    #[test]
    fn a_row_outside_the_active_branch_is_dimmed() {
        let highlights = [
            GraphRowHighlight {
                is_relative: false,
                incoming_relative: false,
                pass_through_relative: vec![],
                join_relative: vec![],
            },
            GraphRowHighlight {
                is_relative: true,
                incoming_relative: true,
                pass_through_relative: vec![],
                join_relative: vec![],
            },
        ];
        assert!(is_dimmed(Some(&highlights), 0));
        assert!(!is_dimmed(Some(&highlights), 1));
        assert!(!is_dimmed(None, 0));
    }

    // Spec: `isAuthoredBy`: equal ignoring case, and only when `user.email` is configured.
    #[test]
    fn authored_rows_match_the_configured_email_ignoring_case() {
        assert!(is_authored(Some("Dev@Example.com"), Some("dev@example.com")));
        assert!(!is_authored(Some("dev@example.com"), None));
        assert!(!is_authored(None, Some("dev@example.com")));
        assert!(!is_authored(Some("other@example.com"), Some("dev@example.com")));
    }
}
