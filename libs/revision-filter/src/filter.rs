//! Revision filter model → `git log` args (architect §4.3). Ported: $SRC `features/revision-filter/filter.ts`.
//! A reduced port of the original's `FilterInfo` / `RevisionReader.BuildArguments`: the common filter fields, not the
//! original's full filter-string mini-language.

/// What the user filtered the history by. Every field is optional; the default filter asks for nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RevisionFilter {
    /// Branch/ref names or revision-range expressions (`"main"`, `"main..feature"`); empty = current branch/HEAD.
    pub revisions: Option<Vec<String>>,
    /// `true` = every branch (`git log --all`).
    pub all_branches: Option<bool>,
    pub paths: Option<Vec<String>>,
    /// Track a single file's history across renames (`--follow`); only meaningful with exactly one path.
    pub follow: Option<bool>,
    pub author: Option<String>,
    pub committer: Option<String>,
    /// Matched against the commit message (`--grep`).
    pub message_pattern: Option<String>,
    /// Matched against the diff content (`-G`).
    pub diff_contains_pattern: Option<String>,
    /// Match the author, committer, message and diff patterns without regard to letter case (`--regexp-ignore-case`).
    pub ignore_case: Option<bool>,
    /// Read the patterns as extended regular expressions (`--extended-regexp`); set together with a pattern from
    /// `build_text_pattern`, which is always one.
    pub extended_regexp: Option<bool>,
    /// `--since`, as milliseconds since the Unix epoch (a JS `Date`'s time value).
    pub since_unix_ms: Option<i64>,
    /// `--until`, as milliseconds since the Unix epoch.
    pub until_unix_ms: Option<i64>,
    pub first_parent_only: Option<bool>,
    /// `false` hides merge commits (`--no-merges`); `None`/`true` shows them.
    pub show_merges: Option<bool>,
    pub max_count: Option<u64>,
    /// Trim each message to a short preview. Read by the revision reader, not by `git log`'s argv.
    pub preview_bodies: Option<bool>,
}

/// The options of `gx-git-commands`' `LogOptions` that a filter decides (this crate may depend on `gx-git-model`
/// only, so it carries its own copy of the shape; the kernel maps it field by field). `None` = "not set".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogQuery {
    pub extra_args: Vec<String>,
    pub topo_order: bool,
    pub first_parent_only: Option<bool>,
    pub max_count: Option<u64>,
    pub paths: Option<Vec<String>>,
    pub follow: Option<bool>,
}

/// `date.toISOString()` for a time value in milliseconds: `YYYY-MM-DDTHH:mm:ss.sssZ`, with the signed six-digit year
/// JS uses outside 0000..9999. ISO 8601 is one of the formats `git log --since/--until` accepts unambiguously.
fn format_git_date(unix_ms: i64) -> String {
    // 1. Split into whole days and the millisecond of the day (floor division, so times before 1970 work).
    let days = unix_ms.div_euclid(86_400_000);
    let ms_of_day = unix_ms.rem_euclid(86_400_000);
    // 2. Days since 1970-01-01 → civil date (Howard Hinnant's algorithm, proleptic Gregorian).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    // 3. Time of day.
    let hours = ms_of_day / 3_600_000;
    let minutes = ms_of_day % 3_600_000 / 60_000;
    let seconds = ms_of_day % 60_000 / 1_000;
    let millis = ms_of_day % 1_000;
    // 4. Years outside 0..=9999 print as a sign and six digits, exactly like `Date.prototype.toISOString`.
    let year_text = if (0..=9999).contains(&year) {
        format!("{year:04}")
    } else if year < 0 {
        format!("-{:06}", -year)
    } else {
        format!("+{year:06}")
    };
    format!("{year_text}-{month:02}-{day:02}T{hours:02}:{minutes:02}:{seconds:02}.{millis:03}Z")
}

fn is_non_empty(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|v| !v.is_empty())
}

/// Builds the log options from a filter (convention §11.1: argv only via a builder).
pub fn build_log_options_from_filter(filter: &RevisionFilter) -> LogQuery {
    let mut extra_args: Vec<String> = Vec::new();

    // 1. Revisions first, then `--all`.
    if let Some(revisions) = &filter.revisions {
        extra_args.extend(revisions.iter().cloned());
    }
    if filter.all_branches == Some(true) {
        extra_args.push("--all".to_string());
    }
    // 2. The dialect and case flags come before the patterns they apply to (git reads them for the whole walk, but a
    //    reader of the command line should see them first).
    if filter.extended_regexp == Some(true) {
        extra_args.push("--extended-regexp".to_string());
    }
    // 3. Case-insensitive matching is git's opt-in, so a filter that does not ask for it stays case-sensitive.
    if filter.ignore_case == Some(true) {
        extra_args.push("--regexp-ignore-case".to_string());
    }
    if let Some(author) = is_non_empty(&filter.author) {
        extra_args.push(format!("--author={author}"));
    }
    if let Some(committer) = is_non_empty(&filter.committer) {
        extra_args.push(format!("--committer={committer}"));
    }
    if let Some(pattern) = is_non_empty(&filter.message_pattern) {
        extra_args.push(format!("--grep={pattern}"));
    }
    if let Some(pattern) = is_non_empty(&filter.diff_contains_pattern) {
        extra_args.push(format!("-G{pattern}"));
    }
    if let Some(since) = filter.since_unix_ms {
        extra_args.push(format!("--since={}", format_git_date(since)));
    }
    if let Some(until) = filter.until_unix_ms {
        extra_args.push(format!("--until={}", format_git_date(until)));
    }
    if filter.show_merges == Some(false) {
        extra_args.push("--no-merges".to_string());
    }

    // 4. `git log` refuses `--topo-order` together with `--walk-reflogs` ("cannot combine --walk-reflogs with
    //    history-limiting options"): the reflog is already a linear, newest-first list, so keep git's own order.
    let is_reflog_walk = extra_args.iter().any(|a| a == "--walk-reflogs");

    // 5. Carry the scalar options only when set; `follow` only for exactly one path.
    let paths = filter.paths.as_ref().filter(|p| !p.is_empty()).cloned();
    let follow =
        (filter.follow == Some(true) && filter.paths.as_ref().is_some_and(|p| p.len() == 1)).then_some(true);
    LogQuery {
        extra_args,
        topo_order: !is_reflog_walk,
        first_parent_only: filter.first_parent_only,
        max_count: filter.max_count,
        paths,
        follow,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    // Ported: $SRC test/features/revision-filter/filter.test.ts
    #[test]
    fn revision_filter_passes_revisions_and_all_through_to_extra_args() {
        let filter = RevisionFilter {
            revisions: Some(strings(&["main"])),
            all_branches: Some(true),
            ..RevisionFilter::default()
        };
        assert_eq!(
            build_log_options_from_filter(&filter).extra_args,
            ["main", "--all"]
        );
    }

    #[test]
    fn revision_filter_builds_author_committer_and_grep_flags() {
        let filter = RevisionFilter {
            author: Some("Alice".into()),
            committer: Some("Bob".into()),
            message_pattern: Some("fix".into()),
            ..RevisionFilter::default()
        };
        assert_eq!(
            build_log_options_from_filter(&filter).extra_args,
            ["--author=Alice", "--committer=Bob", "--grep=fix"]
        );
    }

    #[test]
    fn revision_filter_adds_case_and_dialect_flags_only_when_asked_and_before_the_patterns() {
        let flagged = RevisionFilter {
            ignore_case: Some(true),
            extended_regexp: Some(true),
            message_pattern: Some("fix".into()),
            ..RevisionFilter::default()
        };
        assert_eq!(
            build_log_options_from_filter(&flagged).extra_args,
            ["--extended-regexp", "--regexp-ignore-case", "--grep=fix"]
        );
        let plain = RevisionFilter {
            message_pattern: Some("fix".into()),
            ..RevisionFilter::default()
        };
        assert_eq!(build_log_options_from_filter(&plain).extra_args, ["--grep=fix"]);
    }

    #[test]
    fn revision_filter_adds_no_merges_only_when_show_merges_is_explicitly_false() {
        let hide = RevisionFilter {
            show_merges: Some(false),
            ..RevisionFilter::default()
        };
        assert!(build_log_options_from_filter(&hide)
            .extra_args
            .contains(&"--no-merges".to_string()));
        let show = RevisionFilter {
            show_merges: Some(true),
            ..RevisionFilter::default()
        };
        assert!(!build_log_options_from_filter(&show)
            .extra_args
            .contains(&"--no-merges".to_string()));
        assert!(build_log_options_from_filter(&RevisionFilter::default())
            .extra_args
            .is_empty());
    }

    #[test]
    fn revision_filter_carries_paths_max_count_and_first_parent_only_only_when_set() {
        let filter = RevisionFilter {
            paths: Some(strings(&["src"])),
            max_count: Some(50),
            first_parent_only: Some(true),
            ..RevisionFilter::default()
        };
        let options = build_log_options_from_filter(&filter);
        assert_eq!(options.paths, Some(strings(&["src"])));
        assert_eq!(options.max_count, Some(50));
        assert_eq!(options.first_parent_only, Some(true));
        assert_eq!(
            build_log_options_from_filter(&RevisionFilter::default()).paths,
            None
        );
    }

    #[test]
    fn revision_filter_adds_follow_only_when_requested_with_exactly_one_path() {
        let one = RevisionFilter {
            paths: Some(strings(&["a.txt"])),
            follow: Some(true),
            ..RevisionFilter::default()
        };
        assert_eq!(build_log_options_from_filter(&one).follow, Some(true));
        let two = RevisionFilter {
            paths: Some(strings(&["a.txt", "b.txt"])),
            follow: Some(true),
            ..RevisionFilter::default()
        };
        assert_eq!(build_log_options_from_filter(&two).follow, None);
        let unasked = RevisionFilter {
            paths: Some(strings(&["a.txt"])),
            ..RevisionFilter::default()
        };
        assert_eq!(build_log_options_from_filter(&unasked).follow, None);
    }

    #[test]
    fn revision_filter_keeps_topo_order_except_for_a_reflog_walk() {
        let all = RevisionFilter {
            all_branches: Some(true),
            ..RevisionFilter::default()
        };
        assert!(build_log_options_from_filter(&all).topo_order);
        let reflog = RevisionFilter {
            revisions: Some(strings(&["--walk-reflogs"])),
            ..RevisionFilter::default()
        };
        assert!(!build_log_options_from_filter(&reflog).topo_order);
    }

    // Ported: $SRC test/features/revision-filter/grid-filter.test.ts (the first two; the third drives
    // RevisionService and moves to P3-04).
    #[test]
    fn revision_filter_grid_default_is_every_branch_merges_included_previews_on_one_page() {
        use crate::grid_filter::{default_grid_revision_filter, GRID_PAGE_SIZE};
        assert_eq!(GRID_PAGE_SIZE, 1000);
        let filter = default_grid_revision_filter(GRID_PAGE_SIZE);
        assert_eq!(
            filter,
            RevisionFilter {
                all_branches: Some(true),
                first_parent_only: Some(false),
                max_count: Some(1000),
                preview_bodies: Some(true),
                ..RevisionFilter::default()
            }
        );
    }

    #[test]
    fn revision_filter_grid_default_builds_the_log_options_the_grid_has_always_asked_for() {
        use crate::grid_filter::{default_grid_revision_filter, GRID_PAGE_SIZE};
        let options = build_log_options_from_filter(&default_grid_revision_filter(GRID_PAGE_SIZE));
        assert_eq!(options.max_count, Some(1000));
        assert_eq!(options.extra_args, ["--all"]);
    }

    // Edge: empty strings add nothing, dates format like JS toISOString (before 1970, leap day, far years).
    #[test]
    fn revision_filter_edge_empty_patterns_and_iso_dates() {
        let empty = RevisionFilter {
            author: Some(String::new()),
            message_pattern: Some(String::new()),
            paths: Some(Vec::new()),
            ..RevisionFilter::default()
        };
        let options = build_log_options_from_filter(&empty);
        assert!(options.extra_args.is_empty());
        assert_eq!(options.paths, None);
        assert_eq!(format_git_date(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(format_git_date(-1), "1969-12-31T23:59:59.999Z");
        assert_eq!(format_git_date(951_782_400_123), "2000-02-29T00:00:00.123Z");
        assert_eq!(
            format_git_date(253_402_300_800_000),
            "+010000-01-01T00:00:00.000Z"
        );
        assert_eq!(
            format_git_date(-62_198_755_200_000),
            "-000001-01-01T00:00:00.000Z"
        );
    }
}
