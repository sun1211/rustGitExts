//! The revision grid's columns under the pointer (`virtual-grid.tsx` `HeaderCell`, `revision-grid.tsx` `storedWidths`, `graphScroll`): a
//! grip at each column's right edge changes its width, the widths are remembered, and columns wider than the grid scroll sideways.

use egui::{CursorIcon, Pos2, Rect, Sense, Ui, Vec2};
use gx_kernel::ReadView;
use gx_menu_model::MenuColumns;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::tag;
use serde_json::Value;

use crate::revision_grid::{column_rects, ColumnRects, ColumnWidths, HEADER_HEIGHT};
use crate::Intent;

/// Where the widths are remembered on macOS.
pub const WIDTHS_KEY: &str = "grid.widths.mac";

/// A column whose width can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Graph,
    Message,
    Author,
    Date,
    Id,
}

impl Column {
    const ALL: [Column; 5] = [
        Column::Graph,
        Column::Message,
        Column::Author,
        Column::Date,
        Column::Id,
    ];

    /// The name in the remembered record, and the grip's test id.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Column::Graph => ("graph", "grid-resize-graph"),
            Column::Message => ("message", "grid-resize-message"),
            Column::Author => ("author", "grid-resize-author"),
            Column::Date => ("date", "grid-resize-date"),
            Column::Id => ("id", "grid-resize-id"),
        }
    }

    /// The narrowest the column gets (`minWidth`); the graph keeps one lane.
    fn min(self) -> f32 {
        match self {
            Column::Graph => crate::graph_paint::column_width(1),
            Column::Message => 120.0,
            Column::Author | Column::Date => 25.0,
            Column::Id => 32.0,
        }
    }

    fn rect(self, columns: &ColumnRects) -> Rect {
        match self {
            Column::Graph => columns.graph,
            Column::Message => columns.message,
            Column::Author => columns.author,
            Column::Date => columns.date,
            Column::Id => columns.id,
        }
    }
}

/// The widths and where the grid is scrolled to sideways.
#[derive(Clone, Debug, Default)]
pub struct Sizing {
    pub widths: ColumnWidths,
    /// The stored record `widths` was read from: read again only when it changes, so a drag is not undone in the middle.
    seen: Option<Value>,
    /// The column being dragged, and its width when the drag began.
    drag: Option<(Column, f32)>,
    /// How far the columns are scrolled to the left.
    pub scroll: f32,
    /// How far the graph is scrolled inside a column narrower than its lanes.
    pub graph_scroll: f32,
}

/// The widths `record` holds; what it lacks, or is no usable number, is the default (an older record has no message width).
pub fn widths_from(record: Option<&Value>) -> ColumnWidths {
    let usual = ColumnWidths::default();
    let read = |column: Column| {
        record
            .and_then(|r| r.get(column.names().0))
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite())
            .map(|n| (n as f32).max(column.min()))
    };
    ColumnWidths {
        graph: read(Column::Graph),
        message: read(Column::Message).unwrap_or(usual.message),
        author: read(Column::Author).unwrap_or(usual.author),
        date: read(Column::Date).unwrap_or(usual.date),
        id: read(Column::Id).unwrap_or(usual.id),
    }
}

/// The record that is remembered; the graph's width only once it was changed, so it keeps following its lanes until then.
fn record(widths: &ColumnWidths) -> Value {
    let mut record = serde_json::json!({
        "message": widths.message, "author": widths.author, "date": widths.date, "id": widths.id,
    });
    if let Some(graph) = widths.graph {
        record["graph"] = serde_json::json!(graph);
    }
    record
}

impl Sizing {
    /// [`column_rects`] scrolled sideways and without the columns `shown` hides, which are 0 px wide: nothing is drawn for them.
    /// `lanes` is the width the graph needs for all its lanes; it has that until the person gives it another.
    pub fn rects(&self, grid: Rect, lanes: f32, shown: &MenuColumns) -> ColumnRects {
        let width = |on: bool, width: f32| if on { width } else { 0.0 };
        let widths = ColumnWidths {
            graph: None,
            message: self.widths.message,
            author: width(shown.author, self.widths.author),
            date: width(shown.date, self.widths.date),
            id: width(shown.id, self.widths.id),
        };
        let graph = width(shown.graph, self.widths.graph.unwrap_or(lanes));
        column_rects(grid.translate(Vec2::new(-self.scroll, 0.0)), graph, &widths)
    }

    /// Takes the remembered widths when they are not the ones already read.
    pub fn read(&mut self, view: &ReadView<'_>) {
        let stored = view
            .slice::<gx_feature_ui_prefs::UiPrefsState>()
            .and_then(|p| p.get(WIDTHS_KEY));
        if self.drag.is_none() && stored != self.seen.as_ref() {
            self.widths = widths_from(stored);
            self.seen = stored.cloned();
        }
    }

    /// The wheel over the grid, sideways (egui turns Shift and the wheel into the same): over a graph that has hidden lanes it scrolls the
    /// graph, elsewhere all columns. `content` is how wide the columns are, `lanes` how wide the whole graph is.
    pub fn wheel(&mut self, ui: &Ui, grid: Rect, columns: &ColumnRects, lanes: f32) {
        let content = columns.id.max.x - columns.graph.min.x;
        let graph_room = (lanes - columns.graph.width()).max(0.0);
        // 1. Only the layer the pointer is on: a sheet or a menu above the grid keeps its own wheel.
        let at = ui.input(|i| i.pointer.hover_pos()).filter(|at| {
            grid.contains(*at)
                && ui
                    .ctx()
                    .layer_id_at(*at)
                    .is_none_or(|layer| layer == ui.layer_id())
        });
        let delta = ui.input(|i| i.smooth_scroll_delta.x);
        if let (Some(at), true) = (at, delta != 0.0) {
            if graph_room > 0.0 && columns.graph.contains(at) {
                self.graph_scroll -= delta;
            } else {
                self.scroll -= delta;
            }
        }
        // 2. Never past the end, also after a column or the window changed.
        self.graph_scroll = self.graph_scroll.clamp(0.0, graph_room);
        self.scroll = self.scroll.clamp(0.0, (content - grid.width()).max(0.0));
    }

    /// The grips in the header (`.ui-grid-resize`: 7 px wide, 3 px past the column's edge). The width follows the pointer and is remembered
    /// when it is let go.
    pub fn grips(&mut self, ui: &Ui, d: &Design, columns: &ColumnRects, out: &mut Vec<Intent>) {
        for column in Column::ALL {
            let cell = column.rect(columns);
            if cell.width() <= 0.0 {
                continue;
            }
            let id = column.names().1;
            let grip = Rect::from_min_size(
                Pos2::new(cell.max.x - 4.0, cell.min.y),
                Vec2::new(7.0, HEADER_HEIGHT),
            );
            let response = ui.interact(grip, ui.id().with(id), Sense::CLICK | Sense::DRAG);
            gx_ui_kit::widgets::a11y::silent(ui.ctx(), &response);
            tag(ui.ctx(), &response, Some(id));
            if response.drag_started() {
                self.drag = Some((column, cell.width()));
            }
            if let Some((_, start)) = self.drag.filter(|(held, _)| *held == column) {
                let moved = ui.input(|i| {
                    let from = i.pointer.press_origin()?;
                    Some(i.pointer.latest_pos()?.x - from.x)
                });
                if let Some(moved) = moved {
                    self.set(column, (start + moved).max(column.min()).round());
                }
                if response.drag_stopped() || !response.dragged() {
                    self.drag = None;
                    let value = record(&self.widths);
                    self.seen = Some(value.clone());
                    out.push(crate::browse_layout::remember(WIDTHS_KEY, value));
                }
            }
            // The cue grows while the pointer is on it: 2 px of the selection colour.
            if response.hovered() || response.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                let cue = Rect::from_min_max(
                    Pos2::new(cell.max.x - 2.0, cell.min.y + 8.0),
                    Pos2::new(cell.max.x, cell.min.y + HEADER_HEIGHT - 8.0),
                );
                ui.painter().rect_filled(cue, 0.0, d.selection);
            }
        }
    }

    fn set(&mut self, column: Column, width: f32) {
        match column {
            Column::Graph => self.widths.graph = Some(width),
            Column::Message => self.widths.message = width,
            Column::Author => self.widths.author = width,
            Column::Date => self.widths.date = width,
            Column::Id => self.widths.id = width,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Spec (`{ ...defaultWidths, ...storedWidths }`, `widths.graph ?? graphWidth`).
    #[test]
    fn a_record_without_a_width_takes_the_default_and_the_graph_follows_its_lanes() {
        assert_eq!(widths_from(None), ColumnWidths::default());
        let widths = widths_from(Some(&json!({ "author": 151, "date": "wide" })));
        assert_eq!((widths.author, widths.date, widths.graph), (151.0, 100.0, None));
        assert_eq!(widths_from(Some(&record(&widths))), widths);
    }

    /// Spec (`minWidth`: message 120, author and date 25, id 32, graph one lane).
    #[test]
    fn a_stored_width_below_the_minimum_is_the_minimum() {
        let stored = json!({ "graph": 1, "message": 1, "author": 1, "date": 1, "id": 1 });
        let widths = widths_from(Some(&stored));
        assert_eq!(widths.graph, Some(crate::graph_paint::column_width(1)));
        assert_eq!(
            [widths.message, widths.author, widths.date, widths.id],
            [120.0, 25.0, 25.0, 32.0]
        );
    }
}
