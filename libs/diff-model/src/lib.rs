//! L1 library diff-model: the diff line model and the line/hunk patch builder (architect §4.3 `features/diff` and
//! `features/patches`). Ported: $SRC packages/core/src/features/{diff,patches}/*. Pure: nothing here runs git.

mod diff_line_model;
mod patch_builder;

pub use diff_line_model::{
    count_diff_changes, parse_unified_diff, DiffChangeCounts, DiffHunk, DiffLine, DiffLineKind, ParsedDiff,
};
pub use patch_builder::{build_partial_patch, BuildPartialPatchOptions};
