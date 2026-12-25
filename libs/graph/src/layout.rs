//! Revision graph lane layout (architect §4.3 `features/graph`). Assigns each revision a lane (column) and connects it
//! to its parents' lanes, so any renderer can draw the same graph from `GraphRow`s. Ported:
//! $SRC packages/core/src/features/graph/layout.ts (Original: `RevisionGrid/Graph/*`, simplified).
//!
//! A revision's first parent continues in its lane, later parents (merges) get their own lane, and freed lanes are
//! reused by the next revision that needs one. Colours follow the original's `LaneInfo`: every branch tip gets a
//! colour from a seed derived from the commit ids, moved on until it differs from the lanes on both sides; a tip
//! whose name matches a family (`feature/*`...) gets that family's fixed slot instead.
//!
//! With `priority_id` (the checked-out commit) that commit's first-parent line, the active branch, always takes the
//! first column: lane 0 is reserved for it, so the branch you work on reads as the straight spine.

use crate::branch_family::{classify_branch_family, BRANCH_FAMILIES};
use crate::commit::GraphCommit;
use gx_git_model::RefKind;
use std::collections::HashSet;
use std::sync::Arc;

/// One laid-out row: whose it is, and what it looks like. The shape is read as if it were part of the row (`row.lane`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphRow {
    pub object_id: String,
    /// Shared: most rows of a history look like many others, and a long one has a hundred thousand rows.
    shape: Arc<GraphShape>,
}

impl GraphRow {
    pub fn new(object_id: String, shape: impl Into<Arc<GraphShape>>) -> Self {
        let shape = shape.into();
        Self { object_id, shape }
    }
}

impl std::ops::Deref for GraphRow {
    type Target = GraphShape;
    fn deref(&self) -> &GraphShape {
        &self.shape
    }
}

/// A changed row gets a shape of its own; the rows that shared it keep theirs.
impl std::ops::DerefMut for GraphRow {
    fn deref_mut(&mut self) -> &mut GraphShape {
        Arc::make_mut(&mut self.shape)
    }
}

/// The lanes and colours of one row.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GraphShape {
    /// This revision's column.
    pub lane: usize,
    /// One lane index per parent, in parent order: where each edge is drawn to.
    pub parent_lanes: Vec<usize>,
    /// Lanes actually in use at this row (highest occupied index + 1); shrinks back once branches converge.
    pub lane_count: usize,
    /// No earlier row expects this commit as a parent: a branch tip.
    pub is_branch_tip: bool,
    /// Other lanes with a pending edge passing straight through this row.
    pub pass_through_lanes: Vec<usize>,
    /// Colour slot of this revision's lane: its dot and the line coming into it.
    pub node_color: usize,
    /// Colour slot of each edge to a parent, in parent order.
    pub parent_colors: Vec<usize>,
    /// Colour slot of each pass-through line.
    pub pass_through_colors: Vec<usize>,
    /// Other lanes that end at this commit (lines that ran beside the active line and bend into its node).
    pub join_lanes: Vec<usize>,
    /// Colour slot of each join line.
    pub join_colors: Vec<usize>,
}

/// The original's palette has 7 usable `GraphBranch` colours (the 8th slot is left empty).
pub const DEFAULT_GRAPH_COLOR_COUNT: usize = 7;

#[derive(Clone, Debug, Default)]
pub struct GraphLayoutOptions {
    /// The checked-out commit: its first-parent chain is kept in lane 0.
    pub priority_id: Option<String>,
}

/// The lane reserved for the priority (active) line.
const PRIORITY_LANE: usize = 0;

/// The ids on the active line still to come. While non-empty, lane 0 belongs to that line alone.
#[derive(Clone, Debug, Default)]
struct Priority {
    chain: HashSet<String>,
}

/// Everything the layout carries from one row to the next.
#[derive(Clone, Debug, Default)]
struct LayoutState {
    /// `lanes[i]` is the id this lane waits to see next, or `None` for a free lane a later revision may reuse.
    lanes: Vec<Option<String>>,
    /// Colour slot of each lane, kept in step with `lanes`.
    lane_colors: Vec<Option<usize>>,
    priority: Priority,
}

/// The state right before the row at `index`: where an `IncrementalGraphLayout` picks up again.
#[derive(Clone, Debug)]
struct LayoutCheckpoint {
    index: usize,
    lanes: Vec<Option<String>>,
    lane_colors: Vec<Option<usize>>,
}

/// Writes `value` at `index`, growing the vector with `None` first: a JS array assignment past the end does the same,
/// and the grown length matters (a hole is a free lane).
fn set_at<T: Clone>(items: &mut Vec<Option<T>>, index: usize, value: Option<T>) {
    if items.len() <= index {
        items.resize(index + 1, None);
    }
    items[index] = value;
}

/// Lays out `commits` (in the order `git log` produced: children before parents) into lanes. Pure.
pub fn layout_revision_graph(
    commits: &[GraphCommit],
    color_count: usize,
    options: &GraphLayoutOptions,
) -> Vec<Arc<GraphRow>> {
    let mut state = LayoutState {
        priority: build_priority(commits, options.priority_id.as_deref()),
        ..LayoutState::default()
    };
    commits
        .iter()
        .map(|commit| Arc::new(layout_row(&mut state, commit, color_count)))
        .collect()
}

/// `layout_revision_graph` for a history that grows at the end: rows already laid out are kept (the very same `Arc`s)
/// and only the rest is laid out. A row depends only on the rows above it, with one exception: the active line. Its
/// ids are known only as far as the history is loaded, so the state is saved right before the "fragile" row (where the
/// line leaves the loaded rows) and a longer history is laid out again from there. The result is always exactly
/// `layout_revision_graph`'s.
#[derive(Debug)]
pub struct IncrementalGraphLayout {
    color_count: usize,
    /// The commits from row `commits_from` on. [`Self::grow`] keeps only those it may have to lay out again.
    commits: Vec<GraphCommit>,
    commits_from: usize,
    rows: Vec<Arc<GraphRow>>,
    /// Every shape among the rows, once.
    shapes: HashSet<Arc<GraphShape>>,
    priority_id: Option<String>,
    /// The state after the last row (resuming from the end), unless a fragile row came first.
    state: Option<LayoutState>,
    checkpoint: Option<LayoutCheckpoint>,
    /// The active line's commit was not among the revisions: every row was laid out without the reserved lane.
    is_priority_missing: bool,
}

impl Default for IncrementalGraphLayout {
    fn default() -> Self {
        Self::new(DEFAULT_GRAPH_COLOR_COUNT)
    }
}

impl IncrementalGraphLayout {
    pub fn new(color_count: usize) -> Self {
        Self {
            color_count,
            commits: Vec::new(),
            commits_from: 0,
            rows: Vec::new(),
            shapes: HashSet::new(),
            priority_id: None,
            state: None,
            checkpoint: None,
            is_priority_missing: false,
        }
    }

    /// The rows of `commits`, reusing the rows of the previous call's commits that `commits` starts with.
    pub fn layout(&mut self, commits: &[GraphCommit], options: &GraphLayoutOptions) -> Vec<Arc<GraphRow>> {
        let from = self.resume_index(commits, options.priority_id.as_deref());
        self.commits = commits.to_vec();
        self.commits_from = 0;
        self.lay_out(from, options)
    }

    /// [`Self::layout`] for the first `len` rows of one history that is only ever read further: the rows of the last call are known to be
    /// the same, so `commit_at` is asked for the new ones alone and nothing is compared or copied.
    pub fn grow(
        &mut self,
        len: usize,
        commit_at: impl Fn(usize) -> GraphCommit,
        options: &GraphLayoutOptions,
    ) -> Vec<Arc<GraphRow>> {
        let from = self
            .kept_rows(options.priority_id.as_deref())
            .filter(|kept| *kept <= len)
            .unwrap_or(0);
        // 1. The commits from `from` on. Those kept start there, or earlier; when they start later, all are asked for again.
        if from < self.commits_from {
            self.commits.clear();
            self.commits_from = from;
        }
        self.commits.truncate(len - self.commits_from);
        let known = self.commits_from + self.commits.len();
        self.commits.extend((known..len).map(commit_at));
        // 2. The layout; afterwards only the rows that a longer history can change need their commits.
        let rows = self.lay_out(from, options);
        let done = self.kept_rows(options.priority_id.as_deref()).unwrap_or(0);
        self.commits.drain(..done.saturating_sub(self.commits_from));
        self.commits.shrink_to_fit();
        self.commits_from = self.commits_from.max(done);
        rows
    }

    /// Lays out the commits from row `from` on; the rows before it are the last call's.
    fn lay_out(&mut self, from: usize, options: &GraphLayoutOptions) -> Vec<Arc<GraphRow>> {
        let priority_id = options.priority_id.as_deref();
        let commits = std::mem::take(&mut self.commits);
        let to_do = &commits[from - self.commits_from..];
        let mut state = self.state_at(from, to_do, priority_id);
        if from == 0 {
            self.is_priority_missing = priority_id.is_some() && state.priority.chain.is_empty();
        }
        // Recorded again from `from` on: the row saved last time may not be fragile any more, and a later one may be.
        self.checkpoint = None;
        let mut rows: Vec<Arc<GraphRow>> = Vec::with_capacity(from + to_do.len());
        rows.extend_from_slice(&self.rows[..from]);
        for (index, commit) in (from..).zip(to_do) {
            // The first row whose layout a longer history could change: keep the state right before it.
            if self.checkpoint.is_none() && is_fragile_row(&state.priority, commit) {
                self.checkpoint = Some(LayoutCheckpoint {
                    index,
                    lanes: state.lanes.clone(),
                    lane_colors: state.lane_colors.clone(),
                });
            }
            let mut row = layout_row(&mut state, commit, self.color_count);
            // A shape that is there already is shared.
            match self.shapes.get(&row.shape) {
                Some(known) => row.shape = Arc::clone(known),
                None => {
                    self.shapes.insert(Arc::clone(&row.shape));
                }
            }
            rows.push(Arc::new(row));
        }
        self.commits = commits;
        self.rows = rows.clone();
        self.priority_id = options.priority_id.clone();
        self.state = Some(state);
        rows
    }

    /// How many leading rows of the last layout do not depend on what comes after them; `None` when none of it can be used again.
    fn kept_rows(&self, priority_id: Option<&str>) -> Option<usize> {
        if priority_id != self.priority_id.as_deref() || self.state.is_none() || self.is_priority_missing {
            return None;
        }
        Some(self.checkpoint.as_ref().map_or(self.rows.len(), |c| c.index))
    }

    /// How many leading rows of the last layout hold for `commits` (0: lay it all out again).
    fn resume_index(&self, commits: &[GraphCommit], priority_id: Option<&str>) -> usize {
        let Some(from) = self.kept_rows(priority_id).filter(|from| *from <= commits.len()) else {
            return 0;
        };
        // What `grow` let go of cannot be compared.
        if self.commits_from > 0 {
            return 0;
        }
        // Equal as far as the layout cares: id, parents and the refs that colour a branch tip.
        if self.commits[..from] != commits[..from] {
            return 0;
        }
        from
    }

    /// The state to lay out `commits`, the rows from `from` on: fresh, the saved checkpoint, or the end of the last layout.
    fn state_at(&mut self, from: usize, commits: &[GraphCommit], priority_id: Option<&str>) -> LayoutState {
        if from == 0 {
            return LayoutState {
                priority: build_priority(commits, priority_id),
                ..LayoutState::default()
            };
        }
        if let Some(checkpoint) = self.checkpoint.as_ref().filter(|c| c.index == from) {
            // The fragile row is on the active line: the line still to come starts with it, now as far as the
            // longer history reaches.
            return LayoutState {
                lanes: checkpoint.lanes.clone(),
                lane_colors: checkpoint.lane_colors.clone(),
                priority: build_priority(commits, commits.first().map(|c| c.object_id.as_str())),
            };
        }
        // No fragile row: the active line is complete (or there is none), and the state goes on as it was.
        self.state.take().unwrap_or_default()
    }
}

/// A row on the active line whose next commit is not loaded: the line leaves the loaded history here.
fn is_fragile_row(priority: &Priority, commit: &GraphCommit) -> bool {
    match commit.parent_ids.first() {
        Some(first_parent) => {
            priority.chain.contains(&commit.object_id) && !priority.chain.contains(first_parent)
        }
        None => false,
    }
}

/// Lays out one commit against `state`, advancing it to the next row.
fn layout_row(state: &mut LayoutState, commit: &GraphCommit, color_count: usize) -> GraphRow {
    let parent_ids = &commit.parent_ids;
    let is_on_priority_line = state.priority.chain.contains(&commit.object_id);
    // 1. Lanes that waited beside the active line for this commit end here, bending into its node.
    let join_lanes = if is_on_priority_line {
        find_join_lanes(&state.lanes, &commit.object_id)
    } else {
        Vec::new()
    };
    let join_colors: Vec<usize> = join_lanes
        .iter()
        .map(|lane| state.lane_colors.get(*lane).copied().flatten().unwrap_or(0))
        .collect();
    for lane in &join_lanes {
        set_at(&mut state.lanes, *lane, None);
        set_at(&mut state.lane_colors, *lane, None);
    }
    // 2. The lane already waiting for this commit (decides both the tip flag and the lane).
    let waiting_lane = if is_on_priority_line {
        None
    } else {
        waiting_lane_of(&state.lanes, &commit.object_id)
    };
    let is_branch_tip = if is_on_priority_line {
        state.lanes.get(PRIORITY_LANE).and_then(Option::as_deref) != Some(commit.object_id.as_str())
    } else {
        waiting_lane.is_none()
    };
    // 3. A fresh branch tip is allocated right next to where its first parent is already expected, so the edge that
    // joins the two lanes later is a short hop, not a long diagonal.
    let own_lane_hint = if is_branch_tip {
        get_lane_hint(&state.lanes, parent_ids.first())
    } else {
        None
    };
    let own_lane = get_own_lane(
        is_on_priority_line,
        waiting_lane,
        &mut state.lanes,
        &state.priority,
        own_lane_hint,
    );
    // 4. A branch tip starts a new coloured line; anything else continues the colour of the line above.
    if is_branch_tip {
        let seed =
            i64::from(seed_of(&commit.object_id) ^ seed_of(parent_ids.first().map_or("", String::as_str)));
        let neighbors = neighbor_colors(&state.lanes, &state.lane_colors, own_lane);
        let color = color_for_branch_tip(commit, seed, color_count, &neighbors);
        set_at(&mut state.lane_colors, own_lane, Some(color));
    }
    let node_color = state.lane_colors.get(own_lane).copied().flatten().unwrap_or(0);
    // 5. Snapshot which other lanes are occupied BEFORE this row's own parent connection mutates them.
    let mut pass_through_lanes = Vec::new();
    let mut pass_through_colors = Vec::new();
    for (lane, waiting) in state.lanes.iter().enumerate() {
        if waiting.is_some() && lane != own_lane {
            pass_through_lanes.push(lane);
            pass_through_colors.push(state.lane_colors.get(lane).copied().flatten().unwrap_or(0));
        }
    }
    // 6. Advance the active line before connecting parents, so this commit's first parent is the one lane 0 waits
    // for next. When the line ends here lane 0 is an ordinary lane again from now on.
    if is_on_priority_line {
        state.priority.chain.remove(&commit.object_id);
        let continues = parent_ids
            .first()
            .is_some_and(|p| state.priority.chain.contains(p));
        if !continues {
            state.priority.chain.clear();
        }
    }
    let (parent_lanes, parent_colors) = connect_parents(state, own_lane, node_color, parent_ids, color_count);
    // 7. A root commit (no parents) frees its lane immediately; nothing will ever arrive in it.
    if parent_ids.is_empty() {
        set_at(&mut state.lanes, own_lane, None);
        set_at(&mut state.lane_colors, own_lane, None);
    }
    let shape = GraphShape {
        lane: own_lane,
        parent_lanes,
        lane_count: get_lane_count(&state.lanes, &join_lanes),
        is_branch_tip,
        pass_through_lanes,
        node_color,
        parent_colors,
        pass_through_colors,
        join_lanes,
        join_colors,
    };
    GraphRow::new(commit.object_id.clone(), shape)
}

/// Lanes other than the reserved one waiting for `object_id` (lines joining the active line's commit).
fn find_join_lanes(lanes: &[Option<String>], object_id: &str) -> Vec<usize> {
    (PRIORITY_LANE + 1..lanes.len())
        .filter(|lane| lanes[*lane].as_deref() == Some(object_id))
        .collect()
}

/// The revision's lane: the reserved one for the active line, the lane already waiting for it, or a new one.
fn get_own_lane(
    is_on_priority_line: bool,
    waiting_lane: Option<usize>,
    lanes: &mut Vec<Option<String>>,
    priority: &Priority,
    hint: Option<usize>,
) -> usize {
    if is_on_priority_line {
        return PRIORITY_LANE;
    }
    match waiting_lane {
        Some(lane) => lane,
        None => allocate_lane(lanes, priority, hint),
    }
}

/// Width in lanes at this row: every lane still waiting for a commit, and the lanes that just joined its node.
fn get_lane_count(lanes: &[Option<String>], join_lanes: &[usize]) -> usize {
    join_lanes
        .iter()
        .fold(highest_active_lane(lanes), |count, lane| count.max(lane + 1))
}

/// The active line's ids (first parents from `priority_id`, as far as they are loaded).
fn build_priority(commits: &[GraphCommit], priority_id: Option<&str>) -> Priority {
    let mut chain = HashSet::new();
    let Some(priority_id) = priority_id else {
        return Priority { chain };
    };
    // The LAST commit with an id wins, like a JS `Map` built from the list.
    let mut by_id = std::collections::HashMap::new();
    for commit in commits {
        by_id.insert(commit.object_id.as_str(), commit);
    }
    // Walk first parents only: that is the branch's own line, merged-in branches stay beside it.
    let mut current = by_id.get(priority_id).copied();
    while let Some(commit) = current {
        if chain.contains(&commit.object_id) {
            break;
        }
        chain.insert(commit.object_id.clone());
        current = commit
            .parent_ids
            .first()
            .and_then(|p| by_id.get(p.as_str()).copied());
    }
    Priority { chain }
}

/// Whether lane 0 is still reserved for the active line.
fn is_priority_reserved(priority: &Priority) -> bool {
    !priority.chain.is_empty()
}

/// The lane waiting for `object_id`, if any. Lane 0 counts too: only the active line ever writes it.
fn waiting_lane_of(lanes: &[Option<String>], object_id: &str) -> Option<usize> {
    lanes.iter().position(|l| l.as_deref() == Some(object_id))
}

/// The lane already waiting for `parent_id` (a merge target to allocate near), if any.
fn get_lane_hint(lanes: &[Option<String>], parent_id: Option<&String>) -> Option<usize> {
    parent_id.and_then(|p| waiting_lane_of(lanes, p))
}

/// Reuses the lane already waiting for `object_id`, or allocates a free/new one (optionally near `hint`).
fn find_or_allocate_lane(
    lanes: &mut Vec<Option<String>>,
    priority: &Priority,
    object_id: &str,
    hint: Option<usize>,
) -> usize {
    match waiting_lane_of(lanes, object_id) {
        Some(existing) => existing,
        None => allocate_lane(lanes, priority, hint),
    }
}

/// The free slot closest to `hint` (ties favour the lower index), or a brand-new lane appended at the end.
fn allocate_lane(lanes: &mut Vec<Option<String>>, priority: &Priority, hint: Option<usize>) -> usize {
    // Other branches never take the reserved lane, even while it is still empty above the active line.
    let min_lane = if is_priority_reserved(priority) {
        PRIORITY_LANE + 1
    } else {
        0
    };
    if let Some(nearest) = nearest_free_lane(lanes, hint.unwrap_or(min_lane), min_lane) {
        return nearest;
    }
    // Pad up to the first usable lane so the new one is never the reserved slot.
    loop {
        lanes.push(None);
        if lanes.len() > min_lane {
            break;
        }
    }
    lanes.len() - 1
}

/// Closest free slot to `near` from `min_lane` on; ties resolve to the lower index.
fn nearest_free_lane(lanes: &[Option<String>], near: usize, min_lane: usize) -> Option<usize> {
    let mut best = None;
    let mut best_distance = usize::MAX;
    // `index` is the lane number returned to the caller, so the range loop is the clearest form.
    #[allow(clippy::needless_range_loop)]
    for index in min_lane..lanes.len() {
        if lanes[index].is_some() {
            continue;
        }
        let distance = index.abs_diff(near);
        if distance < best_distance {
            best = Some(index);
            best_distance = distance;
        }
    }
    best
}

/// One past the highest lane index still holding a waiting id (the array itself only ever grows).
fn highest_active_lane(lanes: &[Option<String>]) -> usize {
    lanes
        .iter()
        .rposition(Option::is_some)
        .map_or(0, |index| index + 1)
}

/// The first parent continues straight down in the revision's own lane and keeps its colour, unless that parent is
/// already expected in another lane (then the edge joins that lane and this one is freed). Every other parent (a merge)
/// gets its own lane: a new lane gets a new colour, one already waiting for that parent keeps the colour it has.
fn connect_parents(
    state: &mut LayoutState,
    own_lane: usize,
    node_color: usize,
    parent_ids: &[String],
    color_count: usize,
) -> (Vec<usize>, Vec<usize>) {
    let mut parent_lanes = Vec::new();
    let mut parent_colors = Vec::new();
    for (index, parent_id) in parent_ids.iter().enumerate() {
        // The active line runs straight down its reserved lane: a sibling branch also waiting for the parent is not
        // joined here, it bends into the parent's node at the parent's own row.
        if index == 0 && own_lane == PRIORITY_LANE && is_priority_reserved(&state.priority) {
            set_at(&mut state.lanes, PRIORITY_LANE, Some(parent_id.clone()));
            parent_lanes.push(PRIORITY_LANE);
            parent_colors.push(node_color);
            continue;
        }
        let waiting_lane = waiting_lane_of(&state.lanes, parent_id);
        if index == 0 {
            if let Some(waiting) = waiting_lane.filter(|w| *w != own_lane) {
                // A sibling branch already expects this parent in another lane: the edge bends into that lane right
                // here (still in this branch's colour) and our lane is freed.
                set_at(&mut state.lanes, own_lane, None);
                set_at(&mut state.lane_colors, own_lane, None);
                parent_lanes.push(waiting);
                parent_colors.push(node_color);
                continue;
            }
            set_at(&mut state.lanes, own_lane, Some(parent_id.clone()));
            parent_lanes.push(own_lane);
            parent_colors.push(node_color);
            continue;
        }
        let is_waiting = waiting_lane.is_some();
        // A newly allocated merge lane goes right next to the merge commit itself, so the fan-out stays a short hop.
        let lane = find_or_allocate_lane(&mut state.lanes, &state.priority, parent_id, Some(own_lane));
        set_at(&mut state.lanes, lane, Some(parent_id.clone()));
        if !is_waiting {
            let neighbors = neighbor_colors(&state.lanes, &state.lane_colors, lane);
            let color = pick_lane_color(
                i64::from(seed_of(parent_id)),
                color_count,
                &neighbors,
                Some(node_color),
            );
            set_at(&mut state.lane_colors, lane, Some(color));
        }
        parent_lanes.push(lane);
        parent_colors.push(state.lane_colors.get(lane).copied().flatten().unwrap_or(0));
    }
    (parent_lanes, parent_colors)
}

/// Colours of the nearest occupied lanes on the left and on the right of `lane`.
fn neighbor_colors(
    lanes: &[Option<String>],
    lane_colors: &[Option<usize>],
    lane: usize,
) -> [Option<usize>; 2] {
    [
        nearest_color(lanes, lane_colors, lane, false),
        nearest_color(lanes, lane_colors, lane, true),
    ]
}

fn nearest_color(
    lanes: &[Option<String>],
    lane_colors: &[Option<usize>],
    from: usize,
    to_the_right: bool,
) -> Option<usize> {
    let candidates: Box<dyn Iterator<Item = usize>> = if to_the_right {
        Box::new(from + 1..lanes.len())
    } else {
        Box::new((0..from).rev())
    };
    for index in candidates {
        if lanes.get(index).is_some_and(Option::is_some) {
            return lane_colors.get(index).copied().flatten();
        }
    }
    None
}

/// A branch tip with a recognizable name always gets that family's own slot, appended after the `color_count`
/// hash-picked ones; a tip with no recognizable name falls back to the neighbour-avoiding pick.
fn color_for_branch_tip(
    commit: &GraphCommit,
    seed: i64,
    color_count: usize,
    neighbors: &[Option<usize>; 2],
) -> usize {
    match classify_tip_family(commit) {
        Some(family) => {
            DEFAULT_GRAPH_COLOR_COUNT + BRANCH_FAMILIES.iter().position(|f| *f == family).unwrap_or(0)
        }
        None => pick_lane_color(seed, color_count, neighbors, None),
    }
}

/// The first family a local or remote branch ref on this commit classifies to (tags and other kinds don't count).
fn classify_tip_family(commit: &GraphCommit) -> Option<crate::branch_family::BranchFamily> {
    commit
        .refs
        .iter()
        .filter(|(kind, _)| matches!(kind, RefKind::Head | RefKind::Remote))
        .find_map(|(_, name)| classify_branch_family(name))
}

/// The original's `LaneInfo.GetColor`: start at the seed's slot and move on until the colour differs from both
/// neighbours (and the lane this one branches off, for a merge). At least four colours exist, so it always ends.
fn pick_lane_color(
    seed: i64,
    color_count: usize,
    neighbors: &[Option<usize>],
    derived_from: Option<usize>,
) -> usize {
    let count = i64::try_from(color_count.max(1)).unwrap_or(1);
    let mut candidate = seed;
    loop {
        // `Math.abs(candidate) % colorCount`: candidate is a 32-bit hash plus a small counter, so no overflow.
        let color = usize::try_from(candidate.abs() % count).unwrap_or(0);
        if !neighbors.contains(&Some(color)) && derived_from != Some(color) {
            return color;
        }
        candidate += 1;
    }
}

/// A stable 32-bit hash (FNV-1a) over the UTF-16 code units of an id: the original seeds from
/// `ObjectId.GetHashCode()`, which is not stable across runs; this one is, so a repository always looks the same.
fn seed_of(text: &str) -> i32 {
    let mut hash: u32 = 0x811c_9dc5;
    for unit in text.encode_utf16() {
        // `Math.imul(hash ^ code, 0x01000193)`: a 32-bit wrapping multiply.
        hash = (hash ^ u32::from(unit)).wrapping_mul(0x0100_0193);
    }
    // `hash | 0`: reinterpret as a signed 32-bit integer.
    i32::from_ne_bytes(hash.to_ne_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rev(id: &str, parents: &[&str]) -> GraphCommit {
        GraphCommit::new(id, parents)
    }

    fn lay(commits: &[GraphCommit]) -> Vec<Arc<GraphRow>> {
        layout_revision_graph(commits, DEFAULT_GRAPH_COLOR_COUNT, &GraphLayoutOptions::default())
    }

    fn lay_priority(commits: &[GraphCommit], priority: &str) -> Vec<Arc<GraphRow>> {
        layout_revision_graph(
            commits,
            DEFAULT_GRAPH_COLOR_COUNT,
            &GraphLayoutOptions {
                priority_id: Some(priority.to_string()),
            },
        )
    }

    fn lanes(rows: &[Arc<GraphRow>]) -> Vec<usize> {
        rows.iter().map(|r| r.lane).collect()
    }

    // Ported: $SRC test/features/graph/layout.test.ts — describe "layoutRevisionGraph"
    #[test]
    fn graph_layout_keeps_a_linear_history_in_a_single_lane() {
        let rows = lay(&[rev("c", &["b"]), rev("b", &["a"]), rev("a", &[])]);
        assert_eq!(lanes(&rows), [0, 0, 0]);
    }

    #[test]
    fn graph_layout_opens_a_second_lane_for_a_merges_second_parent() {
        // c is a merge of b (first parent) and f (second parent).
        let rows = lay(&[
            rev("c", &["b", "f"]),
            rev("b", &["a"]),
            rev("f", &[]),
            rev("a", &[]),
        ]);
        assert_eq!(rows[0].parent_lanes, [0, 1]);
    }

    #[test]
    fn graph_layout_frees_a_lane_at_a_root_commit_so_a_later_branch_can_reuse_it() {
        let rows = lay(&[rev("a", &[]), rev("b", &[])]);
        assert_eq!((rows[0].lane, rows[1].lane), (0, 0));
    }

    #[test]
    fn graph_layout_a_revision_waited_for_by_an_earlier_row_reuses_that_rows_lane() {
        let rows = lay(&[rev("c1", &["b"]), rev("c2", &["b"]), rev("b", &[])]);
        assert_eq!(rows[2].lane, rows[0].lane);
    }

    #[test]
    fn graph_layout_is_branch_tip_is_true_for_the_first_row() {
        let rows = lay(&[rev("c", &["b"]), rev("b", &[])]);
        assert!(rows[0].is_branch_tip);
    }

    #[test]
    fn graph_layout_is_branch_tip_is_false_for_a_row_an_earlier_row_already_expects_as_its_parent() {
        let rows = lay(&[rev("c", &["b"]), rev("b", &[])]);
        assert!(!rows[1].is_branch_tip);
    }

    #[test]
    fn graph_layout_is_branch_tip_is_true_only_for_the_windows_own_entry_point() {
        let rows = lay(&[
            rev("c", &["b", "f"]),
            rev("b", &["a"]),
            rev("f", &[]),
            rev("a", &[]),
        ]);
        let tips: Vec<bool> = rows.iter().map(|r| r.is_branch_tip).collect();
        assert_eq!(tips, [true, false, false, false]);
    }

    #[test]
    fn graph_layout_is_branch_tip_is_true_for_a_genuinely_unreferenced_tip_that_is_not_the_first_row() {
        let rows = lay(&[rev("c", &["b"]), rev("b", &[]), rev("9", &["8"]), rev("8", &[])]);
        let tips: Vec<bool> = rows.iter().map(|r| r.is_branch_tip).collect();
        assert_eq!(tips, [true, false, true, false]);
    }

    #[test]
    fn graph_layout_pass_through_is_empty_when_only_one_lane_is_active() {
        let rows = lay(&[rev("c", &["b"]), rev("b", &[])]);
        assert!(rows.iter().all(|r| r.pass_through_lanes.is_empty()));
    }

    #[test]
    fn graph_layout_pass_through_reports_the_other_branchs_lane_while_both_merge_parents_are_pending() {
        let rows = lay(&[
            rev("c", &["b", "f"]),
            rev("b", &["a"]),
            rev("f", &[]),
            rev("a", &[]),
        ]);
        assert_eq!(rows[1].lane, 0);
        assert!(rows[1].pass_through_lanes.contains(&1));
    }

    // describe "layoutRevisionGraph lane leak (C2)"
    #[test]
    fn graph_layout_c2_frees_both_lanes_when_two_lanes_converge_on_the_same_parent() {
        let rows = lay(&[
            rev("a", &["b", "c"]),
            rev("c", &["d"]),
            rev("b", &["d"]),
            rev("d", &["e"]),
            rev("e", &[]),
        ]);
        assert_eq!(rows[0].lane_count, 2);
        assert!(rows[3].pass_through_lanes.is_empty());
        assert!(rows[4].pass_through_lanes.is_empty());
    }

    #[test]
    fn graph_layout_c2_shrinks_lane_count_back_down_once_every_concurrent_branch_has_merged() {
        // 8 short-lived feature branches off the same root, merged back one at a time, then a long linear tail.
        let mut revisions = vec![rev("root", &[])];
        let mut feature_tips = Vec::new();
        let mut main_tip = "root".to_string();
        for branch in 0..8 {
            let mut tip = main_tip.clone();
            for step in 0..3 {
                let next = format!("f{branch}-{step}");
                revisions.push(rev(&next, &[&tip]));
                tip = next;
            }
            feature_tips.push(tip);
        }
        for (index, tip) in feature_tips.iter().enumerate() {
            let merge = format!("merge{index}");
            revisions.push(rev(&merge, &[&main_tip, tip]));
            main_tip = merge;
        }
        for step in 0..20 {
            let next = format!("tail{step}");
            revisions.push(rev(&next, &[&main_tip]));
            main_tip = next;
        }
        // Children-before-parents order, as `git log` produces.
        revisions.reverse();
        let rows = lay(&revisions);
        let peak = rows.iter().map(|r| r.lane_count).max().unwrap_or(0);
        assert!(peak > 1);
        // Newest first: the fully converged region is at the START of the array.
        for row in &rows[..5] {
            assert!(row.lane_count <= 1, "{row:?}");
        }
    }

    // describe "layoutRevisionGraph lane colors (original LaneInfo)"
    #[test]
    fn graph_layout_colors_keep_one_color_along_a_line_of_first_parents() {
        let rows = lay(&[rev("c3", &["c2"]), rev("c2", &["c1"]), rev("c1", &[])]);
        let colors: std::collections::HashSet<usize> = rows.iter().map(|r| r.node_color).collect();
        assert_eq!(colors.len(), 1);
        assert_eq!(rows[0].parent_colors, [rows[0].node_color]);
    }

    #[test]
    fn graph_layout_colors_give_a_merged_in_branch_a_color_different_from_the_branch_it_merges_into() {
        let rows = lay(&[
            rev("m", &["a", "f"]),
            rev("f", &["r"]),
            rev("a", &["r"]),
            rev("r", &[]),
        ]);
        assert_ne!(rows[0].parent_colors[1], rows[0].node_color);
        // The feature commit sits in the merge lane and carries that color.
        assert_eq!(rows[1].node_color, rows[0].parent_colors[1]);
    }

    #[test]
    fn graph_layout_colors_never_give_two_neighboring_lanes_the_same_color() {
        let mut commits: Vec<GraphCommit> = (0..12).map(|i| rev(&format!("tip{i}"), &["base"])).collect();
        commits.push(rev("base", &[]));
        let rows = lay(&commits);
        // Every tip after the first joins tip0's lane at once, so the lane it is drawn beside is tip0's.
        for row in &rows[1..12] {
            assert_ne!(row.node_color, rows[0].node_color);
        }
        for row in &rows {
            assert!(row.node_color < 7);
        }
    }

    #[test]
    fn graph_layout_colors_allocate_a_new_branch_tip_near_its_first_parents_waiting_lane() {
        let rows = lay(&[
            rev("rootA", &[]),
            rev("tip0", &["x0"]),
            rev("tip1", &["x1"]),
            rev("tip2", &["x2"]),
            rev("tip3", &["x3"]),
            rev("tip4", &["x4"]),
            rev("tip5", &["p"]),
            rev("rootB", &[]),
            rev("x0", &[]),
            rev("y", &["p"]),
        ]);
        let p_waiting_lane = rows[6].lane;
        let y = &rows[rows.len() - 1];
        assert_eq!(y.object_id, "y");
        assert!(y.lane.abs_diff(p_waiting_lane) <= 1, "{y:?}");
    }

    #[test]
    fn graph_layout_colors_bend_a_first_parent_edge_into_the_lane_already_expecting_that_parent() {
        let rows = lay(&[rev("x", &["r"]), rev("y", &["r"]), rev("r", &[])]);
        assert_eq!(rows[1].parent_lanes, [rows[0].lane]);
        assert_eq!(rows[1].parent_colors, [rows[1].node_color]);
        assert!(rows[2].pass_through_lanes.is_empty());
    }

    #[test]
    fn graph_layout_colors_color_pass_through_lines_with_the_color_of_the_lane_they_belong_to() {
        let rows = lay(&[rev("x", &["r"]), rev("y", &["r"]), rev("r", &[])]);
        assert_eq!(rows[1].pass_through_colors, [rows[0].node_color]);
    }

    #[test]
    fn graph_layout_colors_are_deterministic_and_honor_a_smaller_color_count() {
        let commits = [
            rev("a", &["b"]),
            rev("c", &["b"]),
            rev("d", &["b"]),
            rev("b", &[]),
        ];
        assert_eq!(lay(&commits), lay(&commits));
        let rows = layout_revision_graph(&commits, 4, &GraphLayoutOptions::default());
        assert!(rows.iter().all(|r| r.node_color < 4));
    }

    // describe "layoutRevisionGraph branch-family colors"
    fn tip_color(commit: GraphCommit) -> usize {
        lay(&[commit, rev("b", &[])])[0].node_color
    }

    #[test]
    fn graph_layout_family_gives_a_tip_with_a_recognizable_name_its_familys_fixed_slot() {
        let color = tip_color(rev("f", &["b"]).with_ref(RefKind::Head, "feature/login"));
        assert_eq!(color, DEFAULT_GRAPH_COLOR_COUNT + 2);
    }

    #[test]
    fn graph_layout_family_gives_every_branch_of_the_same_family_the_same_slot_even_side_by_side() {
        let rows = lay(&[
            rev("a", &["1"]).with_ref(RefKind::Head, "feature/login"),
            rev("b", &["1"]).with_ref(RefKind::Head, "feature/signup"),
            rev("1", &[]),
        ]);
        assert_eq!(rows[0].node_color, rows[1].node_color);
    }

    #[test]
    fn graph_layout_family_falls_back_to_the_hash_picked_palette_for_a_tip_with_no_recognizable_name() {
        let color = tip_color(rev("f", &["b"]).with_ref(RefKind::Head, "spike/try-something"));
        assert!(color < DEFAULT_GRAPH_COLOR_COUNT);
    }

    #[test]
    fn graph_layout_family_classifies_a_remote_tracking_branch_ref_the_same_as_a_local_one() {
        let color = tip_color(rev("f", &["b"]).with_ref(RefKind::Remote, "hotfix/auth"));
        assert_eq!(color, DEFAULT_GRAPH_COLOR_COUNT + 4);
    }

    #[test]
    fn graph_layout_family_ignores_a_tag_ref_when_picking_a_tips_family() {
        let color = tip_color(rev("f", &["b"]).with_ref(RefKind::Tag, "feature-flag-on"));
        assert!(color < DEFAULT_GRAPH_COLOR_COUNT);
    }

    // describe "layoutRevisionGraph with priorityId (the checked-out commit)"
    #[test]
    fn graph_layout_priority_keeps_the_active_line_in_lane_0_even_when_another_branch_is_listed_first() {
        let rows = lay_priority(
            &[
                rev("e", &["b"]),
                rev("d", &["b"]),
                rev("b", &["a"]),
                rev("a", &[]),
            ],
            "d",
        );
        assert_eq!(lanes(&rows), [1, 0, 0, 0]);
        assert!(rows[1].is_branch_tip);
    }

    #[test]
    fn graph_layout_priority_joins_a_branch_forking_below_the_active_tip_at_the_fork_commits_row() {
        let rows = lay_priority(
            &[
                rev("e", &["b"]),
                rev("d", &["c"]),
                rev("c", &["b"]),
                rev("b", &["a"]),
                rev("a", &[]),
            ],
            "d",
        );
        // e keeps its own lane beside the spine all the way down to b ...
        assert_eq!(rows[0].parent_lanes, [1]);
        assert_eq!(rows[1].pass_through_lanes, [1]);
        assert_eq!(rows[2].pass_through_lanes, [1]);
        // ... and bends into b's node there.
        assert_eq!(rows[3].lane, 0);
        assert_eq!(rows[3].join_lanes, [1]);
        assert!(!rows[3].is_branch_tip);
    }

    #[test]
    fn graph_layout_priority_never_puts_another_branch_in_lane_0_above_the_active_tip() {
        let rows = lay_priority(
            &[rev("9", &["8"]), rev("8", &[]), rev("d", &["a"]), rev("a", &[])],
            "d",
        );
        assert_eq!((rows[0].lane, rows[1].lane, rows[2].lane), (1, 1, 0));
    }

    #[test]
    fn graph_layout_priority_lays_out_as_before_without_a_priority_id() {
        let rows = lay(&[
            rev("e", &["b"]),
            rev("d", &["b"]),
            rev("b", &["a"]),
            rev("a", &[]),
        ]);
        assert_eq!(lanes(&rows), [0, 1, 0, 0]);
        assert!(rows.iter().all(|r| r.join_lanes.is_empty()));
    }

    // Edge (P2-01): empty history, one commit, octopus merge, a duplicate parent id, parents beyond the page.
    #[test]
    fn graph_layout_edge_empty_single_octopus_and_unloaded_parents() {
        assert!(lay(&[]).is_empty());
        let single = lay(&[rev("a", &[])]);
        assert_eq!(
            (single[0].lane, single[0].lane_count, single[0].is_branch_tip),
            (0, 0, true)
        );
        // Octopus: one merge of four parents opens three more lanes, each with its own colour.
        let octopus = lay(&[
            rev("m", &["a", "b", "c", "d"]),
            rev("a", &[]),
            rev("b", &[]),
            rev("c", &[]),
            rev("d", &[]),
        ]);
        assert_eq!(octopus[0].parent_lanes, [0, 1, 2, 3]);
        assert_eq!(octopus[0].lane_count, 4);
        // Parents that are not in the page: the lanes stay open to the end and the rows are still valid.
        let paged = lay(&[rev("c", &["b"]), rev("b", &["not-loaded"])]);
        assert_eq!(paged[1].parent_lanes, [0]);
        assert_eq!(paged[1].lane_count, 1);
    }
}
