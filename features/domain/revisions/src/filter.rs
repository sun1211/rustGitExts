//! The wire shape of a history filter and its mapping to `git log` options.
//! Ported: `$SRC` `features/revision-filter/filter.ts` is the logic (in the `revision-filter` library); this file only
//! gives it a serde shape and maps its `LogQuery` to the commands library's `LogOptions`.

use gx_git_commands::commands::read::LogOptions;
use gx_revision_filter::{build_log_options_from_filter, RevisionFilter};
use serde::{Deserialize, Serialize};

/// What the user filtered the history by (camelCase on the wire, every field optional).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FilterParams {
    /// Branch/ref names or revision-range expressions; empty = current branch/HEAD.
    pub revisions: Option<Vec<String>>,
    /// Every branch (`--all`).
    pub all_branches: Option<bool>,
    /// Paths the history is scoped to.
    pub paths: Option<Vec<String>>,
    /// Follow one file across renames.
    pub follow: Option<bool>,
    /// `--author`.
    pub author: Option<String>,
    /// `--committer`.
    pub committer: Option<String>,
    /// `--grep`.
    pub message_pattern: Option<String>,
    /// `-G`.
    pub diff_contains_pattern: Option<String>,
    /// `--regexp-ignore-case`.
    pub ignore_case: Option<bool>,
    /// `--extended-regexp`.
    pub extended_regexp: Option<bool>,
    /// `--since`, milliseconds since the epoch.
    pub since_unix_ms: Option<i64>,
    /// `--until`, milliseconds since the epoch.
    pub until_unix_ms: Option<i64>,
    /// `--first-parent`.
    pub first_parent_only: Option<bool>,
    /// `false` hides merge commits.
    pub show_merges: Option<bool>,
    /// The page size; none reads the whole history.
    pub max_count: Option<u64>,
    /// Trim each message to a short preview.
    pub preview_bodies: Option<bool>,
}

/// What `revisions.load` takes: the filter (its `maxCount` is the page size).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LoadParams {
    /// The filter.
    pub filter: FilterParams,
}

impl From<&FilterParams> for RevisionFilter {
    fn from(f: &FilterParams) -> Self {
        Self {
            revisions: f.revisions.clone(),
            all_branches: f.all_branches,
            paths: f.paths.clone(),
            follow: f.follow,
            author: f.author.clone(),
            committer: f.committer.clone(),
            message_pattern: f.message_pattern.clone(),
            diff_contains_pattern: f.diff_contains_pattern.clone(),
            ignore_case: f.ignore_case,
            extended_regexp: f.extended_regexp,
            since_unix_ms: f.since_unix_ms,
            until_unix_ms: f.until_unix_ms,
            first_parent_only: f.first_parent_only,
            show_merges: f.show_merges,
            max_count: f.max_count,
            preview_bodies: f.preview_bodies,
        }
    }
}

/// The `git log` options a filter decides (without the page size), the page size, whether it is a preview query, and
/// the key that names the query: every option but `max_count`, so a "load more" that only grows the page finds its
/// open `git log`. A preview query and a full one never share a stream.
pub fn query_of(filter: &FilterParams) -> (LogOptions, Option<usize>, bool, String) {
    let query = build_log_options_from_filter(&filter.into());
    let preview = filter.preview_bodies == Some(true);
    let max_count = query.max_count.and_then(|n| usize::try_from(n).ok());
    let options = LogOptions {
        extra_args: query.extra_args,
        max_count: query.max_count,
        skip: None,
        first_parent_only: query.first_parent_only == Some(true),
        topo_order: query.topo_order,
        paths: query.paths.unwrap_or_default(),
        follow: query.follow == Some(true),
    };
    let key = format!(
        "{:?}|{}|{}|{}|{:?}|{}|preview={preview}",
        options.extra_args,
        options.first_parent_only,
        options.topo_order,
        options.follow,
        options.paths,
        "log"
    );
    (options, max_count, preview, key)
}
