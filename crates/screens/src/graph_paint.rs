//! The geometry of the revision grid's graph column, as shapes in a row's own coordinates (x from the column's left edge,
//! y from the row's top). Nothing is drawn here: `revision_grid` turns the shapes into egui strokes. Ported: $SRC
//! `apps/desktop/src/renderer/browse/revision-grid/graph-cell.tsx` (mac skin) and the pseudo-row derivations of
//! `revision-grid.tsx` (`getPseudoLane`, `getBridges`, `getHeadPassThrough`, `getJoinLanesFromAbove`, `getSpanSlices`).

use gx_graph::{
    GraphRow, GraphRowHighlight, GraphRowSpans, GraphSpan, GraphSpanGap, GraphSpanKind, GraphSpanLayout,
};

/// Distance between two lanes' centres.
pub const LANE_WIDTH: f32 = 18.0;
/// Space left of the first lane (and right of the last).
pub const LANE_PAD: f32 = 8.0;
/// A node's radius.
pub const DOT_RADIUS: f32 = 5.5;
/// The checked-out commit's radius.
pub const HEAD_RADIUS: f32 = 9.0;
/// Stroke width of every line and curve.
pub const LINE_WIDTH: f32 = 2.0;
/// Dash and gap of the working-tree dot's outline.
pub const HOLLOW_DASH: [f32; 2] = [1.6, 2.0];
/// Width of the white ring around the checked-out commit's node.
pub const HEAD_RING: f32 = 1.6;

/// Centre x of a lane.
pub fn lane_x(lane: usize) -> f32 {
    LANE_PAD + lane as f32 * LANE_WIDTH + LANE_WIDTH / 2.0
}

/// Width of the graph column for `lanes` lanes.
pub fn column_width(lanes: usize) -> f32 {
    lanes as f32 * LANE_WIDTH + LANE_PAD * 2.0
}

/// A colour slot of the layout, and whether the line belongs to the active branch (otherwise it is drawn dim grey).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ink {
    pub slot: usize,
    pub relative: bool,
}

/// What kind of row a node belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Commit,
    /// "Uncommitted changes": a hollow dashed dot.
    Worktree,
    /// "Staged changes": a solid dot.
    Index,
}

/// How a node is filled and outlined.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeStyle {
    /// Filled with the lane colour.
    Plain,
    /// The checked-out commit: filled, with a white ring.
    Head,
    /// Window-coloured fill, dashed outline in the lane colour.
    Hollow,
    /// Filled and outlined in the lane colour.
    Staged,
}

/// One piece of a row's graph.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// A straight 2 px line. `clip` cuts it to the row box (bridge slices).
    Line {
        from: [f32; 2],
        to: [f32; 2],
        ink: Ink,
        clip: bool,
    },
    /// A cubic Bézier of 2 px: start, two control points, end.
    Curve {
        points: [[f32; 2]; 4],
        ink: Ink,
        clip: bool,
    },
    /// A node: a circle, or a rounded square when the commit carries refs.
    Node {
        center: [f32; 2],
        radius: f32,
        square: bool,
        ink: Ink,
        style: NodeStyle,
    },
}

/// A lane borrowed from HEAD's row for the pseudo rows above it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PassLane {
    pub lane: usize,
    pub color: usize,
    pub relative: bool,
}

/// An edge drawn as one curve across the pseudo rows (see `getBridges`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bridge {
    pub from_lane: usize,
    pub to_lane: usize,
    pub color: usize,
    pub relative: bool,
    /// Rows between the source row and the target row.
    pub span: usize,
    /// This row's distance below the source row.
    pub offset: usize,
}

/// This row's slice of a lane change that is spread over rows (`GraphSpanSlice`): one curve from (`from_lane`, the centre of the row
/// `from_offset` rows from this one) to (`to_lane`, `to_offset`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpanSlice {
    pub from_lane: usize,
    pub to_lane: usize,
    pub from_offset: f32,
    pub to_offset: f32,
    pub color: usize,
    pub relative: bool,
}

/// The spread lane changes of the loaded page, with what is needed to draw them.
#[derive(Clone, Copy)]
pub struct Spans<'a> {
    pub layout: &'a GraphSpanLayout,
    /// The pseudo rows above HEAD, which the curves cross.
    pub gap: Option<GraphSpanGap>,
    /// The highlight of every layout row, when HEAD is loaded.
    pub highlights: &'a [GraphRowHighlight],
}

/// A row that no spread lane change crosses.
static NO_SPANS: GraphRowSpans = GraphRowSpans {
    spans: Vec::new(),
    held_edges: Vec::new(),
    held_arrivals: Vec::new(),
    held_joins: Vec::new(),
    hidden_lanes: Vec::new(),
    top_cut_lanes: Vec::new(),
    bottom_cut_lanes: Vec::new(),
};

/// The layout row directly above, when it is a commit row.
#[derive(Clone, Copy)]
pub struct Previous<'a> {
    pub graph: &'a GraphRow,
    pub highlight: Option<&'a GraphRowHighlight>,
}

/// Everything one row's graph needs (`GraphCellProps`).
pub struct Cell<'a> {
    pub kind: NodeKind,
    pub graph: Option<&'a GraphRow>,
    pub fallback_lane: usize,
    pub fallback_color: usize,
    pub has_refs: bool,
    pub is_head: bool,
    pub force_incoming: bool,
    pub forced_arrival_lane: Option<usize>,
    pub force_outgoing: bool,
    pub forced_outgoing_lane: Option<usize>,
    pub highlight: Option<&'a GraphRowHighlight>,
    pub previous: Option<Previous<'a>>,
    pub pass_through: &'a [PassLane],
    pub hold_bends: bool,
    pub bridges: &'a [Bridge],
    pub join_lanes_from_above: Option<&'a [usize]>,
    /// What this row leaves to the curves that cross it.
    pub spans: &'a GraphRowSpans,
    pub slices: &'a [SpanSlice],
}

/// The shapes of one row's graph, in drawing order (lines first, the node last).
pub fn cell_shapes(cell: &Cell<'_>, height: f32) -> Vec<Shape> {
    let center_y = height / 2.0;
    let own_lane = cell.graph.map_or(cell.fallback_lane, |g| g.lane);
    let own_x = lane_x(own_lane);
    let own_color = cell.graph.map_or(cell.fallback_color, |g| g.node_color);
    // The draw order of the original: pass-through lines, the line in, arrivals, joins, bridges, spread curves, the pseudo
    // connector's arrival, the lines out, the node on top.
    let mut shapes = Vec::new();
    pass_through(cell, height, &mut shapes);
    incoming(cell, own_x, center_y, own_color, &mut shapes);
    arrivals(cell, center_y, height, &mut shapes);
    joins(cell, own_x, center_y, &mut shapes);
    bridges(cell, center_y, height, &mut shapes);
    span_slices(cell, center_y, height, &mut shapes);
    forced_arrival(cell, own_x, center_y, own_color, height, &mut shapes);
    outgoing(cell, own_x, center_y, own_color, height, &mut shapes);
    shapes.push(node(cell, own_x, center_y, own_color));
    shapes
}

/// The relative flag of a part of the row's own highlight (`isPartRelative`): no highlight info means highlighted.
fn node_relative(highlight: Option<&GraphRowHighlight>) -> bool {
    highlight.is_none_or(|h| h.is_relative)
}

fn incoming_relative(highlight: Option<&GraphRowHighlight>) -> bool {
    highlight.is_none_or(|h| h.incoming_relative)
}

/// Whether a line runs straight down into `lane` from the row above (`hasStraightFromAbove`); unknown counts as yes.
fn has_straight_from_above(previous: Option<&Previous<'_>>, lane: usize) -> bool {
    let Some(previous) = previous else {
        return true;
    };
    let above = previous.graph;
    above.pass_through_lanes.contains(&lane) || (above.lane == lane && above.parent_lanes.contains(&lane))
}

/// A bending edge of the row above lands in `lane` (`isBendOnly`).
fn is_bend_only(previous: Option<&Previous<'_>>, lane: usize) -> bool {
    previous.is_some_and(|p| {
        p.graph
            .parent_lanes
            .iter()
            .any(|&l| l == lane && l != p.graph.lane)
    })
}

/// Where a pass-through line starts (`getLineStartY`): at the centre only for a lane the bend itself opens.
fn line_start_y(previous: Option<&Previous<'_>>, lane: usize, height: f32) -> f32 {
    if is_bend_only(previous, lane) && !has_straight_from_above(previous, lane) {
        return height / 2.0;
    }
    0.0
}

/// The ink of a pass-through lane of `graph` (`getPassThroughColor`).
fn pass_ink(graph: &GraphRow, highlight: Option<&GraphRowHighlight>, index: usize) -> Ink {
    Ink {
        slot: graph.pass_through_colors.get(index).copied().unwrap_or(0),
        relative: highlight.is_none_or(|h| h.pass_through_relative.get(index).copied().unwrap_or(true)),
    }
}

/// The ink the line in `lane` had just above a curve that lands in it at this row's centre, when it differs (`getLandingColorAbove`).
fn landing_ink_above(cell: &Cell<'_>, lane: usize, ink: Ink) -> Option<Ink> {
    // Only a curve that started in an earlier row ends here.
    let landing = cell
        .slices
        .iter()
        .any(|s| s.to_lane == lane && s.to_offset == 0.0 && s.from_offset < 0.0);
    let above = cell.previous.as_ref().filter(|_| landing)?;
    let index = above.graph.pass_through_lanes.iter().position(|&l| l == lane)?;
    Some(pass_ink(above.graph, above.highlight, index)).filter(|above| *above != ink)
}

fn pass_through(cell: &Cell<'_>, height: f32, out: &mut Vec<Shape>) {
    // 1. A real row: the layout's own pass-through lanes, each in its own colour.
    if let Some(graph) = cell.graph {
        for (index, &lane) in graph.pass_through_lanes.iter().enumerate() {
            // A curve that lands in the lane at this row's centre starts its line there, one that leaves it ends it there.
            let y1 = if cell.spans.top_cut_lanes.contains(&lane) {
                height / 2.0
            } else {
                line_start_y(cell.previous.as_ref(), lane, height)
            };
            let y2 = if cell.spans.bottom_cut_lanes.contains(&lane) {
                height / 2.0
            } else {
                height
            };
            // A curve carries the line across this row instead.
            if cell.spans.hidden_lanes.contains(&lane) || y1 >= y2 {
                continue;
            }
            let ink = pass_ink(graph, cell.highlight, index);
            let mut line = |from: f32, to: f32, ink: Ink| {
                out.push(Shape::Line {
                    from: [lane_x(lane), from],
                    to: [lane_x(lane), to],
                    ink,
                    clip: false,
                });
            };
            // A curve merges into the line at the centre: above it the line is still the one that came down the lane.
            match landing_ink_above(cell, lane, ink) {
                Some(above) if y1 < height / 2.0 && y2 > height / 2.0 => {
                    line(y1, height / 2.0, above);
                    line(height / 2.0, y2, ink);
                }
                _ => line(y1, y2, ink),
            }
        }
        return;
    }
    // 2. A pseudo row: the lanes borrowed from HEAD, straight and full height.
    for lane in cell.pass_through {
        if cell.spans.hidden_lanes.contains(&lane.lane) {
            continue;
        }
        out.push(Shape::Line {
            from: [lane_x(lane.lane), 0.0],
            to: [lane_x(lane.lane), height],
            ink: Ink {
                slot: lane.color,
                relative: lane.relative,
            },
            clip: false,
        });
    }
}

fn incoming(cell: &Cell<'_>, own_x: f32, center_y: f32, own_color: usize, out: &mut Vec<Shape>) {
    // A branch tip, or a lane the row above only just opened with a bend, has nothing coming straight down it; a curve that lands on the
    // node brings the line itself.
    let has_incoming = cell.graph.is_some_and(|g| {
        !g.is_branch_tip
            && has_straight_from_above(cell.previous.as_ref(), g.lane)
            && !cell.spans.top_cut_lanes.contains(&g.lane)
    });
    if !has_incoming && !cell.force_incoming {
        return;
    }
    out.push(Shape::Line {
        from: [own_x, 0.0],
        to: [own_x, center_y],
        ink: Ink {
            slot: own_color,
            relative: incoming_relative(cell.highlight),
        },
        clip: false,
    });
}

/// How far a control point's x slides from a vertical tangent toward the curve's middle (`tangentSlide`).
fn tangent_slide(dx_full: f32, height: f32) -> f32 {
    let ratio = dx_full.abs() / height;
    if ratio <= 1.0 {
        return 0.0;
    }
    0.5 * (1.0 - 1.0 / ratio)
}

/// First half of an edge's S-curve, from the node down to the row's bottom edge (`getOutgoingPath`).
fn outgoing_path(own_x: f32, parent_x: f32, center_y: f32, height: f32, ink: Ink, clip: bool) -> Shape {
    if own_x == parent_x {
        return Shape::Line {
            from: [own_x, center_y],
            to: [own_x, height],
            ink,
            clip,
        };
    }
    let dx_full = parent_x - own_x;
    let slide = tangent_slide(dx_full, height);
    let mid_x = (own_x + parent_x) / 2.0;
    let cp1_x = own_x + dx_full * slide / 2.0;
    let cp2_x = (3.0 * own_x + parent_x) / 4.0 + dx_full * slide / 4.0;
    Shape::Curve {
        points: [
            [own_x, center_y],
            [cp1_x, center_y + height / 4.0],
            [cp2_x, center_y + 3.0 * height / 8.0],
            [mid_x, height],
        ],
        ink,
        clip,
    }
}

/// Second half of the same curve, in the next row: from its top edge to the parent's lane at the centre (`getArrivalPath`).
fn arrival_points(from_x: f32, parent_x: f32, center_y: f32, height: f32) -> [[f32; 2]; 4] {
    let dx_full = parent_x - from_x;
    let slide = tangent_slide(dx_full, height);
    let mid_x = (from_x + parent_x) / 2.0;
    let cp1_x = (from_x + 3.0 * parent_x) / 4.0 - dx_full * slide / 4.0;
    let cp2_x = parent_x - dx_full * slide / 2.0;
    [
        [mid_x, 0.0],
        [cp1_x, center_y / 4.0],
        [cp2_x, center_y / 2.0],
        [parent_x, center_y],
    ]
}

fn arrivals(cell: &Cell<'_>, center_y: f32, height: f32, out: &mut Vec<Shape>) {
    // Pseudo rows never receive an arrival (their bends are bridges); neither does a row with no row above.
    let (Some(graph), Some(previous)) = (cell.graph, cell.previous.as_ref()) else {
        return;
    };
    let from_x = lane_x(previous.graph.lane);
    let relative = node_relative(previous.highlight);
    for (index, &parent_lane) in previous.graph.parent_lanes.iter().enumerate() {
        // Only edges that change lane bend into this row, unless a spread curve draws them.
        if parent_lane == previous.graph.lane || cell.spans.held_arrivals.contains(&index) {
            continue;
        }
        let slot = previous
            .graph
            .parent_colors
            .get(index)
            .copied()
            .unwrap_or(previous.graph.node_color);
        let parent_x = lane_x(parent_lane);
        let mut points = arrival_points(from_x, parent_x, center_y, height);
        // A lane that ends at this row by joining the node lands on the node instead (`getArrivalOrJoinPath`).
        if graph.join_lanes.contains(&parent_lane) {
            points[2] = [lane_x(graph.lane), center_y / 2.0];
            points[3] = [lane_x(graph.lane), center_y];
        }
        out.push(Shape::Curve {
            points,
            ink: Ink { slot, relative },
            clip: false,
        });
    }
}

fn is_join_from_above(cell: &Cell<'_>, lane: usize) -> bool {
    match cell.join_lanes_from_above {
        Some(lanes) => lanes.contains(&lane),
        None => has_straight_from_above(cell.previous.as_ref(), lane),
    }
}

fn joins(cell: &Cell<'_>, own_x: f32, center_y: f32, out: &mut Vec<Shape>) {
    let Some(graph) = cell.graph else {
        return;
    };
    for (index, &lane) in graph.join_lanes.iter().enumerate() {
        // A lane the row above only just bent into already lands on the node (its arrival curve); a spread curve brings its own.
        if !is_join_from_above(cell, lane) || cell.spans.held_joins.contains(&lane) {
            continue;
        }
        let from_x = lane_x(lane);
        let relative = cell
            .highlight
            .is_none_or(|h| h.join_relative.get(index).copied().unwrap_or(true));
        out.push(Shape::Curve {
            points: [
                [from_x, 0.0],
                [from_x, center_y * 0.6],
                [own_x, center_y * 0.4],
                [own_x, center_y],
            ],
            ink: Ink {
                slot: graph.join_colors.get(index).copied().unwrap_or(0),
                relative,
            },
            clip: false,
        });
    }
}

/// One slice of a bridge: straight down the source lane, then one S-curve into the target (`getBridgePath`).
fn bridges(cell: &Cell<'_>, center_y: f32, height: f32, out: &mut Vec<Shape>) {
    for bridge in cell.bridges {
        let from_x = lane_x(bridge.from_lane);
        let to_x = lane_x(bridge.to_lane);
        let start_y = center_y - bridge.offset as f32 * height;
        let end_y = start_y + bridge.span as f32 * height;
        let dx = to_x - from_x;
        let bend_rows = (bridge.span as f32).min(((dx.abs() / height).ceil()).max(1.0));
        let bend_y = end_y - bend_rows * height;
        let mid_y = bend_y + (end_y - bend_y) / 2.0;
        let ink = Ink {
            slot: bridge.color,
            relative: bridge.relative,
        };
        if bend_y > start_y {
            out.push(Shape::Line {
                from: [from_x, start_y],
                to: [from_x, bend_y],
                ink,
                clip: true,
            });
        }
        out.push(Shape::Curve {
            points: [[from_x, bend_y], [from_x, mid_y], [to_x, mid_y], [to_x, end_y]],
            ink,
            clip: true,
        });
    }
}

/// This row's slice of each spread curve: one S-curve over all its rows, vertical at both ends, bent halfway (`getSpanPath`).
fn span_slices(cell: &Cell<'_>, center_y: f32, height: f32, out: &mut Vec<Shape>) {
    for slice in cell.slices {
        let (from_x, to_x) = (lane_x(slice.from_lane), lane_x(slice.to_lane));
        let start_y = center_y + slice.from_offset * height;
        let end_y = center_y + slice.to_offset * height;
        let mid_y = (start_y + end_y) / 2.0;
        out.push(Shape::Curve {
            points: [[from_x, start_y], [from_x, mid_y], [to_x, mid_y], [to_x, end_y]],
            ink: Ink {
                slot: slice.color,
                relative: slice.relative,
            },
            clip: true,
        });
    }
}

fn forced_arrival(
    cell: &Cell<'_>,
    own_x: f32,
    center_y: f32,
    own_color: usize,
    height: f32,
    out: &mut Vec<Shape>,
) {
    let Some(lane) = cell.forced_arrival_lane else {
        return;
    };
    out.push(Shape::Curve {
        points: arrival_points(lane_x(lane), own_x, center_y, height),
        ink: Ink {
            slot: own_color,
            relative: true,
        },
        clip: false,
    });
}

fn outgoing(cell: &Cell<'_>, own_x: f32, center_y: f32, own_color: usize, height: f32, out: &mut Vec<Shape>) {
    // 1. A pseudo row: the connector toward the next pseudo row or HEAD, in the lane colour, never dimmed.
    let Some(graph) = cell.graph else {
        if cell.force_outgoing {
            let target = lane_x(cell.forced_outgoing_lane.unwrap_or(cell.fallback_lane));
            out.push(outgoing_path(
                own_x,
                target,
                center_y,
                height,
                Ink {
                    slot: own_color,
                    relative: true,
                },
                false,
            ));
        }
        return;
    };
    // 2. A real row: one edge per parent, each in its own colour, dimmed with the commit it leaves.
    for (index, &parent_lane) in graph.parent_lanes.iter().enumerate() {
        // The commit above the pseudo rows leaves its lane-changing edges to the bridge curve.
        if cell.hold_bends && parent_lane != graph.lane {
            continue;
        }
        // An edge that is spread over rows is a curve of its own.
        if cell.spans.held_edges.contains(&index) {
            continue;
        }
        let slot = graph.parent_colors.get(index).copied().unwrap_or(own_color);
        let ink = Ink {
            slot,
            relative: node_relative(cell.highlight),
        };
        out.push(outgoing_path(
            own_x,
            lane_x(parent_lane),
            center_y,
            height,
            ink,
            false,
        ));
    }
}

fn node(cell: &Cell<'_>, own_x: f32, center_y: f32, own_color: usize) -> Shape {
    let ink = Ink {
        slot: own_color,
        relative: node_relative(cell.highlight),
    };
    let center = [own_x, center_y];
    // 1. The two artificial rows: a hollow dashed dot (working tree) or a solid one (staged).
    if cell.kind != NodeKind::Commit {
        let style = if cell.kind == NodeKind::Index {
            NodeStyle::Staged
        } else {
            NodeStyle::Hollow
        };
        return Shape::Node {
            center,
            radius: DOT_RADIUS,
            square: false,
            ink,
            style,
        };
    }
    // 2. A commit: a circle, or a rounded square when it carries refs; the checked-out one is larger with a white ring.
    if cell.is_head {
        return Shape::Node {
            center,
            radius: HEAD_RADIUS,
            square: cell.has_refs,
            ink,
            style: NodeStyle::Head,
        };
    }
    Shape::Node {
        center,
        radius: DOT_RADIUS,
        square: cell.has_refs,
        ink,
        style: NodeStyle::Plain,
    }
}

/// What the layout knows about one grid row, for the derivations below.
#[derive(Clone, Copy)]
pub struct RowGraph<'a> {
    pub kind: NodeKind,
    /// The commit's place in the layout; none for a pseudo row.
    pub layout_index: Option<usize>,
    pub graph: Option<&'a GraphRow>,
    pub highlight: Option<&'a GraphRowHighlight>,
    pub has_refs: bool,
    pub is_head: bool,
}

/// The rows of the grid. They are asked for one by one: a history has a hundred thousand of them, and a frame draws about twenty.
pub trait GraphRows<'a> {
    /// The row at `index`; `None` beyond the last.
    fn row(&self, index: usize) -> Option<RowGraph<'a>>;
    /// The row of the checked-out commit.
    fn head_row(&self) -> Option<usize>;
    /// How many rows are no commits.
    fn pseudo_count(&self) -> usize;
}

/// Rows that are all there already.
impl<'a, T: AsRef<[RowGraph<'a>]>> GraphRows<'a> for T {
    fn row(&self, index: usize) -> Option<RowGraph<'a>> {
        self.as_ref().get(index).copied()
    }
    fn head_row(&self) -> Option<usize> {
        let is_head = |r: &RowGraph<'_>| r.is_head && r.kind == NodeKind::Commit;
        self.as_ref().iter().position(is_head)
    }
    fn pseudo_count(&self) -> usize {
        let rows = self.as_ref().iter();
        rows.filter(|r| r.kind != NodeKind::Commit).count()
    }
}

/// The checked-out commit's line, which the pseudo rows sit on (`HeadLine`).
#[derive(Clone, Copy)]
pub struct HeadLine<'a> {
    pub lane: usize,
    pub color: usize,
    pub graph: Option<&'a GraphRow>,
    /// HEAD's own highlight flags, which the lanes the pseudo rows borrow keep.
    pub highlight: Option<&'a GraphRowHighlight>,
    /// The lane of the pseudo rows' dots.
    pub pseudo_lane: usize,
    /// The commit row right above the pseudo block, with its grid index.
    pub above: Option<(usize, &'a GraphRow)>,
    /// HEAD's grid index.
    pub row_index: Option<usize>,
}

/// Finds HEAD in the grid rows and works out where the pseudo rows' dots go.
pub fn head_line<'a>(rows: &impl GraphRows<'a>) -> HeadLine<'a> {
    // 1. HEAD's grid row; without it (not in the loaded page) the pseudo rows borrow nothing.
    let head_row = rows.head_row().and_then(|index| Some((index, rows.row(index)?)));
    let Some((head_index, head)) = head_row else {
        return HeadLine {
            lane: 0,
            color: 0,
            graph: None,
            highlight: None,
            pseudo_lane: 0,
            above: None,
            row_index: None,
        };
    };
    let graph = head.graph;
    // 2. The commit row right before the pseudo block on top of HEAD; none when no pseudo row sits between them.
    let mut above_index = head_index;
    let is_pseudo = |index: usize| rows.row(index).is_some_and(|r| r.kind != NodeKind::Commit);
    while above_index > 0 && is_pseudo(above_index - 1) {
        above_index -= 1;
    }
    let above = if above_index == head_index || above_index == 0 {
        None
    } else {
        let above = rows.row(above_index - 1).and_then(|r| r.graph);
        above.map(|g| (above_index - 1, g))
    };
    HeadLine {
        lane: graph.map_or(0, |g| g.lane),
        color: graph.map_or(0, |g| g.node_color),
        graph,
        highlight: head.highlight,
        pseudo_lane: pseudo_lane(graph, above.map(|(_, g)| g)),
        above,
        row_index: Some(head_index),
    }
}

/// Lane of the pseudo rows' dots (`getPseudoLane`).
pub fn pseudo_lane(graph: Option<&GraphRow>, above: Option<&GraphRow>) -> usize {
    let Some(graph) = graph else {
        return 0;
    };
    // 1. HEAD is a branch tip: its lane is free above it, so the dots extend it.
    if graph.is_branch_tip {
        return graph.lane;
    }
    // 2. Otherwise a free neighbour lane, right first, but not on the side a bridge comes in from.
    let occupied = |lane: usize| {
        graph.pass_through_lanes.contains(&lane) || graph.join_lanes.contains(&lane) || graph.lane == lane
    };
    let bridge_side = bridge_side(graph.lane, above);
    let right = graph.lane + 1;
    if !occupied(right) && bridge_side != 1 {
        return right;
    }
    if graph.lane > 0 {
        let left = graph.lane - 1;
        if !occupied(left) && bridge_side != -1 {
            return left;
        }
    }
    // 3. Both neighbours busy: share HEAD's column.
    graph.lane
}

/// Which side of HEAD's lane (-1 left, 1 right, 0 none) the commit above the pseudo rows bends in from.
fn bridge_side(head_lane: usize, above: Option<&GraphRow>) -> i32 {
    match above {
        Some(above) if above.parent_lanes.iter().any(|&l| l != above.lane) => {
            match above.lane.cmp(&head_lane) {
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Greater => 1,
                std::cmp::Ordering::Equal => 0,
            }
        }
        _ => 0,
    }
}

/// The graph column's width in lanes: the widest layout row, and the pseudo lane when there are pseudo rows.
pub fn lanes_needed(layout_lanes: usize, has_pseudo_rows: bool, head: &HeadLine<'_>) -> usize {
    // The pseudo rows may sit in a lane beside HEAD that the layout never reserved, so it must fit too.
    let pseudo = if has_pseudo_rows { head.pseudo_lane + 1 } else { 1 };
    pseudo.max(layout_lanes)
}

/// The pseudo rows as extra rows right above HEAD, which the spread curves cross like any other row (`getSpanGap`).
pub fn span_gap<'a>(rows: &impl GraphRows<'a>, head: &HeadLine<'_>) -> Option<GraphSpanGap> {
    let pseudo = rows.pseudo_count();
    let before_row = rows.row(head.row_index?)?.layout_index?;
    (pseudo > 0 && head.graph.is_some()).then_some(GraphSpanGap {
        before_row,
        rows: pseudo,
        lane: head.pseudo_lane,
    })
}

/// What the spread curves mean for grid row `index`: the parts of its own drawing they replace, and its slice of each
/// (`getRowSpans`, `getSpanSlices`, `getPseudoSpanSlices`).
fn row_spans<'a, 'r>(
    rows: &impl GraphRows<'r>,
    head: &HeadLine<'_>,
    spans: Option<Spans<'a>>,
    index: usize,
) -> (&'a GraphRowSpans, Vec<SpanSlice>) {
    let nothing = (&NO_SPANS, Vec::new());
    let Some(spans) = spans else {
        return nothing;
    };
    // 1. A layout row is drawn lower by the pseudo rows above it.
    let y_of = |row: usize| match spans.gap {
        Some(gap) if row >= gap.before_row => row + gap.rows,
        _ => row,
    };
    // 2. A pseudo row's place is counted up from HEAD's, which it sits right above.
    let (own, y) = match (
        rows.row(index).and_then(|r| r.layout_index),
        spans.gap,
        head.row_index,
    ) {
        (Some(row), _, _) => match spans.layout.rows.get(row) {
            Some(own) => (own, y_of(row)),
            None => return nothing,
        },
        (None, Some(gap), Some(head_index)) if index < head_index => {
            (&spans.layout.gap, y_of(gap.before_row) - (head_index - index))
        }
        _ => return nothing,
    };
    // 3. An edge is dimmed with the commit it leaves, a join with the line it ends.
    let relative = |span: &GraphSpan| match span.kind {
        GraphSpanKind::Edge => spans.highlights.get(span.from_row).is_none_or(|h| h.is_relative),
        GraphSpanKind::Join => spans
            .highlights
            .get(span.to_row)
            .is_none_or(|h| h.join_relative.get(span.index).copied().unwrap_or(true)),
    };
    let slices = own.spans.iter().map(|span| SpanSlice {
        from_lane: span.from_lane,
        to_lane: span.to_lane,
        from_offset: span.from_y as f32 - y as f32,
        to_offset: span.to_y as f32 - y as f32,
        color: span.color,
        relative: relative(span),
    });
    (own, slices.collect())
}

/// The shapes of grid row `index` (`renderGraphNode`).
pub fn row_shapes<'a>(
    rows: &impl GraphRows<'a>,
    head: &HeadLine<'_>,
    spans: Option<Spans<'_>>,
    index: usize,
    height: f32,
) -> Vec<Shape> {
    let Some(row) = rows.row(index) else {
        return Vec::new();
    };
    let has_pseudo = rows.pseudo_count() > 0;
    let head_adjacent = has_pseudo && head.row_index.is_some();
    // The commit row directly above (not a pseudo row), whose bending edges finish here.
    let previous = index
        .checked_sub(1)
        .and_then(|i| rows.row(i))
        .filter(|r| r.kind == NodeKind::Commit)
        .and_then(|r| {
            r.graph.map(|graph| Previous {
                graph,
                highlight: r.highlight,
            })
        });
    let bridges = bridges_for(head, index, rows);
    let (own_spans, slices) = row_spans(rows, head, spans, index);
    // 1. A commit row.
    if row.kind == NodeKind::Commit {
        let below_uncommitted = has_pseudo && row.is_head;
        let join_from_above = join_lanes_from_above(below_uncommitted, head);
        return cell_shapes(
            &Cell {
                kind: NodeKind::Commit,
                graph: row.graph,
                fallback_lane: 0,
                fallback_color: 0,
                has_refs: row.has_refs,
                is_head: row.is_head,
                // Straight in from the pseudo rows only when they share HEAD's lane; otherwise the connector arrives
                // as a curve from the pseudo lane.
                force_incoming: below_uncommitted && head.pseudo_lane == head.lane,
                forced_arrival_lane: (below_uncommitted && head.pseudo_lane != head.lane)
                    .then_some(head.pseudo_lane),
                force_outgoing: false,
                forced_outgoing_lane: None,
                highlight: row.highlight,
                previous,
                pass_through: &[],
                // The commit right above the pseudo rows leaves its lane-changing edges to the bridge curve.
                hold_bends: head.above.is_some_and(|(above_index, _)| above_index == index),
                bridges: &bridges,
                join_lanes_from_above: join_from_above.as_deref(),
                spans: own_spans,
                slices: &slices,
            },
            height,
        );
    }
    // 2. A pseudo row: no layout row of its own; it sits on HEAD's line and borrows HEAD's lanes.
    let previous_is_worktree = index
        .checked_sub(1)
        .and_then(|i| rows.row(i))
        .is_some_and(|r| r.kind == NodeKind::Worktree);
    let next_is_pseudo = rows.row(index + 1).is_some_and(|r| r.kind != NodeKind::Commit);
    let pass = head_pass_through(head);
    cell_shapes(
        &Cell {
            kind: row.kind,
            graph: None,
            fallback_lane: head.pseudo_lane,
            fallback_color: head.color,
            has_refs: false,
            is_head: false,
            // The staged row is linked from above only by the working-tree row.
            force_incoming: previous_is_worktree,
            forced_arrival_lane: None,
            force_outgoing: head_adjacent,
            forced_outgoing_lane: Some(if next_is_pseudo {
                head.pseudo_lane
            } else {
                head.lane
            }),
            highlight: None,
            previous: None,
            pass_through: &pass,
            hold_bends: false,
            bridges: &bridges,
            join_lanes_from_above: None,
            spans: own_spans,
            slices: &slices,
        },
        height,
    )
}

/// The lane-changing edges of the commit just above the pseudo rows, one slice per row they cross (`getBridges`).
fn bridges_for<'a>(head: &HeadLine<'_>, index: usize, rows: &impl GraphRows<'a>) -> Vec<Bridge> {
    let (Some((above_index, above)), Some(head_index)) = (head.above, head.row_index) else {
        return Vec::new();
    };
    if index < above_index || index > head_index {
        return Vec::new();
    }
    let relative = rows
        .row(above_index)
        .and_then(|r| r.highlight)
        .is_none_or(|h| h.is_relative);
    let head_joins: &[usize] = head.graph.map_or(&[], |g| g.join_lanes.as_slice());
    above
        .parent_lanes
        .iter()
        .enumerate()
        // Straight edges keep running down their lane as pass-throughs; only bends need a bridge.
        .filter(|(_, &parent_lane)| parent_lane != above.lane)
        .map(|(i, &parent_lane)| Bridge {
            from_lane: above.lane,
            // A lane that closes at HEAD's row by joining its node lands on the node itself.
            to_lane: if head_joins.contains(&parent_lane) {
                head.lane
            } else {
                parent_lane
            },
            color: above.parent_colors.get(i).copied().unwrap_or(above.node_color),
            relative,
            span: head_index - above_index,
            offset: index - above_index,
        })
        .collect()
}

/// For HEAD's row below the pseudo rows: the joining lanes that carry a straight line down from the commit above them.
fn join_lanes_from_above(below_uncommitted: bool, head: &HeadLine<'_>) -> Option<Vec<usize>> {
    let graph = head.graph?;
    if !below_uncommitted {
        return None;
    }
    let Some((_, above)) = head.above else {
        return Some(Vec::new());
    };
    Some(
        graph
            .join_lanes
            .iter()
            .copied()
            .filter(|lane| {
                above.pass_through_lanes.contains(lane)
                    || (above.lane == *lane && above.parent_lanes.first() == Some(lane))
            })
            .collect(),
    )
}

/// Lanes of branches unrelated to HEAD that keep threading through the pseudo rows, borrowed from HEAD's own row
/// (`getHeadPassThrough`).
fn head_pass_through(head: &HeadLine<'_>) -> Vec<PassLane> {
    let Some(graph) = head.graph else {
        return Vec::new();
    };
    // Each borrowed lane keeps HEAD's own flag for it; no highlight info means everything is highlighted.
    let flag = |pick: fn(&GraphRowHighlight) -> &Vec<bool>, index: usize| {
        head.highlight
            .is_none_or(|h| pick(h).get(index).copied().unwrap_or(true))
    };
    let mut lanes: Vec<PassLane> = graph
        .pass_through_lanes
        .iter()
        .enumerate()
        .map(|(i, &lane)| PassLane {
            lane,
            color: graph.pass_through_colors.get(i).copied().unwrap_or(0),
            relative: flag(|h| &h.pass_through_relative, i),
        })
        .collect();
    // Lines beside HEAD that end by joining its node also cross the pseudo rows on their way down.
    for lane in join_lanes_from_above(true, head).unwrap_or_default() {
        let index = graph.join_lanes.iter().position(|&l| l == lane);
        let color = index.and_then(|i| graph.join_colors.get(i).copied()).unwrap_or(0);
        lanes.push(PassLane {
            lane,
            color,
            relative: index.is_none_or(|i| flag(|h| &h.join_relative, i)),
        });
    }
    // HEAD is not a branch tip: some child's line runs straight down HEAD's lane and must keep going to HEAD's node.
    if !graph.is_branch_tip {
        lanes.push(PassLane {
            lane: graph.lane,
            color: graph.node_color,
            relative: head.highlight.is_none_or(|h| h.incoming_relative),
        });
    }
    lanes
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_git_model::models::refs::RefKind;
    use gx_graph::{
        compute_graph_spans, layout_revision_graph, GraphCommit, GraphLayoutOptions, GraphSpanOptions,
        DEFAULT_GRAPH_COLOR_COUNT,
    };
    use std::sync::Arc;

    const H: f32 = 32.0;

    fn row(lane: usize, parents: &[usize]) -> GraphRow {
        let shape = gx_graph::GraphShape {
            lane,
            parent_lanes: parents.to_vec(),
            lane_count: 3,
            is_branch_tip: false,
            pass_through_lanes: vec![],
            node_color: 0,
            parent_colors: vec![0; parents.len()],
            pass_through_colors: vec![],
            join_lanes: vec![],
            join_colors: vec![],
        };
        GraphRow::new("x".into(), shape)
    }

    fn plain_cell<'a>(graph: &'a GraphRow, previous: Option<Previous<'a>>) -> Cell<'a> {
        Cell {
            kind: NodeKind::Commit,
            graph: Some(graph),
            fallback_lane: 0,
            fallback_color: 0,
            has_refs: false,
            is_head: false,
            force_incoming: false,
            forced_arrival_lane: None,
            force_outgoing: false,
            forced_outgoing_lane: None,
            highlight: None,
            previous,
            pass_through: &[],
            hold_bends: false,
            bridges: &[],
            join_lanes_from_above: None,
            spans: &NO_SPANS,
            slices: &[],
        }
    }

    // Reference picture 003: lanes sit at 17, 35 and 53 px from the column's left edge, and a three-lane graph (the demo
    // repository's widest row) is 70 px wide: the column spans x 261..330 of the window.
    #[test]
    fn lanes_are_eighteen_pixels_apart_with_an_eight_pixel_margin() {
        assert_eq!([lane_x(0), lane_x(1), lane_x(2)], [17.0, 35.0, 53.0]);
        assert_eq!(column_width(3), 70.0);
    }

    // Spec `graph-cell.tsx` `renderIncoming` + `getOutgoingPath`: a commit in the middle of a straight line has a line
    // from the row's top to its centre and one from its centre to the bottom, then the node.
    #[test]
    fn a_commit_on_a_straight_line_has_a_line_above_and_below_its_node() {
        let above = row(0, &[0]);
        let this = row(0, &[0]);
        let shapes = cell_shapes(
            &plain_cell(
                &this,
                Some(Previous {
                    graph: &above,
                    highlight: None,
                }),
            ),
            H,
        );
        let ink = Ink {
            slot: 0,
            relative: true,
        };
        assert_eq!(
            shapes,
            [
                Shape::Line {
                    from: [17.0, 0.0],
                    to: [17.0, 16.0],
                    ink,
                    clip: false
                },
                Shape::Line {
                    from: [17.0, 16.0],
                    to: [17.0, 32.0],
                    ink,
                    clip: false
                },
                Shape::Node {
                    center: [17.0, 16.0],
                    radius: 5.5,
                    square: false,
                    ink,
                    style: NodeStyle::Plain
                },
            ]
        );
    }

    // Spec `getOutgoingPath`: toward another lane the first half of an S-curve leaves the node: control points straight
    // down a quarter and three eighths of the row, ending halfway between the lanes at the row's bottom edge.
    #[test]
    fn an_edge_to_another_lane_leaves_as_the_first_half_of_an_s_curve() {
        let mut this = row(1, &[0]);
        this.is_branch_tip = true;
        let shapes = cell_shapes(&plain_cell(&this, None), H);
        let curve = shapes.iter().find_map(|s| match s {
            Shape::Curve { points, .. } => Some(*points),
            _ => None,
        });
        // own 35, parent 17: mid 26, control 2 at (3*35+17)/4 = 30.5
        assert_eq!(
            curve,
            Some([[35.0, 16.0], [35.0, 24.0], [30.5, 28.0], [26.0, 32.0]])
        );
    }

    // Spec `getArrivalPath`: the next row draws the second half, from the seam down into the parent's lane.
    #[test]
    fn the_row_below_draws_the_second_half_of_the_curve() {
        let above = row(1, &[0]);
        let this = row(0, &[0]);
        let shapes = cell_shapes(
            &plain_cell(
                &this,
                Some(Previous {
                    graph: &above,
                    highlight: None,
                }),
            ),
            H,
        );
        let curve = shapes.iter().find_map(|s| match s {
            Shape::Curve { points, .. } => Some(*points),
            _ => None,
        });
        // from 35 to 17: mid 26, control 1 at (35 + 3*17)/4 = 21.5, control 2 at the parent's x
        assert_eq!(curve, Some([[26.0, 0.0], [21.5, 4.0], [17.0, 8.0], [17.0, 16.0]]));
    }

    // Spec `tangentSlide`: a change of more than one row height (here three lanes, 54 px) slides the control points toward
    // the middle by 0.5 * (1 - 1/ratio) of the distance, so the curve does not run flat.
    #[test]
    fn a_wide_lane_change_slides_its_control_points_toward_the_middle() {
        let mut this = row(0, &[3]);
        this.is_branch_tip = true;
        let shapes = cell_shapes(&plain_cell(&this, None), H);
        let Some(Shape::Curve { points, .. }) = shapes.iter().find(|s| matches!(s, Shape::Curve { .. }))
        else {
            panic!("no curve in {shapes:?}");
        };
        // dx = 54 -> ratio 1.6875 -> slide 0.5 * (1 - 1/1.6875) = 0.2037; cp1x = 17 + 54 * 0.2037 / 2
        let slide = 0.5 * (1.0 - 1.0 / (54.0 / 32.0));
        assert!(
            (points[1][0] - (17.0 + 54.0 * slide / 2.0)).abs() < 1e-3,
            "{points:?}"
        );
    }

    // Spec `renderMacNode`: a commit with refs is a rounded square, any other a circle; the checked-out commit is larger
    // with a white ring; the working-tree dot is hollow and dashed, the staged one solid.
    #[test]
    fn nodes_follow_the_mac_skin() {
        let this = row(0, &[0]);
        let node = |cell: Cell<'_>| {
            cell_shapes(&cell, H).into_iter().find_map(|s| match s {
                Shape::Node {
                    radius,
                    square,
                    style,
                    ..
                } => Some((radius, square, style)),
                _ => None,
            })
        };
        let mut c = plain_cell(&this, None);
        assert_eq!(node(c), Some((5.5, false, NodeStyle::Plain)));
        c = plain_cell(&this, None);
        c.has_refs = true;
        assert_eq!(node(c), Some((5.5, true, NodeStyle::Plain)));
        c = plain_cell(&this, None);
        c.has_refs = true;
        c.is_head = true;
        assert_eq!(node(c), Some((9.0, true, NodeStyle::Head)));
        let mut pseudo = plain_cell(&this, None);
        pseudo.graph = None;
        pseudo.kind = NodeKind::Worktree;
        assert_eq!(node(pseudo), Some((5.5, false, NodeStyle::Hollow)));
        let mut staged = plain_cell(&this, None);
        staged.graph = None;
        staged.kind = NodeKind::Index;
        assert_eq!(node(staged), Some((5.5, false, NodeStyle::Staged)));
    }

    // Spec `renderPassThrough`: another lane's line runs the whole row height, in its own colour, dim when not relative.
    #[test]
    fn a_pass_through_lane_runs_the_full_row_in_its_own_colour() {
        let mut this = row(0, &[0]);
        this.pass_through_lanes = vec![2];
        this.pass_through_colors = vec![3];
        let highlight = GraphRowHighlight {
            is_relative: true,
            incoming_relative: true,
            pass_through_relative: vec![false],
            join_relative: vec![],
        };
        let mut cell = plain_cell(&this, None);
        cell.highlight = Some(&highlight);
        let first = cell_shapes(&cell, H).into_iter().next();
        assert_eq!(
            first,
            Some(Shape::Line {
                from: [53.0, 0.0],
                to: [53.0, 32.0],
                ink: Ink {
                    slot: 3,
                    relative: false
                },
                clip: false
            })
        );
    }

    // Spec `renderJoins`: a lane that ends at this commit bends from its lane at the row's top into the node.
    #[test]
    fn a_joining_lane_bends_into_the_node() {
        let mut this = row(0, &[0]);
        this.join_lanes = vec![1];
        this.join_colors = vec![4];
        let shapes = cell_shapes(&plain_cell(&this, None), H);
        let curve = shapes.iter().find_map(|s| match s {
            Shape::Curve { points, ink, .. } => Some((*points, *ink)),
            _ => None,
        });
        assert_eq!(
            curve,
            Some((
                [[35.0, 0.0], [35.0, 9.6], [17.0, 6.4], [17.0, 16.0]],
                Ink {
                    slot: 4,
                    relative: true
                }
            ))
        );
    }

    // Spec `getPseudoLane`: a branch tip's lane is free above it, so the dots extend it; otherwise the first free neighbour
    // (right first); with both neighbours busy they share HEAD's lane.
    #[test]
    fn the_pseudo_dots_take_the_head_lane_or_a_free_neighbour() {
        let mut tip = row(1, &[1]);
        tip.is_branch_tip = true;
        assert_eq!(pseudo_lane(Some(&tip), None), 1);
        let head = row(1, &[1]);
        assert_eq!(pseudo_lane(Some(&head), None), 2);
        let mut busy = row(1, &[1]);
        busy.pass_through_lanes = vec![2];
        assert_eq!(pseudo_lane(Some(&busy), None), 0);
        let mut both = row(1, &[1]);
        both.pass_through_lanes = vec![0];
        both.join_lanes = vec![2];
        assert_eq!(pseudo_lane(Some(&both), None), 1);
        assert_eq!(pseudo_lane(None, None), 0);
    }

    /// The demo repository's history as the grid lists it (stash entry, its index commit, then the commits), laid out
    /// by the real layout with HEAD (the merge) as the priority line.
    fn demo_layout() -> Vec<Arc<GraphRow>> {
        let commits = [
            GraphCommit::new("S", &["H", "I"]),
            GraphCommit::new("I", &["H"]),
            GraphCommit::new("H", &["G", "F"]).with_ref(RefKind::Head, "main"),
            GraphCommit::new("F", &["A"]).with_ref(RefKind::Head, "feature/login"),
            GraphCommit::new("A", &["P"]),
            GraphCommit::new("G", &["P"]),
            GraphCommit::new("P", &["Z"]).with_ref(RefKind::Tag, "v1.0"),
            GraphCommit::new("Z", &[]),
        ];
        layout_revision_graph(
            &commits,
            DEFAULT_GRAPH_COLOR_COUNT,
            &GraphLayoutOptions {
                priority_id: Some("H".into()),
            },
        )
    }

    // Reference picture 003, measured: node centres at lanes [1, 2, 0, 1, 1, 0, 0, 0] (x 296, 314, 278, 296, 296, 278,
    // 278, 278). The colours are not asserted here: a branch tip's colour is picked from a hash of the commit ids, so they
    // are checked in the live app against the picture's pixels (the main line (196,67,43), the feature line (9,105,218)).
    #[test]
    fn the_demo_history_lays_out_like_the_reference_picture() {
        let layout = demo_layout();
        let lanes: Vec<usize> = layout.iter().map(|r| r.lane).collect();
        assert_eq!(lanes, [1, 2, 0, 1, 1, 0, 0, 0]);
    }

    fn demo_rows(layout: &[Arc<GraphRow>]) -> Vec<RowGraph<'_>> {
        // Grid order: S, I, working-tree row, then H and the rest.
        let commit = |i: usize, has_refs: bool, is_head: bool| RowGraph {
            kind: NodeKind::Commit,
            layout_index: Some(i),
            graph: Some(layout[i].as_ref()),
            highlight: None,
            has_refs,
            is_head,
        };
        vec![
            commit(0, false, false),
            commit(1, false, false),
            RowGraph {
                kind: NodeKind::Worktree,
                layout_index: None,
                graph: None,
                highlight: None,
                has_refs: false,
                is_head: false,
            },
            commit(2, true, true),
            commit(3, true, false),
            commit(4, false, false),
            commit(5, false, false),
            commit(6, true, false),
            commit(7, false, false),
        ]
    }

    // Reference picture 003: the working-tree dot (x 272..283) sits in HEAD's own lane, because HEAD's neighbours carry
    // the stash entry's lines; the graph is three lanes (70 px) wide.
    #[test]
    fn the_demo_working_tree_dot_sits_in_head_lane_and_the_column_is_three_lanes() {
        let layout = demo_layout();
        let rows = demo_rows(&layout);
        let head = head_line(&rows);
        assert_eq!((head.row_index, head.lane, head.pseudo_lane), (Some(3), 0, 0));
        assert_eq!(head.above.map(|(i, g)| (i, g.lane)), Some((1, 2)));
        let widest = layout.iter().map(|r| r.lane_count).max().unwrap_or(1);
        assert_eq!(lanes_needed(widest, true, &head), 3);
    }

    // Spec (RES-L1): what a frame costs does not grow with the history. A row asks for itself and its neighbours, never for all rows.
    #[test]
    fn a_row_of_a_long_history_is_drawn_from_its_neighbours_alone() {
        struct Long<'a> {
            row: RowGraph<'a>,
            asked: std::cell::Cell<usize>,
        }
        impl<'a> GraphRows<'a> for Long<'a> {
            fn row(&self, index: usize) -> Option<RowGraph<'a>> {
                self.asked.set(self.asked.get() + 1);
                let is_head = index == 0;
                (index < 100_000).then_some(RowGraph { is_head, ..self.row })
            }
            fn head_row(&self) -> Option<usize> {
                Some(0)
            }
            fn pseudo_count(&self) -> usize {
                0
            }
        }
        let layout = demo_layout();
        let row = demo_rows(&layout)[0];
        let rows = Long {
            row,
            asked: Default::default(),
        };
        let head = head_line(&rows);
        assert!(!row_shapes(&rows, &head, None, 99_998, H).is_empty());
        assert!(rows.asked.get() <= 10, "{} rows were asked for", rows.asked.get());
    }

    // Spec `getBridges`: the commit above the pseudo rows (the index commit, lane 2) reaches HEAD (lane 0) in one curve
    // across the pseudo row: two rows long, this row is one below the source.
    #[test]
    fn the_demo_pseudo_row_draws_the_bridge_and_a_hollow_dot_on_head_lane() {
        let layout = demo_layout();
        let rows = demo_rows(&layout);
        let head = head_line(&rows);
        let shapes = row_shapes(&rows, &head, None, 2, H);
        // 1. The dot: hollow, in HEAD's lane and colour.
        let dot = shapes.iter().find_map(|s| match s {
            Shape::Node {
                center, style, ink, ..
            } => Some((*center, *style, ink.slot)),
            _ => None,
        });
        assert_eq!(dot, Some(([17.0, 16.0], NodeStyle::Hollow, layout[2].node_color)));
        // 2. The connector leaves the dot straight down (the same lane as HEAD).
        assert!(shapes.contains(&Shape::Line {
            from: [17.0, 16.0],
            to: [17.0, 32.0],
            ink: Ink {
                slot: layout[2].node_color,
                relative: true
            },
            clip: false
        }));
        // 3. The bridge slice of the index commit's edge: from lane 2 down to lane 0, clipped to the row.
        assert!(
            shapes.iter().any(|s| matches!(s, Shape::Curve { clip: true, points, .. } if points[0][0] == 53.0 && points[3][0] == 17.0)),
            "no bridge curve in {shapes:?}"
        );
    }

    // Spec `computeGraphSpans`, `getSpanPath`, picture `mac-light-browse`: the stash entry's line (lane 1) leaves its lane at the centre of
    // the index commit's row and reaches HEAD (lane 0) in one curve across the working-tree row; no row keeps a straight line or a hook.
    #[test]
    fn a_line_that_joins_head_is_one_curve_across_the_pseudo_row() {
        let layout = demo_layout();
        let rows = demo_rows(&layout);
        let head = head_line(&rows);
        let gap = span_gap(&rows, &head);
        assert_eq!(
            gap,
            Some(GraphSpanGap {
                before_row: 2,
                rows: 1,
                lane: 0
            })
        );
        let spread = compute_graph_spans(
            &layout,
            &GraphSpanOptions {
                gap,
                ..GraphSpanOptions::default()
            },
        );
        let spans = Some(Spans {
            layout: &spread,
            gap,
            highlights: &[],
        });
        let shapes = |index: usize| row_shapes(&rows, &head, spans, index, H);
        let from_lane_1 = |index: usize| -> Vec<Shape> {
            let starts = |s: &Shape| match s {
                Shape::Line { from, .. } => from[0] == 35.0,
                Shape::Curve { points, .. } => points[0][0] == 35.0,
                Shape::Node { .. } => false,
            };
            shapes(index).into_iter().filter(starts).collect()
        };
        // The curve is 64 px high: from the centre of grid row 1 to that of row 3.
        let curve = |top: f32| Shape::Curve {
            points: [
                [35.0, top],
                [35.0, top + 32.0],
                [17.0, top + 32.0],
                [17.0, top + 64.0],
            ],
            ink: Ink {
                slot: layout[2].join_colors[0],
                relative: true,
            },
            clip: true,
        };
        // 1. The index commit's row: straight to its centre, then the curve.
        let row_1 = from_lane_1(1);
        assert!(row_1.contains(&curve(16.0)), "{row_1:?}");
        let line_end = row_1.iter().find_map(|s| match s {
            Shape::Line { from, to, .. } => Some((from[1], to[1])),
            _ => None,
        });
        assert_eq!(line_end, Some((0.0, 16.0)));
        // 2. The working-tree row and HEAD's row: the curve only.
        assert_eq!(from_lane_1(2), [curve(-16.0)]);
        assert_eq!(from_lane_1(3), [curve(-48.0)]);
    }

    // Spec `getHeadPassThrough`: the lanes the pseudo rows borrow from HEAD keep HEAD's own highlight flags, so the stash
    // entry's line that runs through them (a join into HEAD from a lane outside the active branch) stays dim grey, while HEAD's
    // own connector keeps its colour (HEAD is a branch tip in this layout, so there is no line above the dot).
    #[test]
    fn the_pseudo_rows_borrow_the_relativity_of_heads_lanes() {
        let layout = demo_layout();
        let mut rows = demo_rows(&layout);
        // HEAD's row: the lane that joins it comes from the stash entry, which is not an ancestor of HEAD.
        let head_highlight = GraphRowHighlight {
            is_relative: true,
            incoming_relative: true,
            pass_through_relative: vec![],
            join_relative: vec![false],
        };
        rows[3].highlight = Some(&head_highlight);
        let head = head_line(&rows);
        let shapes = row_shapes(&rows, &head, None, 2, H);
        let lane_one = shapes.iter().find_map(|s| match s {
            Shape::Line { from, to, ink, .. } if from[0] == 35.0 && to[0] == 35.0 => Some(*ink),
            _ => None,
        });
        assert_eq!(lane_one.map(|ink| ink.relative), Some(false), "{shapes:?}");
        let lane_zero = shapes.iter().find_map(|s| match s {
            Shape::Line {
                from,
                to,
                ink,
                clip: false,
            } if from == &[17.0, 16.0] && to == &[17.0, 32.0] => Some(*ink),
            _ => None,
        });
        assert_eq!(lane_zero.map(|ink| ink.relative), Some(true), "{shapes:?}");
    }

    // Spec `renderGraphNode`: HEAD's row below the pseudo rows is straight-in (the dots share its lane): a line into its
    // top, and a 9 px square with refs.
    #[test]
    fn the_demo_head_row_continues_the_pseudo_connector_into_its_node() {
        let layout = demo_layout();
        let rows = demo_rows(&layout);
        let head = head_line(&rows);
        let shapes = row_shapes(&rows, &head, None, 3, H);
        let ink = Ink {
            slot: layout[2].node_color,
            relative: true,
        };
        assert!(
            shapes.contains(&Shape::Line {
                from: [17.0, 0.0],
                to: [17.0, 16.0],
                ink,
                clip: false
            }),
            "{shapes:?}"
        );
        assert!(
            matches!(shapes.last(), Some(Shape::Node { radius, square: true, style: NodeStyle::Head, .. }) if *radius == 9.0)
        );
    }
}
