//! The branch part of the browse window's filter and the history query it makes (spec `browse-types.ts`
//! `BrowseFilterState`, `to-revision-filter.ts`, `branch-popover.tsx`). The text filter, the path filter and the advanced
//! dialog's patterns are other cards.

use serde_json::{json, Value};

/// Which branches feed the grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Branches {
    #[default]
    All,
    Current,
    Filtered,
}

/// The filter state the branch popover edits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BrowseFilter {
    pub branches: Branches,
    /// The branch name or pattern of the "Filtered branches" scope.
    pub branch_filter: String,
    pub show_reflog: bool,
    pub first_parent_only: bool,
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
