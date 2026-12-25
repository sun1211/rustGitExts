//! L1 library `graph`: revision graph lane layout (architect §4.3 `features/graph`).
//! Ported: $SRC packages/core/src/features/graph/*.
//!
//! Deviations from `$SRC`: commit ids are plain strings in [`GraphCommit`] (the layout only compares them, and the
//! `$SRC` tests use ids that are not 40-hex), rows are shared as `Arc<GraphRow>` so "the very same row object" (the
//! incremental reuse contract) is `Arc::ptr_eq`, and the incremental decorations hand out borrowed views instead of
//! closures.

pub mod branch_family;
pub mod commit;
pub mod decorations;
pub mod layout;
pub mod relatives;
pub mod spans;

pub use branch_family::{classify_branch_family, BranchFamily, BRANCH_FAMILIES};
pub use commit::GraphCommit;
pub use decorations::{GraphDecorations, GraphDecorationsInput, IncrementalGraphDecorations};
pub use layout::{
    layout_revision_graph, GraphLayoutOptions, GraphRow, GraphShape, IncrementalGraphLayout,
    DEFAULT_GRAPH_COLOR_COUNT,
};
pub use relatives::{
    compute_graph_highlight, compute_relatives, copy_highlight_state, create_highlight_state,
    find_head_object_id, highlight_row, GraphRowHighlight, HighlightState,
};
pub use spans::{
    compute_graph_spans, GraphRowSpans, GraphSpan, GraphSpanGap, GraphSpanKind, GraphSpanLayout,
    GraphSpanOptions, DEFAULT_MAX_LANES_PER_ROW,
};
