//! Spreads wide lane changes over several rows. Ported: $SRC packages/core/src/features/graph/spans.ts.
//!
//! `layout_revision_graph` changes lanes in a single row: an edge leaves its commit and reaches the target lane one row
//! further down, and a line joining a commit from beside it bends into the node within that row. When the target is
//! many lanes away that squeezes the whole horizontal distance into one row height. This pass lets such a lane change
//! take about one row per `max_lanes_per_row` lanes, so it can be drawn as one smooth S-curve, while short hops keep
//! their single-row bend. A span only takes rows it can have to itself: it stops before any row where its target lane
//! is busy and shortens until it passes clear of every node on its way. The renderer may insert rows of its own (the
//! uncommitted pseudo rows, `GraphSpanOptions::gap`); spans cross them like any row, measured in drawn rows.

use crate::layout::GraphRow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphSpanKind {
    /// An edge of the commit at `from_row`.
    Edge,
    /// A line ending at the commit at `to_row` (one of its `join_lanes`).
    Join,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GraphSpan {
    pub kind: GraphSpanKind,
    pub from_row: usize,
    pub from_lane: usize,
    pub to_row: usize,
    pub to_lane: usize,
    /// Drawn row positions of the start and end (row index, plus the gap rows above it).
    pub from_y: usize,
    pub to_y: usize,
    /// Colour slot of the line.
    pub color: usize,
    /// `Edge`: index in `rows[from_row].parent_lanes`. `Join`: index in `rows[to_row].join_lanes`.
    pub index: usize,
}

/// What one row must draw differently because of the spans crossing it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphRowSpans {
    /// Spans that cross this row (`from_row <= row <= to_row`); the row draws its slice of each.
    pub spans: Vec<Arc<GraphSpan>>,
    /// This row's own edges (indexes into `parent_lanes`) drawn by a span instead of the one-row bend.
    pub held_edges: Vec<usize>,
    /// Edges of the row above (indexes into its `parent_lanes`) whose arrival half is drawn by a span.
    pub held_arrivals: Vec<usize>,
    /// `join_lanes` of this row drawn by a span instead of the in-row join curve.
    pub held_joins: Vec<usize>,
    /// Lanes with no vertical line at all in this row: a span is carrying the line across instead.
    pub hidden_lanes: Vec<usize>,
    /// Lanes whose vertical line starts at the row's centre (a span lands there).
    pub top_cut_lanes: Vec<usize>,
    /// Lanes whose vertical line stops at the row's centre (a span leaves from there).
    pub bottom_cut_lanes: Vec<usize>,
}

#[derive(Clone, Copy, Debug)]
pub struct GraphSpanOptions {
    /// Lanes a curve may cross per row; lane changes this short or shorter stay single-row bends.
    pub max_lanes_per_row: usize,
    /// Extra rows the renderer draws right above `before_row` (the uncommitted pseudo rows, whose dots sit in `lane`).
    pub gap: Option<GraphSpanGap>,
}

impl Default for GraphSpanOptions {
    fn default() -> Self {
        Self {
            max_lanes_per_row: DEFAULT_MAX_LANES_PER_ROW,
            gap: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GraphSpanGap {
    pub before_row: usize,
    pub rows: usize,
    pub lane: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphSpanLayout {
    /// Per layout row.
    pub rows: Vec<GraphRowSpans>,
    /// For each of the gap's rows (only `spans` and `hidden_lanes` apply there).
    pub gap: GraphRowSpans,
}

pub const DEFAULT_MAX_LANES_PER_ROW: usize = 2;

/// A span passing closer than this (in lanes) to a node would look like it belongs to it.
const NODE_CLEARANCE: f64 = 0.7;
/// How far above/below a node's centre (in rows) the clearance is checked: roughly the dot's size.
const NODE_REACH: f64 = 0.35;
const CURVE_SAMPLES: usize = 48;

/// Computes the spans of `rows`.
pub fn compute_graph_spans(rows: &[Arc<GraphRow>], options: &GraphSpanOptions) -> GraphSpanLayout {
    let max_lanes_per_row = options.max_lanes_per_row;
    let gap = options.gap;
    // Drawn position of a row: its index plus the gap rows above it.
    let y_of = |row: usize| row + gap.filter(|g| row >= g.before_row).map_or(0, |g| g.rows);
    let crosses_gap = |from: usize, to: usize| gap.is_some_and(|g| from < g.before_row && to >= g.before_row);
    let mut gap_entry = GraphRowSpans::default();
    let mut per_row: Vec<GraphRowSpans> = vec![GraphRowSpans::default(); rows.len()];
    // Edge spans by source row and target lane, so a join can start where such a span lands.
    let mut edge_span_ends: HashMap<(usize, usize), usize> = HashMap::new();

    // 1. Edge spans: every wide edge of every row.
    for (from_row, row) in rows.iter().enumerate() {
        for (index, &to_lane) in row.parent_lanes.iter().enumerate() {
            let distance = to_lane.abs_diff(row.lane);
            // Short hops keep the single-row bend.
            if distance <= max_lanes_per_row {
                continue;
            }
            // The row right above the gap: the renderer bridges its lane changes across the gap itself.
            if gap.is_some_and(|g| from_row + 1 == g.before_row) {
                continue;
            }
            let opens_lane = !row.pass_through_lanes.contains(&to_lane);
            let desired = distance.div_ceil(max_lanes_per_row);
            let last_row = last_edge_row(rows, from_row, to_lane, opens_lane);
            let mut to_row = from_row + 1;
            while to_row < last_row && y_of(to_row) - y_of(from_row) < desired {
                to_row += 1;
            }
            while to_row > from_row + 1 && is_blocked(rows, &y_of, gap, from_row, row.lane, to_row, to_lane) {
                to_row -= 1;
            }
            if to_row <= from_row + 1 {
                continue;
            }
            let span = Arc::new(GraphSpan {
                kind: GraphSpanKind::Edge,
                from_row,
                from_lane: row.lane,
                to_row,
                to_lane,
                from_y: y_of(from_row),
                to_y: y_of(to_row),
                color: row.parent_colors.get(index).copied().unwrap_or(row.node_color),
                index,
            });
            add_span(&mut per_row, &mut gap_entry, &span, &crosses_gap);
            edge_span_ends.insert((from_row, to_lane), to_row);
            per_row[from_row].held_edges.push(index);
            at(&mut per_row, from_row + 1).held_arrivals.push(index);
            // A lane this edge opens has nothing in it until the curve gets there.
            if opens_lane {
                hide_between(
                    &mut per_row,
                    &mut gap_entry,
                    from_row,
                    to_row,
                    to_lane,
                    &crosses_gap,
                );
                at(&mut per_row, to_row).top_cut_lanes.push(to_lane);
            }
        }
    }

    // 2. Join spans: every line that ends at a commit from beside it.
    for (to_row, row) in rows.iter().enumerate() {
        for (index, &from_lane) in row.join_lanes.iter().enumerate() {
            let distance = from_lane.abs_diff(row.lane);
            let earliest = first_join_row(rows, to_row, from_lane, &edge_span_ends);
            let desired = distance.div_ceil(max_lanes_per_row).max(1);
            // Nothing to spread over (the line only arrived in this lane at this row): keep the in-row join.
            if earliest >= to_row {
                continue;
            }
            let mut from_row = to_row - 1;
            while from_row > earliest && y_of(to_row) - y_of(from_row) < desired {
                from_row -= 1;
            }
            while from_row < to_row - 1 && is_blocked(rows, &y_of, gap, from_row, from_lane, to_row, row.lane)
            {
                from_row += 1;
            }
            let span = Arc::new(GraphSpan {
                kind: GraphSpanKind::Join,
                from_row,
                from_lane,
                to_row,
                to_lane: row.lane,
                from_y: y_of(from_row),
                to_y: y_of(to_row),
                color: row.join_colors.get(index).copied().unwrap_or(row.node_color),
                index,
            });
            add_span(&mut per_row, &mut gap_entry, &span, &crosses_gap);
            per_row[to_row].held_joins.push(from_lane);
            hide_between(
                &mut per_row,
                &mut gap_entry,
                from_row,
                to_row,
                from_lane,
                &crosses_gap,
            );
            let start = &rows[from_row];
            // Starting at the lane's own commit: its straight edge down that lane is the span now.
            if start.lane == from_lane {
                for (edge, &lane) in start.parent_lanes.iter().enumerate() {
                    if lane == from_lane {
                        per_row[from_row].held_edges.push(edge);
                    }
                }
            } else {
                per_row[from_row].bottom_cut_lanes.push(from_lane);
            }
        }
    }

    GraphSpanLayout {
        rows: per_row,
        gap: gap_entry,
    }
}

/// The entry of `row`, growing the list when a span lands one past the last row (an edge out of the last commit into a
/// lane it opens).
fn at(per_row: &mut Vec<GraphRowSpans>, row: usize) -> &mut GraphRowSpans {
    if per_row.len() <= row {
        per_row.resize(row + 1, GraphRowSpans::default());
    }
    &mut per_row[row]
}

fn add_span(
    per_row: &mut Vec<GraphRowSpans>,
    gap_entry: &mut GraphRowSpans,
    span: &Arc<GraphSpan>,
    crosses_gap: &dyn Fn(usize, usize) -> bool,
) {
    for row in span.from_row..=span.to_row {
        at(per_row, row).spans.push(Arc::clone(span));
    }
    if crosses_gap(span.from_row, span.to_row) {
        gap_entry.spans.push(Arc::clone(span));
    }
}

/// Rows strictly between `from_row` and `to_row` (the gap included) where `lane` has no line of its own.
fn hide_between(
    per_row: &mut Vec<GraphRowSpans>,
    gap_entry: &mut GraphRowSpans,
    from_row: usize,
    to_row: usize,
    lane: usize,
    crosses_gap: &dyn Fn(usize, usize) -> bool,
) {
    for between in from_row + 1..to_row {
        at(per_row, between).hidden_lanes.push(lane);
    }
    if crosses_gap(from_row, to_row) {
        gap_entry.hidden_lanes.push(lane);
    }
}

/// The last row an edge from `from_row` into `lane` may end at: the parent's own node in that lane, the row before the
/// lane closes by joining a commit beside it, and, for a lane the edge opens, the row where another edge arrives in it.
fn last_edge_row(rows: &[Arc<GraphRow>], from_row: usize, lane: usize, opens_lane: bool) -> usize {
    // `row` is the row number returned (and offset by one), not only a subscript.
    #[allow(clippy::needless_range_loop)]
    for row in from_row + 1..rows.len() {
        let current = &rows[row];
        if current.lane == lane {
            return row;
        }
        if current.join_lanes.contains(&lane) {
            return row - 1;
        }
        if opens_lane && current.parent_lanes.contains(&lane) {
            return row + 1;
        }
    }
    rows.len().saturating_sub(1)
}

/// The earliest row a join into the commit at `to_row` may start from along `lane`: the lane's own commit, or the row
/// where its line arrived (where an edge span into it lands).
fn first_join_row(
    rows: &[Arc<GraphRow>],
    to_row: usize,
    lane: usize,
    edge_span_ends: &HashMap<(usize, usize), usize>,
) -> usize {
    for row in (0..to_row).rev() {
        let current = &rows[row];
        if current.lane == lane {
            return row;
        }
        // This row's own edge opened the lane: its line starts where that edge lands.
        if !current.pass_through_lanes.contains(&lane) {
            return edge_span_ends.get(&(row, lane)).copied().unwrap_or(row + 1);
        }
        // Another edge joined the lane from the row above: start no earlier than it lands.
        if row > 0 {
            let above = &rows[row - 1];
            if above.lane != lane && above.parent_lanes.contains(&lane) {
                return row.max(edge_span_ends.get(&(row - 1, lane)).copied().unwrap_or(row));
            }
        }
    }
    0
}

/// Whether the curve from (`from_lane`, `from_row`) to (`to_lane`, `to_row`) would pass too close to a node between.
fn is_blocked(
    rows: &[Arc<GraphRow>],
    y_of: &dyn Fn(usize) -> usize,
    gap: Option<GraphSpanGap>,
    from_row: usize,
    from_lane: usize,
    to_row: usize,
    to_lane: usize,
) -> bool {
    let start_y = y_of(from_row);
    let height = y_of(to_row) - start_y;
    // Lane of the node drawn at each row offset along the curve (`None`: none to keep clear of).
    let mut node_lanes: Vec<Option<usize>> = vec![None; height + 1];
    for row in from_row + 1..to_row {
        let offset = y_of(row) - start_y;
        if let Some(slot) = node_lanes.get_mut(offset) {
            *slot = rows.get(row).map(|r| r.lane);
        }
    }
    // The gap's own dots, when the curve crosses it.
    if let Some(g) = gap.filter(|g| from_row < g.before_row && to_row >= g.before_row) {
        for offset in 0..g.rows {
            if let Some(slot) = node_lanes.get_mut(g.before_row + offset - start_y) {
                *slot = Some(g.lane);
            }
        }
    }
    // The end row's own node is the target when it sits in `to_lane`; any other node there is in the way.
    let end = rows.get(to_row).map(|r| r.lane);
    if end != Some(to_lane) {
        node_lanes[height] = end;
    }
    is_near_any_node(from_lane, to_lane, height, &node_lanes)
}

/// Whether a sample of the curve comes within the clearance of a node. A sample can only be within `NODE_REACH`
/// (< half a row) of the one row offset nearest to it, so each sample is checked against that row's node alone.
fn is_near_any_node(from_lane: usize, to_lane: usize, height: usize, node_lanes: &[Option<usize>]) -> bool {
    let ys = curve_ys(height);
    let ease = curve_ease();
    for step in 0..=CURVE_SAMPLES {
        let y = ys[step];
        // `Math.round`: halves go up, and y is never negative, so `round` agrees.
        let offset = y.round();
        // Between two rows: too far from either node.
        if (y - offset).abs() > NODE_REACH {
            continue;
        }
        // `offset` is a small non-negative number of rows.
        let Some(Some(lane)) = node_lanes.get(offset as usize) else {
            continue;
        };
        let x = from_lane as f64 + (to_lane as f64 - from_lane as f64) * ease[step];
        if (x - *lane as f64).abs() < NODE_CLEARANCE {
            return true;
        }
    }
    false
}

/// The curve's lane easing: a cubic Bézier with vertical tangents at both ends and its control points halfway down,
/// the exact shape the renderer draws. At sample `t` the lane is `from + (to - from) * ease[t]`.
fn curve_ease() -> &'static [f64] {
    static EASE: std::sync::OnceLock<Vec<f64>> = std::sync::OnceLock::new();
    EASE.get_or_init(|| {
        (0..=CURVE_SAMPLES)
            .map(|step| {
                let t = step as f64 / CURVE_SAMPLES as f64;
                let u = 1.0 - t;
                3.0 * u * t * t + t * t * t
            })
            .collect()
    })
}

thread_local! {
    /// Row offsets of the samples of a curve `rows` rows tall, by height (a handful of heights ever occur).
    static CURVE_YS: RefCell<HashMap<usize, Arc<Vec<f64>>>> = RefCell::new(HashMap::new());
}

fn curve_ys(rows: usize) -> Arc<Vec<f64>> {
    CURVE_YS.with(|cache| {
        let mut cache = cache.borrow_mut();
        Arc::clone(cache.entry(rows).or_insert_with(|| {
            let height = rows as f64;
            Arc::new(
                (0..=CURVE_SAMPLES)
                    .map(|step| {
                        let t = step as f64 / CURVE_SAMPLES as f64;
                        let u = 1.0 - t;
                        3.0 * u * u * t * (height / 2.0)
                            + 3.0 * u * t * t * (height / 2.0)
                            + t * t * t * height
                    })
                    .collect(),
            )
        }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One row of a hand-built graph (the TS test's `RowSpec`).
    #[derive(Default)]
    struct Spec {
        lane: usize,
        parents: Vec<usize>,
        through: Vec<usize>,
        joins: Vec<usize>,
    }

    fn spec(lane: usize, parents: &[usize], through: &[usize], joins: &[usize]) -> Spec {
        Spec {
            lane,
            parents: parents.to_vec(),
            through: through.to_vec(),
            joins: joins.to_vec(),
        }
    }

    // 1. Builds a `GraphRow` with the TS helper's fixed width and colours (parent 1, pass-through 2, join 3).
    fn graph(specs: &[Spec]) -> Vec<Arc<GraphRow>> {
        specs
            .iter()
            .enumerate()
            .map(|(index, s)| {
                let shape = crate::layout::GraphShape {
                    lane: s.lane,
                    parent_lanes: s.parents.clone(),
                    lane_count: 16,
                    is_branch_tip: false,
                    pass_through_lanes: s.through.clone(),
                    node_color: 0,
                    parent_colors: vec![1; s.parents.len()],
                    pass_through_colors: vec![2; s.through.len()],
                    join_lanes: s.joins.clone(),
                    join_colors: vec![3; s.joins.len()],
                };
                Arc::new(GraphRow::new(format!("{index:040x}"), shape))
            })
            .collect()
    }

    fn spans_of(rows: &[Arc<GraphRow>]) -> GraphSpanLayout {
        compute_graph_spans(rows, &GraphSpanOptions::default())
    }

    // Ported: $SRC test/features/graph/spans.test.ts
    #[test]
    fn graph_spans_keep_short_lane_changes_as_single_row_bends() {
        let rows = graph(&[
            spec(0, &[0, 2], &[], &[]),
            spec(0, &[0], &[2], &[]),
            spec(2, &[0], &[0], &[]),
        ]);
        assert!(spans_of(&rows).rows.iter().all(|r| r.spans.is_empty()));
    }

    #[test]
    fn graph_spans_spread_a_wide_merge_edge_and_hide_the_lane_it_opens_until_it_lands() {
        let rows = graph(&[
            spec(0, &[0, 6], &[], &[]),
            spec(0, &[0], &[6], &[]),
            spec(0, &[0], &[6], &[]),
            spec(0, &[0], &[6], &[]),
            spec(0, &[0], &[6], &[]),
            spec(6, &[0], &[0], &[]),
        ]);
        let layout = spans_of(&rows);
        let span = &layout.rows[0].spans[0];
        assert_eq!(span.kind, GraphSpanKind::Edge);
        assert_eq!(
            (
                span.from_row,
                span.from_lane,
                span.to_row,
                span.to_lane,
                span.index
            ),
            (0, 0, 2, 6, 1)
        );
        assert_eq!(layout.rows[0].held_edges, [1]);
        assert_eq!(layout.rows[1].held_arrivals, [1]);
        assert_eq!(layout.rows[1].hidden_lanes, [6]);
        assert_eq!(layout.rows[2].top_cut_lanes, [6]);
        assert!(layout.rows[3].spans.is_empty());
    }

    #[test]
    fn graph_spans_spread_a_wide_edge_over_the_full_distance_when_no_node_is_in_its_way() {
        let rows = graph(&[
            spec(0, &[6], &[8], &[]),
            spec(8, &[8], &[6], &[]),
            spec(8, &[8], &[6], &[]),
            spec(6, &[6], &[8], &[]),
        ]);
        let span = &spans_of(&rows).rows[0].spans[0];
        assert_eq!((span.from_row, span.to_row, span.to_lane), (0, 3, 6));
    }

    #[test]
    fn graph_spans_keep_the_single_row_bend_when_any_spread_curve_would_run_through_a_node() {
        let rows = graph(&[
            spec(0, &[0, 6], &[1], &[]),
            spec(1, &[1], &[0, 6], &[]),
            spec(0, &[0], &[1, 6], &[]),
            spec(0, &[0], &[1, 6], &[]),
        ]);
        assert!(spans_of(&rows).rows[0].spans.is_empty());
    }

    #[test]
    fn graph_spans_bend_a_join_smoothly_into_the_node_over_several_rows() {
        let rows = graph(&[
            spec(5, &[5], &[0], &[]),
            spec(0, &[0], &[5], &[]),
            spec(0, &[0], &[5], &[]),
            spec(0, &[0], &[], &[5]),
        ]);
        let layout = spans_of(&rows);
        let span = &layout.rows[3].spans[0];
        assert_eq!(span.kind, GraphSpanKind::Join);
        assert_eq!(
            (span.from_row, span.from_lane, span.to_row, span.to_lane),
            (1, 5, 3, 0)
        );
        assert_eq!(layout.rows[3].held_joins, [5]);
        assert_eq!(layout.rows[1].bottom_cut_lanes, [5]);
        assert_eq!(layout.rows[2].hidden_lanes, [5]);
    }

    #[test]
    fn graph_spans_take_over_a_lanes_own_straight_edge_when_the_join_starts_at_that_commit() {
        let rows = graph(&[
            spec(5, &[5], &[0], &[]),
            spec(0, &[0], &[5], &[]),
            spec(0, &[0], &[], &[5]),
        ]);
        let layout = spans_of(&rows);
        let span = &layout.rows[2].spans[0];
        assert_eq!(
            (span.kind, span.from_row, span.to_row),
            (GraphSpanKind::Join, 0, 2)
        );
        assert_eq!(layout.rows[0].held_edges, [0]);
    }

    #[test]
    fn graph_spans_measure_spans_in_drawn_rows_across_the_renderers_gap() {
        let rows = graph(&[
            spec(5, &[5], &[0], &[]),
            spec(0, &[0], &[5], &[]),
            spec(0, &[0], &[], &[5]),
        ]);
        let layout = compute_graph_spans(
            &rows,
            &GraphSpanOptions {
                gap: Some(GraphSpanGap {
                    before_row: 2,
                    rows: 2,
                    lane: 0,
                }),
                ..GraphSpanOptions::default()
            },
        );
        let span = Arc::clone(&layout.rows[2].spans[0]);
        assert_eq!(span.kind, GraphSpanKind::Join);
        assert_eq!((span.from_row, span.to_row, span.from_y, span.to_y), (1, 2, 1, 4));
        assert!(layout.gap.spans.iter().any(|s| Arc::ptr_eq(s, &span)));
        assert_eq!(layout.gap.hidden_lanes, [5]);
    }

    // Edge: no rows at all yields an empty layout; one row has nothing to span.
    #[test]
    fn graph_spans_edge_empty_and_single_row() {
        assert!(spans_of(&[]).rows.is_empty());
        let one = spans_of(&graph(&[spec(0, &[], &[], &[])]));
        assert_eq!(one.rows.len(), 1);
        assert!(one.rows[0].spans.is_empty());
    }
}
