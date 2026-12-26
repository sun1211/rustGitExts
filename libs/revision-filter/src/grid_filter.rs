//! The revision grid's default query, defined once ($SRC docs/plan/04-performance R4-02). Ported: $SRC
//! `features/revision-filter/grid-filter.ts`.
//!
//! The main process reads the first page of history while the window is still loading, and the UI's first request
//! must reach that same open `git log`: both ask for the same query, so both build the same filter from here.

use crate::filter::RevisionFilter;

/// Rows per page of the grid: the first request asks for this many, and "load more" adds this many.
pub const GRID_PAGE_SIZE: u64 = 1000;

/// What the grid asks for before the user has filtered anything: every branch, merges included, previews of the
/// messages (the full message is read for the selected commit only).
pub fn default_grid_revision_filter(page_size: u64) -> RevisionFilter {
    RevisionFilter {
        all_branches: Some(true),
        first_parent_only: Some(false),
        max_count: Some(page_size),
        preview_bodies: Some(true),
        ..RevisionFilter::default()
    }
}
