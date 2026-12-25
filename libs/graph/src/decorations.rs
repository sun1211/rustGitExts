//! Everything the revision grid draws on top of the lane layout, kept up to date incrementally as the history grows:
//! the wide lane changes spread over rows (`compute_graph_spans`), the active-branch highlight, the widest row and each
//! commit's row. Ported: $SRC packages/core/src/features/graph/decorations.ts.
//!
//! Rows a new layout keeps (the very same `Arc<GraphRow>`s, see `IncrementalGraphLayout`) are not worked out again: only
//! a short stretch before the first changed row is redone, because a span reaches at most a few rows. The result is
//! always exactly what the full computations give.

use crate::commit::GraphCommit;
use crate::layout::GraphRow;
use crate::relatives::{
    copy_highlight_state, create_highlight_state, highlight_row, GraphRowHighlight, HighlightState,
};
use crate::spans::{
    compute_graph_spans, GraphRowSpans, GraphSpan, GraphSpanGap, GraphSpanLayout, GraphSpanOptions,
    DEFAULT_MAX_LANES_PER_ROW,
};
use std::collections::HashMap;
use std::sync::Arc;

pub struct GraphDecorationsInput<'a> {
    /// The commits of `layout`, row for row.
    pub commits: &'a [GraphCommit],
    pub layout: &'a [Arc<GraphRow>],
    /// The checked-out commit: it and its ancestors are the highlighted "relatives".
    pub head_id: Option<&'a str>,
    /// Work out the highlight at all (the "draw non relatives gray" option).
    pub highlight: bool,
    /// The renderer's own rows above HEAD (see `GraphSpanOptions::gap`).
    pub gap: Option<GraphSpanGap>,
}

/// The result of one update, borrowed from the decorations; valid until the next `update`.
pub struct GraphDecorations<'a> {
    pub spans: &'a GraphSpanLayout,
    /// Row for row with the layout; `None` when not asked for, or HEAD is not loaded (then nothing is dimmed).
    pub highlights: Option<&'a [GraphRowHighlight]>,
    /// Lanes the widest row needs: its own lane, every lane it passes, joins or bends to.
    pub lane_count: usize,
    row_of: &'a HashMap<String, usize>,
}

impl GraphDecorations<'_> {
    /// The row of a commit in the layout.
    pub fn index_of(&self, object_id: &str) -> Option<usize> {
        self.row_of.get(object_id).copied()
    }
}

/// How often (in rows) the highlight pass saves its state, so an update can resume close to its first changed row.
const HIGHLIGHT_CHECKPOINT_EVERY: usize = 256;

#[derive(Clone, Debug)]
struct HighlightCheckpoint {
    index: usize,
    state: HighlightState,
}

#[derive(Clone, Debug)]
pub struct IncrementalGraphDecorations {
    max_lanes_per_row: usize,
    layout: Vec<Arc<GraphRow>>,
    gap: Option<GraphSpanGap>,
    spans: GraphSpanLayout,
    /// `lane_count_up_to[i]`: lanes needed by rows `0..=i`.
    lane_count_up_to: Vec<usize>,
    row_of: HashMap<String, usize>,
    highlight_head: Option<String>,
    highlights: Option<Vec<GraphRowHighlight>>,
    /// How many relative rows (or HEAD itself) made each commit a relative; a commit is one while above 0.
    relative_counts: HashMap<String, usize>,
    /// The parents each row made relatives (only rows that are relatives themselves add any).
    relative_adds: Vec<Option<Vec<String>>>,
    checkpoints: Vec<HighlightCheckpoint>,
    is_first: bool,
}

impl Default for IncrementalGraphDecorations {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_LANES_PER_ROW)
    }
}

impl IncrementalGraphDecorations {
    pub fn new(max_lanes_per_row: usize) -> Self {
        Self {
            max_lanes_per_row,
            layout: Vec::new(),
            gap: None,
            spans: GraphSpanLayout::default(),
            lane_count_up_to: Vec::new(),
            row_of: HashMap::new(),
            highlight_head: None,
            highlights: None,
            relative_counts: HashMap::new(),
            relative_adds: Vec::new(),
            checkpoints: Vec::new(),
            is_first: true,
        }
    }

    /// The highlights of the last update, row for row; empty when there are none.
    pub fn highlights(&self) -> &[GraphRowHighlight] {
        self.highlights.as_deref().unwrap_or_default()
    }

    /// The row of a commit in the last update's layout.
    pub fn index_of(&self, object_id: &str) -> Option<usize> {
        self.row_of.get(object_id).copied()
    }

    /// The spans of the last update.
    pub fn spans(&self) -> &GraphSpanLayout {
        &self.spans
    }

    /// The lanes the widest row of the last update needs; 0 without rows.
    pub fn lane_count(&self) -> usize {
        self.lane_count_up_to.last().copied().unwrap_or(0)
    }

    pub fn update(&mut self, input: &GraphDecorationsInput<'_>) -> GraphDecorations<'_> {
        let commits = input.commits;
        self.update_with(input, |index| commits.get(index).cloned())
    }

    /// [`Self::update`] for commits that are kept in another form: `commit_at` is asked for the changed rows only, and `input.commits` is
    /// not read.
    pub fn update_with(
        &mut self,
        input: &GraphDecorationsInput<'_>,
        commit_at: impl Fn(usize) -> Option<GraphCommit>,
    ) -> GraphDecorations<'_> {
        let layout = input.layout;
        let is_same_gap_as_before = !self.is_first && self.gap == input.gap;
        // Rows kept from the last update: the same layout row objects in the same places.
        let kept = if is_same_gap_as_before {
            count_same_rows(&self.layout, layout)
        } else {
            0
        };
        self.update_row_index(layout, kept);
        self.update_lane_counts(layout, kept);
        let spans_from = self.update_spans(layout, input.gap, kept);
        self.update_highlights(input, commit_at, kept.min(spans_from));
        self.layout = layout.to_vec();
        self.gap = input.gap;
        self.is_first = false;
        GraphDecorations {
            spans: &self.spans,
            highlights: self.highlights.as_deref(),
            lane_count: layout
                .len()
                .checked_sub(1)
                .and_then(|last| self.lane_count_up_to.get(last))
                .copied()
                .unwrap_or(0),
            row_of: &self.row_of,
        }
    }

    fn update_row_index(&mut self, layout: &[Arc<GraphRow>], kept: usize) {
        for index in kept..self.layout.len() {
            let id = &self.layout[index].object_id;
            // Only if no kept row holds it (ids are unique, so this is the dropped row's own entry).
            if self.row_of.get(id) == Some(&index) {
                self.row_of.remove(id);
            }
        }
        for (index, row) in layout.iter().enumerate().skip(kept) {
            self.row_of.insert(row.object_id.clone(), index);
        }
    }

    fn update_lane_counts(&mut self, layout: &[Arc<GraphRow>], kept: usize) {
        self.lane_count_up_to.truncate(kept);
        let mut count = kept
            .checked_sub(1)
            .and_then(|last| self.lane_count_up_to.get(last))
            .copied()
            .unwrap_or(0);
        for row in layout.iter().skip(kept) {
            count = count.max(lanes_of(row));
            self.lane_count_up_to.push(count);
        }
    }

    /// Spans of the rows from a little before the first changed row on, laid out again over a window that starts far
    /// enough back that every span reaching those rows is inside it. Returns the first row whose spans may have changed.
    fn update_spans(&mut self, layout: &[Arc<GraphRow>], gap: Option<GraphSpanGap>, kept: usize) -> usize {
        // A span crosses at most this many rows: one per `max_lanes_per_row` lanes, across the widest row.
        let widest = layout
            .len()
            .checked_sub(1)
            .and_then(|last| self.lane_count_up_to.get(last))
            .copied()
            .unwrap_or(0);
        let reach = widest.div_ceil(self.max_lanes_per_row) + 1;
        // Rows whose spans can involve a changed row, and the rows a window needs before them to see every span (and
        // the start of every line a join follows back) that reaches them. Signed: it may fall below row 0.
        let from = kept.saturating_sub(3 * reach + 8);
        let window_start = i64::try_from(from).unwrap_or(0) - i64::try_from(2 * reach + 8).unwrap_or(0);
        // The pseudo rows' gap shifts every drawn position below it: only a window wholly below it (and clear of the
        // spans crossing it) is laid out on its own.
        let is_gap_clear = gap.is_none_or(|g| {
            i64::try_from(g.before_row + g.rows + 2 * reach + 8).unwrap_or(i64::MAX) < window_start
        });
        if kept == 0 || window_start <= 0 || !is_gap_clear {
            self.spans = compute_graph_spans(
                layout,
                &GraphSpanOptions {
                    max_lanes_per_row: self.max_lanes_per_row,
                    gap,
                },
            );
            return 0;
        }
        let window_start = usize::try_from(window_start).unwrap_or(0);
        let window = compute_graph_spans(
            &layout[window_start..],
            &GraphSpanOptions {
                max_lanes_per_row: self.max_lanes_per_row,
                gap: None,
            },
        );
        // Window rows and drawn positions back to the whole layout's (every window row sits below the gap).
        let row_shift = window_start;
        let y_shift = window_start + gap.map_or(0, |g| g.rows);
        let mut moved: HashMap<*const GraphSpan, Arc<GraphSpan>> = HashMap::new();
        let mut rows: Vec<GraphRowSpans> = self.spans.rows[..from.min(self.spans.rows.len())].to_vec();
        // To the window's own end, which can be one past the last row (an edge out of the last loaded commit into a
        // lane it opens lands there), exactly as the whole computation gives it.
        for index in from..window_start + window.rows.len() {
            let entry = window.rows.get(index - window_start);
            rows.push(move_row_spans(entry, row_shift, y_shift, &mut moved));
        }
        self.spans = GraphSpanLayout {
            rows,
            gap: self.spans.gap.clone(),
        };
        from
    }

    /// The highlight from row `changed_from` on (earlier rows and their flags are unchanged).
    fn update_highlights(
        &mut self,
        input: &GraphDecorationsInput<'_>,
        commit_at: impl Fn(usize) -> Option<GraphCommit>,
        changed_from: usize,
    ) {
        let layout = input.layout;
        let head_row = input.head_id.and_then(|h| self.row_of.get(h).copied());
        // Off, or HEAD not loaded: nothing to dim against.
        let (true, Some(head_id), Some(_)) = (input.highlight, input.head_id, head_row) else {
            self.reset_highlights(None);
            return;
        };
        // Another HEAD (or none before): the relatives are other commits from the start.
        let mut from = changed_from;
        if self.highlights.is_none() || self.highlight_head.as_deref() != Some(head_id) {
            self.reset_highlights(Some(head_id));
            from = 0;
        }
        let (resume_index, mut state) = self.resume_highlights(from);
        let mut highlights: Vec<GraphRowHighlight> = self
            .highlights
            .take()
            .unwrap_or_default()
            .into_iter()
            .take(resume_index)
            .collect();
        // `index` is the row number itself (checkpoints, parallel per-row arrays), not just a subscript into `layout`.
        #[allow(clippy::needless_range_loop)]
        for index in resume_index..layout.len() {
            if index % HIGHLIGHT_CHECKPOINT_EVERY == 0 {
                self.checkpoints.push(HighlightCheckpoint {
                    index,
                    state: copy_highlight_state(&state),
                });
            }
            let commit = commit_at(index);
            let is_relative = commit
                .as_ref()
                .is_some_and(|c| self.relative_counts.get(&c.object_id).copied().unwrap_or(0) > 0);
            // A relative's parents are relatives too (children come before parents, so one pass finds them all).
            let added: Option<Vec<String>> = if is_relative {
                Some(commit.map(|c| c.parent_ids).unwrap_or_default())
            } else {
                None
            };
            for parent in added.iter().flatten() {
                *self.relative_counts.entry(parent.clone()).or_insert(0) += 1;
            }
            if self.relative_adds.len() <= index {
                self.relative_adds.resize(index + 1, None);
            }
            self.relative_adds[index] = added;
            highlights.push(highlight_row(
                &mut state,
                &layout[index],
                index,
                is_relative,
                Some(&self.spans),
            ));
        }
        self.highlights = Some(highlights);
    }

    /// Drops what rows from `from` on contributed, and returns the latest saved state at or before it.
    fn resume_highlights(&mut self, from: usize) -> (usize, HighlightState) {
        let mut checkpoints = std::mem::take(&mut self.checkpoints);
        checkpoints.retain(|c| c.index <= from);
        let resume = checkpoints.last();
        let index = resume.map_or(0, |c| c.index);
        let state = resume.map_or_else(create_highlight_state, |c| copy_highlight_state(&c.state));
        // Forget the relatives the dropped rows made.
        for row in index..self.relative_adds.len() {
            for parent in self.relative_adds[row].iter().flatten() {
                let count = self.relative_counts.get(parent).copied().unwrap_or(0);
                if count > 1 {
                    self.relative_counts.insert(parent.clone(), count - 1);
                } else {
                    self.relative_counts.remove(parent);
                }
            }
        }
        self.relative_adds.truncate(index);
        checkpoints.retain(|c| c.index < index);
        self.checkpoints = checkpoints;
        (index, state)
    }

    fn reset_highlights(&mut self, head_id: Option<&str>) {
        self.highlight_head = head_id.map(str::to_string);
        self.highlights = head_id.map(|_| Vec::new());
        self.relative_counts.clear();
        self.relative_adds.clear();
        self.checkpoints.clear();
        if let Some(head) = head_id {
            // HEAD is a relative by definition, whatever row it sits in.
            self.relative_counts.insert(head.to_string(), 1);
        }
    }
}

/// How many leading rows of `next` are the very same objects as `previous`'s.
fn count_same_rows(previous: &[Arc<GraphRow>], next: &[Arc<GraphRow>]) -> usize {
    previous
        .iter()
        .zip(next)
        .take_while(|(a, b)| Arc::ptr_eq(a, b))
        .count()
}

/// Lanes one row needs: its own, the ones it passes or joins, and the ones its edges go to.
fn lanes_of(row: &GraphRow) -> usize {
    row.parent_lanes
        .iter()
        .chain(&row.join_lanes)
        .fold(row.lane_count.max(row.lane + 1), |count, lane| {
            count.max(lane + 1)
        })
}

/// One window row moved back into the whole layout's row numbers and drawn positions (shared spans are moved once).
fn move_row_spans(
    entry: Option<&GraphRowSpans>,
    row_shift: usize,
    y_shift: usize,
    moved: &mut HashMap<*const GraphSpan, Arc<GraphSpan>>,
) -> GraphRowSpans {
    let Some(entry) = entry else {
        return GraphRowSpans::default();
    };
    if entry.spans.is_empty() {
        return entry.clone();
    }
    let spans = entry
        .spans
        .iter()
        .map(|span| {
            Arc::clone(moved.entry(Arc::as_ptr(span)).or_insert_with(|| {
                Arc::new(GraphSpan {
                    from_row: span.from_row + row_shift,
                    to_row: span.to_row + row_shift,
                    from_y: span.from_y + y_shift,
                    to_y: span.to_y + y_shift,
                    ..(**span).clone()
                })
            }))
        })
        .collect();
    GraphRowSpans {
        spans,
        ..entry.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{
        layout_revision_graph, GraphLayoutOptions, IncrementalGraphLayout, DEFAULT_GRAPH_COLOR_COUNT,
    };
    use crate::relatives::{compute_graph_highlight, compute_relatives};

    /// The TS test's history generator: a main line and up to `branches` open feature branches forking from it and
    /// merging back (a deterministic LCG for a seed), newest first as `git log` prints it.
    fn history(total: usize, branches: usize, seed: u64) -> Vec<GraphCommit> {
        let mut state = seed;
        // 1. `(state * 1103515245 + 12345) & 0x7fffffff` in 64-bit (no overflow: state < 2^31).
        let mut random = move || -> f64 {
            state = (state * 1_103_515_245 + 12_345) & 0x7fff_ffff;
            state as f64 / 2_147_483_647.0
        };
        let mut created: Vec<GraphCommit> = Vec::new();
        let commit = |created: &mut Vec<GraphCommit>, parents: &[String]| -> String {
            let id = format!("{seed:x}{:x}", created.len());
            let refs: Vec<&str> = parents.iter().map(String::as_str).collect();
            created.push(GraphCommit::new(&id, &refs));
            id
        };
        let mut main = commit(&mut created, &[]);
        let mut open: Vec<String> = Vec::new();
        while created.len() < total {
            let roll = random();
            if open.len() < branches && roll < 0.15 {
                open.push(main.clone());
            } else if !open.is_empty() && roll < 0.3 {
                let index = (random() * open.len() as f64).floor() as usize;
                main = commit(&mut created, &[main.clone(), open[index].clone()]);
                open.remove(index);
            } else if !open.is_empty() && roll < 0.8 {
                let index = (random() * open.len() as f64).floor() as usize;
                open[index] = commit(&mut created, &[open[index].clone()]);
            } else {
                main = commit(&mut created, &[main.clone()]);
            }
        }
        created.reverse();
        created
    }

    const CASES: [(usize, usize, u64); 3] = [(900, 3, 1), (1400, 12, 2), (1600, 40, 3)];

    fn full(page: &[GraphCommit], priority: Option<&str>) -> Vec<Arc<GraphRow>> {
        layout_revision_graph(
            page,
            DEFAULT_GRAPH_COLOR_COUNT,
            &GraphLayoutOptions {
                priority_id: priority.map(str::to_string),
            },
        )
    }

    // Ported: $SRC test/features/graph/incremental.test.ts
    #[test]
    fn graph_incremental_layout_grows_exactly_like_a_full_layout() {
        for (total, _branches, seed) in CASES {
            let revisions = history(total, _branches, seed);
            let priorities = [
                Some(revisions[0].object_id.clone()),
                Some(revisions[total * 7 / 10].object_id.clone()),
                None,
            ];
            for priority in priorities {
                let mut layout = IncrementalGraphLayout::new(DEFAULT_GRAPH_COLOR_COUNT);
                let options = GraphLayoutOptions {
                    priority_id: priority.clone(),
                };
                let mut previous: Vec<Arc<GraphRow>> = Vec::new();
                let mut count = 200;
                while count <= total {
                    let page = &revisions[..count];
                    let rows = layout.layout(page, &options);
                    assert_eq!(rows, full(page, priority.as_deref()), "{seed} {count}");
                    // Rows kept from the previous page are the very same objects.
                    if priority.as_deref() == Some(revisions[0].object_id.as_str()) && !previous.is_empty() {
                        assert!(Arc::ptr_eq(&rows[0], &previous[0]));
                    }
                    previous = rows;
                    count += 200;
                }
            }
        }
    }

    #[test]
    fn graph_incremental_layout_starts_over_for_another_history_a_shorter_one_or_another_head() {
        let revisions = history(600, 6, 4);
        let mut layout = IncrementalGraphLayout::new(DEFAULT_GRAPH_COLOR_COUNT);
        let opts = |id: &str| GraphLayoutOptions {
            priority_id: Some(id.to_string()),
        };
        layout.layout(&revisions, &opts(&revisions[0].object_id));
        let other = history(300, 6, 5);
        let head = other[0].object_id.clone();
        assert_eq!(layout.layout(&other, &opts(&head)), full(&other, Some(&head)));
        assert_eq!(
            layout.layout(&other[..100], &opts(&head)),
            full(&other[..100], Some(&head))
        );
        let mid = other[50].object_id.clone();
        assert_eq!(layout.layout(&other, &opts(&mid)), full(&other, Some(&mid)));
    }

    #[test]
    fn graph_incremental_decorations_match_the_full_spans_highlight_and_widths_on_every_page() {
        for (total, branches, seed) in CASES {
            let revisions = history(total, branches, seed);
            let head = revisions[3].object_id.clone();
            for with_gap in [false, true] {
                let mut layout = IncrementalGraphLayout::new(DEFAULT_GRAPH_COLOR_COUNT);
                let mut decorations = IncrementalGraphDecorations::default();
                let opts = GraphLayoutOptions {
                    priority_id: Some(head.clone()),
                };
                let mut count = 150;
                while count <= total {
                    let page = &revisions[..count];
                    let rows = layout.layout(page, &opts);
                    let gap = with_gap.then(|| GraphSpanGap {
                        before_row: 3,
                        rows: 2,
                        lane: rows[3].lane + 1,
                    });
                    let result = decorations.update(&GraphDecorationsInput {
                        commits: page,
                        layout: &rows,
                        head_id: Some(&head),
                        highlight: true,
                        gap,
                    });
                    let spans = compute_graph_spans(
                        &rows,
                        &GraphSpanOptions {
                            gap,
                            ..GraphSpanOptions::default()
                        },
                    );
                    assert_eq!(result.spans, &spans, "spans {seed} {count} {with_gap}");
                    let expected = compute_graph_highlight(
                        page,
                        &rows,
                        compute_relatives(page, Some(&head)).as_ref(),
                        Some(&spans),
                    );
                    assert_eq!(
                        result.highlights,
                        Some(expected.as_slice()),
                        "highlight {seed} {count}"
                    );
                    let lanes = rows
                        .iter()
                        .map(|r| {
                            let parent_max = r.parent_lanes.iter().map(|l| l + 1).max().unwrap_or(0);
                            r.lane_count.max(r.lane + 1).max(parent_max)
                        })
                        .max()
                        .unwrap_or(0);
                    assert_eq!(result.lane_count, lanes);
                    assert_eq!(result.index_of(&rows[count - 1].object_id), Some(count - 1));
                    count += 150;
                }
            }
        }
    }

    #[test]
    fn graph_incremental_decorations_dim_nothing_while_head_is_not_loaded_or_highlight_is_off() {
        let revisions = history(500, 5, 6);
        let rows = full(&revisions, None);
        let mut decorations = IncrementalGraphDecorations::default();
        let unknown = "f".repeat(40);
        let none = decorations
            .update(&GraphDecorationsInput {
                commits: &revisions,
                layout: &rows,
                head_id: Some(&unknown),
                highlight: true,
                gap: None,
            })
            .highlights
            .is_none();
        assert!(none);
        let off = decorations
            .update(&GraphDecorationsInput {
                commits: &revisions,
                layout: &rows,
                head_id: Some(&revisions[0].object_id),
                highlight: false,
                gap: None,
            })
            .highlights
            .is_none();
        assert!(off);
    }

    // Edge: empty history; a page boundary that falls inside a merge (parents arrive on the next page).
    #[test]
    fn graph_incremental_edge_empty_history_and_page_boundary_inside_a_merge() {
        let mut decorations = IncrementalGraphDecorations::default();
        let empty = decorations.update(&GraphDecorationsInput {
            commits: &[],
            layout: &[],
            head_id: None,
            highlight: true,
            gap: None,
        });
        assert_eq!((empty.spans.rows.len(), empty.lane_count), (0, 0));
        let commits = vec![
            GraphCommit::new("m", &["a", "b"]),
            GraphCommit::new("a", &["r"]),
            GraphCommit::new("b", &["r"]),
            GraphCommit::new("r", &[]),
        ];
        let mut layout = IncrementalGraphLayout::new(DEFAULT_GRAPH_COLOR_COUNT);
        let opts = GraphLayoutOptions::default();
        // The first page ends right after the merge: both its parents are still to come.
        assert_eq!(layout.layout(&commits[..1], &opts), full(&commits[..1], None));
        assert_eq!(layout.layout(&commits[..3], &opts), full(&commits[..3], None));
        assert_eq!(layout.layout(&commits, &opts), full(&commits, None));
    }
}
