//! Branch highlighting for the revision graph (Original: `RevisionGraphRevision.IsRelative` / `MakeRelative`, and the
//! "draw non relatives gray" style). Ported: $SRC packages/core/src/features/graph/relatives.ts.
//!
//! The **relatives** are the checked-out commit and everything reachable from it through parents: the active branch and
//! everything merged or rebased into it. All other commits are non-relatives and are drawn dimmed. Pure.

use crate::commit::GraphCommit;
use crate::layout::GraphRow;
use crate::spans::{GraphSpanKind, GraphSpanLayout};
use gx_git_model::{GitRef, RefKind};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Object ids of the checked-out commit and its ancestors among `commits` (children before parents, so one pass is
/// enough). `None` when the head is not among the loaded commits (a filtered or paged history): then nothing is dimmed.
pub fn compute_relatives(commits: &[GraphCommit], head_id: Option<&str>) -> Option<HashSet<String>> {
    let head_id = head_id?;
    if !commits.iter().any(|c| c.object_id == head_id) {
        return None;
    }
    let mut relatives = HashSet::new();
    relatives.insert(head_id.to_string());
    for commit in commits {
        if !relatives.contains(&commit.object_id) {
            continue;
        }
        for parent in &commit.parent_ids {
            relatives.insert(parent.clone());
        }
    }
    Some(relatives)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphRowHighlight {
    /// The commit itself belongs to the active branch.
    pub is_relative: bool,
    /// The line entering the commit from above: it belongs to the child that produced it.
    pub incoming_relative: bool,
    /// One flag per `pass_through_lanes` entry: does that vertical line belong to the active branch?
    pub pass_through_relative: Vec<bool>,
    /// One flag per `join_lanes` entry: does that line, ending at this commit, belong to the active branch?
    pub join_relative: Vec<bool>,
}

/// What the highlight pass carries from one row to the next (`IncrementalGraphDecorations` saves and restores it).
#[derive(Clone, Debug, Default)]
pub struct HighlightState {
    /// Relativity of the line each occupied lane carries.
    lane_relative: HashMap<usize, bool>,
    /// Relativity an edge span hands to its target lane once it lands, keyed by the landing row.
    deferred: HashMap<usize, Vec<(usize, bool)>>,
}

pub fn create_highlight_state() -> HighlightState {
    HighlightState::default()
}

/// A copy that later rows can advance without changing this one.
pub fn copy_highlight_state(state: &HighlightState) -> HighlightState {
    state.clone()
}

/// Per-row highlight flags for the drawn lines. A lane is a line that continues down the graph; it takes the relativity
/// of the child commit that started it, and a lane reached by several children counts as relative if any is.
/// `commits` and `rows` are parallel. `spans` (optional): an edge spread over several rows into a lane that already
/// carries a line only joins that line where its curve lands.
pub fn compute_graph_highlight(
    commits: &[GraphCommit],
    rows: &[Arc<GraphRow>],
    relatives: Option<&HashSet<String>>,
    spans: Option<&GraphSpanLayout>,
) -> Vec<GraphRowHighlight> {
    // 1. No relatives: everything is highlighted.
    let Some(relatives) = relatives else {
        return rows
            .iter()
            .map(|row| GraphRowHighlight {
                is_relative: true,
                incoming_relative: true,
                pass_through_relative: vec![true; row.pass_through_lanes.len()],
                join_relative: vec![true; row.join_lanes.len()],
            })
            .collect();
    };
    // 2. Otherwise one pass down the rows carrying the lane state.
    let mut state = create_highlight_state();
    rows.iter()
        .enumerate()
        .map(|(index, row)| {
            let is_relative = commits
                .get(index)
                .is_some_and(|c| relatives.contains(&c.object_id));
            highlight_row(&mut state, row, index, is_relative, spans)
        })
        .collect()
}

/// The highlight flags of one row (`is_relative`: its commit belongs to the active branch), advancing `state` past it.
pub fn highlight_row(
    state: &mut HighlightState,
    row: &GraphRow,
    index: usize,
    is_relative: bool,
    spans: Option<&GraphSpanLayout>,
) -> GraphRowHighlight {
    // 1. A span landing in this row merges into its lane here: the line below carries it from now on.
    if let Some(landings) = state.deferred.remove(&index) {
        for (lane, landing_relative) in landings {
            let merged = landing_relative || state.lane_relative.get(&lane) == Some(&true);
            state.lane_relative.insert(lane, merged);
        }
    }
    let landing_rows = get_deferred_landings(row, index, spans);
    let incoming_relative = if row.is_branch_tip {
        is_relative
    } else {
        state.lane_relative.get(&row.lane).copied().unwrap_or(is_relative)
    };
    let pass_through_relative: Vec<bool> = row
        .pass_through_lanes
        .iter()
        .map(|lane| state.lane_relative.get(lane).copied().unwrap_or(false))
        .collect();
    // 2. Lines joining this commit from beside it end here, so their lanes are free afterwards.
    let join_relative: Vec<bool> = row
        .join_lanes
        .iter()
        .map(|lane| state.lane_relative.get(lane).copied().unwrap_or(false))
        .collect();
    for lane in &row.join_lanes {
        state.lane_relative.remove(lane);
    }
    // 3. The commit's edges continue into its parents' lanes carrying this commit's relativity.
    for (parent_index, &lane) in row.parent_lanes.iter().enumerate() {
        // The first parent normally continues in this row's own lane, so nothing was there to keep; when it joins
        // another lane (the parent was already expected there) that lane's relativity must survive.
        let is_own_lane = parent_index == 0 && lane == row.lane;
        // Spread over rows into a lane that already has a line: that line keeps its relativity until the curve lands.
        if let Some(landing_row) = landing_rows.get(&parent_index) {
            state
                .deferred
                .entry(*landing_row)
                .or_default()
                .push((lane, is_relative));
            continue;
        }
        let previous = if is_own_lane {
            None
        } else {
            state.lane_relative.get(&lane).copied()
        };
        state
            .lane_relative
            .insert(lane, is_relative || previous == Some(true));
    }
    // 4. The lane this row left to join another one is free now.
    if row.parent_lanes.first().is_some_and(|first| *first != row.lane) {
        state.lane_relative.remove(&row.lane);
    }
    if row.parent_lanes.is_empty() {
        state.lane_relative.remove(&row.lane);
    }
    GraphRowHighlight {
        is_relative,
        incoming_relative,
        pass_through_relative,
        join_relative,
    }
}

/// This row's edges (by `parent_lanes` index) that a span carries into a lane already holding a line (one of the row's
/// `pass_through_lanes`), mapped to the row where the span lands.
fn get_deferred_landings(
    row: &GraphRow,
    row_index: usize,
    spans: Option<&GraphSpanLayout>,
) -> HashMap<usize, usize> {
    let mut landings = HashMap::new();
    // Most rows have no span at all.
    let Some(row_spans) = spans.and_then(|s| s.rows.get(row_index)) else {
        return landings;
    };
    for span in &row_spans.spans {
        if span.kind == GraphSpanKind::Edge
            && span.from_row == row_index
            && row.pass_through_lanes.contains(&span.to_lane)
        {
            landings.insert(span.index, span.to_row);
        }
    }
    landings
}

/// The commit the working tree is on: the local branch ref named `current_branch`, or (detached HEAD) a `HEAD` ref when
/// the ref listing has one. `None` when it cannot be told, in which case the graph is not dimmed at all.
pub fn find_head_object_id(refs: &[GitRef], current_branch: Option<&str>) -> Option<String> {
    let head_name = current_branch.unwrap_or("HEAD");
    refs.iter()
        .find(|r| r.kind == RefKind::Head && r.name == head_name)
        .map(|r| r.object_id.as_str().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{layout_revision_graph, GraphLayoutOptions, DEFAULT_GRAPH_COLOR_COUNT};
    use crate::spans::{compute_graph_spans, GraphSpanOptions};

    fn rev(id: &str, parents: &[&str]) -> GraphCommit {
        GraphCommit::new(id, parents)
    }

    /// M (HEAD) merges F into B; X is the tip of an unrelated branch off B; A is the root. Children first.
    fn revisions() -> Vec<GraphCommit> {
        vec![
            rev("M", &["B", "F"]),
            rev("F", &["A"]),
            rev("X", &["B"]),
            rev("B", &["A"]),
            rev("A", &[]),
        ]
    }

    fn lay(commits: &[GraphCommit], priority: Option<&str>) -> Vec<Arc<GraphRow>> {
        layout_revision_graph(
            commits,
            DEFAULT_GRAPH_COLOR_COUNT,
            &GraphLayoutOptions {
                priority_id: priority.map(str::to_string),
            },
        )
    }

    fn sorted(set: Option<HashSet<String>>) -> Vec<String> {
        let mut v: Vec<String> = set.unwrap_or_default().into_iter().collect();
        v.sort();
        v
    }

    // Ported: $SRC test/features/graph/relatives.test.ts
    #[test]
    fn graph_relatives_are_the_head_and_everything_reachable_through_its_parents() {
        assert_eq!(
            sorted(compute_relatives(&revisions(), Some("M"))),
            ["A", "B", "F", "M"]
        );
    }

    #[test]
    fn graph_relatives_leave_other_branches_out() {
        let set = compute_relatives(&revisions(), Some("M"));
        assert_eq!(set.map(|s| s.contains("X")), Some(false));
    }

    #[test]
    fn graph_relatives_of_a_head_on_the_feature_branch_are_its_own_ancestors() {
        assert_eq!(sorted(compute_relatives(&revisions(), Some("F"))), ["A", "F"]);
    }

    #[test]
    fn graph_relatives_dim_nothing_when_the_head_is_not_loaded() {
        assert!(compute_relatives(&revisions(), Some("ZZ")).is_none());
        assert!(compute_relatives(&revisions(), None).is_none());
    }

    #[test]
    fn graph_highlight_marks_each_commit_by_relativity() {
        let commits = revisions();
        let rows = lay(&commits, None);
        let h = compute_graph_highlight(
            &commits,
            &rows,
            compute_relatives(&commits, Some("M")).as_ref(),
            None,
        );
        let flags: Vec<bool> = h.iter().map(|r| r.is_relative).collect();
        assert_eq!(flags, [true, true, false, true, true]);
    }

    #[test]
    fn graph_highlight_keeps_a_lane_shared_by_a_relative_and_a_non_relative_child_highlighted() {
        let commits = revisions();
        let rows = lay(&commits, None);
        let h = compute_graph_highlight(
            &commits,
            &rows,
            compute_relatives(&commits, Some("M")).as_ref(),
            None,
        );
        assert!(h[3].is_relative && h[3].incoming_relative);
    }

    #[test]
    fn graph_highlight_marks_pass_through_lines_of_the_active_branch_as_relative() {
        let commits = revisions();
        let rows = lay(&commits, None);
        let h = compute_graph_highlight(
            &commits,
            &rows,
            compute_relatives(&commits, Some("M")).as_ref(),
            None,
        );
        assert!(h[2].pass_through_relative.iter().all(|f| *f));
    }

    #[test]
    fn graph_highlight_dims_a_whole_side_branch_when_the_head_is_on_the_other_one() {
        let linear = vec![
            rev("T2", &["T1"]),
            rev("T1", &["R"]),
            rev("S2", &["S1"]),
            rev("S1", &["R"]),
            rev("R", &[]),
        ];
        let rows = lay(&linear, None);
        let h = compute_graph_highlight(
            &linear,
            &rows,
            compute_relatives(&linear, Some("T2")).as_ref(),
            None,
        );
        let flags: Vec<bool> = h.iter().map(|r| r.is_relative).collect();
        assert_eq!(flags, [true, true, false, false, true]);
        assert!(!h[3].incoming_relative);
        assert!(h[1].incoming_relative);
    }

    #[test]
    fn graph_highlight_highlights_everything_when_there_is_no_relative_set() {
        let commits = revisions();
        let rows = lay(&commits, None);
        let h = compute_graph_highlight(&commits, &rows, None, None);
        assert!(h
            .iter()
            .all(|r| { r.is_relative && r.incoming_relative && r.pass_through_relative.iter().all(|f| *f) }));
    }

    // describe "computeGraphHighlight with spans"
    fn spread() -> Vec<GraphCommit> {
        vec![
            rev("U1", &["R1"]),
            rev("U2", &["R2"]),
            rev("U3", &["R3"]),
            rev("Y", &["Z"]),
            rev("H", &["A", "Z"]),
            rev("A", &["B"]),
            rev("B", &["C"]),
            rev("C", &["Z"]),
            rev("Z", &["R"]),
            rev("R1", &["R"]),
            rev("R2", &["R"]),
            rev("R3", &["R"]),
            rev("R", &[]),
        ]
    }

    /// The relativity flag of lane 4's pass-through line at the row of commit `id`.
    fn lane4_at(
        h: &[GraphRowHighlight],
        rows: &[Arc<GraphRow>],
        commits: &[GraphCommit],
        id: &str,
    ) -> Option<bool> {
        let index = commits.iter().position(|c| c.object_id == id)?;
        let slot = rows[index].pass_through_lanes.iter().position(|l| *l == 4)?;
        h[index].pass_through_relative.get(slot).copied()
    }

    #[test]
    fn graph_highlight_spans_fixture_spreads_the_merge_edge_into_lane_4_down_to_b() {
        let commits = spread();
        let rows = lay(&commits, Some("H"));
        let spans = compute_graph_spans(&rows, &GraphSpanOptions::default());
        let edge = spans.rows[4].spans.iter().find(|s| s.kind == GraphSpanKind::Edge);
        let edge = edge.map(|e| (e.from_row, e.from_lane, e.to_row, e.to_lane));
        assert_eq!(edge, Some((4, 0, 6, 4)));
    }

    #[test]
    fn graph_highlight_spans_keep_the_unrelated_line_gray_until_the_curve_lands() {
        let commits = spread();
        let rows = lay(&commits, Some("H"));
        let spans = compute_graph_spans(&rows, &GraphSpanOptions::default());
        let relatives = compute_relatives(&commits, Some("H"));
        let h = compute_graph_highlight(&commits, &rows, relatives.as_ref(), Some(&spans));
        assert_eq!(lane4_at(&h, &rows, &commits, "A"), Some(false));
        assert_eq!(lane4_at(&h, &rows, &commits, "B"), Some(true));
        assert_eq!(lane4_at(&h, &rows, &commits, "C"), Some(true));
    }

    #[test]
    fn graph_highlight_spans_change_nothing_but_the_pass_through_flags() {
        let commits = spread();
        let rows = lay(&commits, Some("H"));
        let spans = compute_graph_spans(&rows, &GraphSpanOptions::default());
        let relatives = compute_relatives(&commits, Some("H"));
        let with = compute_graph_highlight(&commits, &rows, relatives.as_ref(), Some(&spans));
        let without = compute_graph_highlight(&commits, &rows, relatives.as_ref(), None);
        assert_eq!(lane4_at(&without, &rows, &commits, "A"), Some(true));
        for (a, b) in with.iter().zip(&without) {
            assert_eq!(a.is_relative, b.is_relative);
            assert_eq!(a.incoming_relative, b.incoming_relative);
            assert_eq!(a.join_relative, b.join_relative);
        }
    }

    // Edge: empty history and a head that is the only commit.
    #[test]
    fn graph_relatives_edge_empty_and_single_commit() {
        assert!(compute_relatives(&[], Some("a")).is_none());
        assert!(compute_graph_highlight(&[], &[], None, None).is_empty());
        let one = vec![rev("a", &[])];
        assert_eq!(sorted(compute_relatives(&one, Some("a"))), ["a"]);
    }
}
