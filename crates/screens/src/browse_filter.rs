//! The branch part of the browse window's filter and the history query it makes (spec `browse-types.ts`
//! `BrowseFilterState`, `to-revision-filter.ts`, `branch-popover.tsx`) and the path filter and the Advanced filter dialog's patterns
//! (`misc-dialogs.tsx` `RevisionFilterDialog`), and the toolbar field's own text in plain mode (Smart mode leaves the grid alone).

use gx_revision_filter::{build_text_pattern, TextMatchOptions};
use serde_json::{json, Value};

/// Which branches feed the grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Branches {
    #[default]
    All,
    Current,
    Filtered,
}

/// What the toolbar field's text is looked for in (`textFilterKind`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextKind {
    #[default]
    Message,
    Author,
    Committer,
    Diff,
}

/// The filter state the branch popover edits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BrowseFilter {
    pub branches: Branches,
    /// The branch name or pattern of the "Filtered branches" scope.
    pub branch_filter: String,
    pub show_reflog: bool,
    pub first_parent_only: bool,
    /// The path the history is narrowed to (`pathFilter`); empty narrows nothing.
    pub path_filter: String,
    /// What the Advanced filter dialog sets (`advanced`).
    pub advanced: Advanced,
    /// The toolbar field's text as git's pattern; empty narrows nothing.
    pub text_pattern: String,
    /// Match case is off.
    pub ignore_case: bool,
    /// What the text is looked for in.
    pub text_kind: TextKind,
}

impl BrowseFilter {
    /// Takes the toolbar field (spec `getFilterText` and `buildTextPattern`): in Smart mode the text filters nothing.
    pub fn set_text(&mut self, query: &str, smart: bool, options: &TextMatchOptions) {
        let text = if smart { "" } else { query.trim() };
        self.text_pattern = build_text_pattern(text, options);
        self.ignore_case = !self.text_pattern.is_empty() && !options.match_case;
    }
}

/// The Advanced filter dialog's own part of the filter (the original's `advanced: RevisionFilter`): every field is unset until the
/// dialog sets it, and a set field wins over what the grid asks for by default (`...filter.advanced` comes last).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Advanced {
    /// `--since` / `--until`, milliseconds since the epoch.
    pub since_ms: Option<i64>,
    pub until_ms: Option<i64>,
    pub author: Option<String>,
    pub committer: Option<String>,
    /// `--grep`.
    pub message: Option<String>,
    /// `-G`.
    pub diff_contains: Option<String>,
    /// The page size that replaces the default 1000 (`maxCount`).
    pub max_count: Option<u64>,
    /// `showMerges: false`: merge commits are hidden.
    pub hide_merges: bool,
}

/// The extra revision arguments of the query: the reflog walk wins, then a named selection of "Filtered branches".
fn revision_args(filter: &BrowseFilter) -> Vec<String> {
    // 1. Showing the reflog walks it instead of the branches.
    if filter.show_reflog {
        return vec!["--walk-reflogs".to_owned()];
    }
    // 2. A named selection narrows the walk to that revision; an empty one narrows nothing.
    let named = filter.branch_filter.trim();
    if filter.branches == Branches::Filtered && !named.is_empty() {
        return vec![named.to_owned()];
    }
    Vec::new()
}

/// The `revisions.load` params for a filter: the grid's default query (merges, message previews, one page of 1000) with the
/// branch scope, the reflog and first-parent switches applied.
pub fn load_params(filter: &BrowseFilter) -> Value {
    let mut query = json!({
        // Every branch only while the scope is "All" and the reflog is not shown.
        "allBranches": filter.branches == Branches::All && !filter.show_reflog,
        "firstParentOnly": filter.first_parent_only,
        "maxCount": 1000,
        "previewBodies": true
    });
    let revisions = revision_args(filter);
    if !revisions.is_empty() {
        query["revisions"] = json!(revisions);
    }
    // The path filter narrows the walk to that path (`paths: [filter.pathFilter]` when it is not empty).
    if !filter.path_filter.is_empty() {
        query["paths"] = json!([filter.path_filter]);
    }
    // The field's text searches what the filter menu chose (the messages at first); its two flags are global to the walk, so the dialog's patterns are read under them too.
    if !filter.text_pattern.is_empty() {
        query["extendedRegexp"] = json!(true);
        query["ignoreCase"] = json!(filter.ignore_case);
        let field = match filter.text_kind {
            TextKind::Message => "messagePattern",
            TextKind::Author => "author",
            TextKind::Committer => "committer",
            TextKind::Diff => "diffContainsPattern",
        };
        query[field] = json!(filter.text_pattern);
    }
    // The dialog's fields come last, so a set one replaces what was there (`...filter.advanced`).
    let advanced = &filter.advanced;
    let strings = [
        ("author", &advanced.author),
        ("committer", &advanced.committer),
        ("messagePattern", &advanced.message),
        ("diffContainsPattern", &advanced.diff_contains),
    ];
    for (key, value) in strings {
        if let Some(value) = value {
            query[key] = json!(value);
        }
    }
    if let Some(since) = advanced.since_ms {
        query["sinceUnixMs"] = json!(since);
    }
    if let Some(until) = advanced.until_ms {
        query["untilUnixMs"] = json!(until);
    }
    if let Some(count) = advanced.max_count {
        query["maxCount"] = json!(count);
    }
    if advanced.hide_merges {
        query["showMerges"] = json!(false);
    }
    json!({ "filter": query })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec `defaultGridRevisionFilter`: no filter set asks for what the grid's default query asks for.
    #[test]
    fn the_default_filter_is_the_default_grid_query() {
        assert_eq!(
            load_params(&BrowseFilter::default()),
            crate::browse::grid_load_params()
        );
    }

    // Spec `toRevisionFilter`: the plain field's text is git's message pattern, literal and case-insensitive by default; Smart mode and
    // blank text narrow nothing; the Advanced dialog's message wins.
    #[test]
    fn the_plain_field_narrows_by_message() {
        let plain = TextMatchOptions {
            match_case: false,
            whole_word: false,
            regex: false,
        };
        let mut filter = BrowseFilter::default();
        filter.set_text("  fix (a)  ", false, &plain);
        let query = load_params(&filter)["filter"].clone();
        assert_eq!(query["messagePattern"], json!("fix \\(a\\)"));
        assert_eq!(
            (&query["extendedRegexp"], &query["ignoreCase"]),
            (&json!(true), &json!(true))
        );
        filter.set_text(
            "fix",
            false,
            &TextMatchOptions {
                match_case: true,
                ..plain
            },
        );
        assert_eq!(load_params(&filter)["filter"]["ignoreCase"], json!(false));
        filter.advanced.message = Some("other".to_owned());
        assert_eq!(load_params(&filter)["filter"]["messagePattern"], json!("other"));
        filter.advanced.message = None;
        for (query, smart) in [("fix", true), ("   ", false)] {
            filter.set_text(query, smart, &plain);
            assert_eq!(load_params(&filter), load_params(&BrowseFilter::default()));
        }
    }

    /// Spec `toRevisionFilter`: the text goes to the one field the kind names; blank text sends none, whatever the kind.
    #[test]
    fn the_text_is_looked_for_where_the_kind_says() {
        let fields = ["messagePattern", "author", "committer", "diffContainsPattern"];
        let kinds = [
            TextKind::Message,
            TextKind::Author,
            TextKind::Committer,
            TextKind::Diff,
        ];
        for (kind, field) in kinds.into_iter().zip(fields) {
            let mut filter = BrowseFilter {
                text_pattern: "x".to_owned(),
                text_kind: kind,
                ..BrowseFilter::default()
            };
            let query = load_params(&filter)["filter"].clone();
            let sent: Vec<&str> = fields.into_iter().filter(|f| query.get(f).is_some()).collect();
            assert_eq!(sent, [field]);
            filter.text_pattern.clear();
            assert_eq!(load_params(&filter), load_params(&BrowseFilter::default()));
        }
    }

    /// Spec `toRevisionFilter`: "Current branch only" is not "all branches" and names no revisions.
    #[test]
    fn the_current_scope_turns_all_branches_off() {
        let params = load_params(&BrowseFilter {
            branches: Branches::Current,
            ..BrowseFilter::default()
        });
        assert_eq!(params["filter"]["allBranches"], json!(false));
        assert!(params["filter"].get("revisions").is_none());
    }

    /// Spec `getRevisionArgs`: "Filtered branches" passes the trimmed name; an empty name passes nothing (and is still not "all").
    #[test]
    fn the_filtered_scope_passes_the_trimmed_name() {
        let named = load_params(&BrowseFilter {
            branches: Branches::Filtered,
            branch_filter: "  feature/login ".to_owned(),
            ..BrowseFilter::default()
        });
        assert_eq!(named["filter"]["revisions"], json!(["feature/login"]));
        assert_eq!(named["filter"]["allBranches"], json!(false));
        let empty = load_params(&BrowseFilter {
            branches: Branches::Filtered,
            branch_filter: "   ".to_owned(),
            ..BrowseFilter::default()
        });
        assert!(empty["filter"].get("revisions").is_none());
        assert_eq!(empty["filter"]["allBranches"], json!(false));
    }

    /// Spec `getRevisionArgs`: the reflog wins over the scope, and turns "all branches" off.
    #[test]
    fn the_reflog_walks_reflogs_and_wins_over_the_scope() {
        let params = load_params(&BrowseFilter {
            branches: Branches::Filtered,
            branch_filter: "feature".to_owned(),
            show_reflog: true,
            ..BrowseFilter::default()
        });
        assert_eq!(params["filter"]["revisions"], json!(["--walk-reflogs"]));
        assert_eq!(params["filter"]["allBranches"], json!(false));
    }

    /// Spec `toRevisionFilter`: a path filter is `paths: [pathFilter]`, an empty one adds nothing.
    #[test]
    fn a_path_filter_narrows_the_walk_to_that_path() {
        let params = load_params(&BrowseFilter {
            path_filter: "src/a.txt".to_owned(),
            ..BrowseFilter::default()
        });
        assert_eq!(params["filter"]["paths"], json!(["src/a.txt"]));
        assert!(load_params(&BrowseFilter::default())["filter"]
            .get("paths")
            .is_none());
    }

    /// Spec `toRevisionFilter`: the dialog's fields are spread last, so each one set shows in the query under core's names and the
    /// page size replaces the default one.
    #[test]
    fn the_advanced_fields_are_sent_and_the_limit_replaces_the_page_size() {
        let params = load_params(&BrowseFilter {
            advanced: Advanced {
                since_ms: Some(1_700_000_000_000),
                until_ms: Some(1_800_000_000_000),
                author: Some("Ann".to_owned()),
                committer: Some("Bob".to_owned()),
                message: Some("fix".to_owned()),
                diff_contains: Some("TODO".to_owned()),
                max_count: Some(7),
                hide_merges: true,
            },
            ..BrowseFilter::default()
        });
        let query = &params["filter"];
        assert_eq!(query["sinceUnixMs"], json!(1_700_000_000_000_i64));
        assert_eq!(query["untilUnixMs"], json!(1_800_000_000_000_i64));
        assert_eq!(query["author"], json!("Ann"));
        assert_eq!(query["committer"], json!("Bob"));
        assert_eq!(query["messagePattern"], json!("fix"));
        assert_eq!(query["diffContainsPattern"], json!("TODO"));
        assert_eq!(query["maxCount"], json!(7));
        assert_eq!(query["showMerges"], json!(false));
    }

    /// Spec: only a set field is sent, and merges are hidden only when asked (`showMerges: false`, never `true`).
    #[test]
    fn an_unset_advanced_filter_adds_nothing() {
        let query = &load_params(&BrowseFilter::default())["filter"];
        for key in [
            "sinceUnixMs",
            "untilUnixMs",
            "author",
            "committer",
            "messagePattern",
            "diffContainsPattern",
            "showMerges",
        ] {
            assert!(query.get(key).is_none(), "{key} was sent");
        }
        assert_eq!(query["maxCount"], json!(1000));
    }

    /// Spec `toRevisionFilter`: "Show only first parent" is the `firstParentOnly` flag.
    #[test]
    fn first_parent_only_is_passed_through() {
        let params = load_params(&BrowseFilter {
            first_parent_only: true,
            ..BrowseFilter::default()
        });
        assert_eq!(params["filter"]["firstParentOnly"], json!(true));
        assert_eq!(params["filter"]["allBranches"], json!(true));
    }
}
