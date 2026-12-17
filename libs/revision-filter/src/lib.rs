//! L1 library revision-filter: the revision filter model and the `git log` options built from it (architect §4.3
//! `features/revision-filter`). Ported: $SRC packages/core/src/features/revision-filter/*.
//!
//! Pure: no git is run here. The kernel hands the built [`LogQuery`] to `gx-git-commands`' `log`.

mod filter;
mod grid_filter;
mod text_pattern;

pub use filter::{build_log_options_from_filter, LogQuery, RevisionFilter};
pub use grid_filter::{default_grid_revision_filter, GRID_PAGE_SIZE};
pub use text_pattern::{
    build_text_pattern, escape_for_extended_regex, is_default_text_match, TextMatchOptions,
    DEFAULT_TEXT_MATCH,
};
