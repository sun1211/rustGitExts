//! Virtual grid (`$SRC` virtual-grid.tsx): draws only visible rows, keyboard + multi selection,
//! column resize.

use super::a11y::tag;
use egui::{Sense, Ui};
use std::collections::BTreeSet;

/// One column.
#[derive(Clone, Debug)]
pub struct GridColumn {
    pub id: String,
    pub title: String,
    pub width: f32,
}

/// Per-row state handed to the cell renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowState {
    pub is_selected: bool,
}

/// Result of one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GridEvents {
    pub selection: Option<BTreeSet<usize>>,
    pub activated: Option<usize>,
    pub context: Option<usize>,
    /// `(column index, new width)` while a header edge is dragged.
    pub resized: Option<(usize, f32)>,
    /// How many rows were drawn this frame (virtualisation check).
    pub rows_drawn: usize,
}

/// Selection after a row click: plain replaces, ctrl/cmd toggles, shift extends from `anchor`.
pub fn click_selection(
    current: &BTreeSet<usize>,
    anchor: Option<usize>,
    index: usize,
    toggle: bool,
    extend: bool,
) -> BTreeSet<usize> {
    // 1. Shift extends the range from the anchor (or just the row without an anchor).
    if extend {
        let from = anchor.unwrap_or(index);
        let (lo, hi) = (from.min(index), from.max(index));
        return (lo..=hi).collect();
    }
    // 2. Ctrl/cmd toggles one row.
    if toggle {
        let mut next = current.clone();
        if !next.remove(&index) {
            next.insert(index);
        }
        return next;
    }
    // 3. Plain click selects only this row.
    BTreeSet::from([index])
}

/// Ctrl/cmd and shift only matter when the grid allows multi-select.
pub fn effective_modifiers(multi: bool, toggle: bool, extend: bool) -> (bool, bool) {
    (toggle && multi, extend && multi)
}

/// Row index after a navigation key; clamped to `0..count`.
pub fn navigate(current: Option<usize>, count: usize, key: egui::Key, page: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let last = count - 1;
    let cur = current.unwrap_or(0);
    match key {
        egui::Key::ArrowDown => Some(if current.is_none() { 0 } else { (cur + 1).min(last) }),
        egui::Key::ArrowUp => Some(cur.saturating_sub(1)),
        egui::Key::Home => Some(0),
        egui::Key::End => Some(last),
        egui::Key::PageDown => Some((cur + page).min(last)),
        egui::Key::PageUp => Some(cur.saturating_sub(page)),
        _ => None,
    }
}

/// Grid parameters.
pub struct GridSpec<'a> {
    pub row_count: usize,
    pub row_height: f32,
    pub columns: &'a [GridColumn],
    pub selected: &'a BTreeSet<usize>,
    pub show_header: bool,
    pub multi: bool,
    pub test_id: &'a str,
}

/// Draws the grid. `cell` draws one cell for `(column index, row index, state)`.
pub fn virtual_grid(
    ui: &mut Ui,
    spec: &GridSpec<'_>,
    mut cell: impl FnMut(&mut Ui, usize, usize, RowState),
) -> GridEvents {
    let mut events = GridEvents::default();
    // 1. Header with draggable column edges.
    if spec.show_header {
        ui.horizontal(|ui| {
            for (ci, column) in spec.columns.iter().enumerate() {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(column.width, spec.row_height), Sense::hover());
                ui.painter().text(
                    rect.left_center(),
                    egui::Align2::LEFT_CENTER,
                    &column.title,
                    egui::FontId::proportional(12.0),
                    ui.visuals().text_color(),
                );
                let edge = egui::Rect::from_min_size(
                    egui::pos2(rect.right() - 3.0, rect.top()),
                    egui::vec2(6.0, rect.height()),
                );
                let drag = ui.interact(edge, ui.id().with(("col-resize", ci)), Sense::drag());
                tag(
                    ui.ctx(),
                    &drag,
                    Some(&format!("{}-resize-{}", spec.test_id, column.id)),
                );
                if drag.dragged() {
                    events.resized = Some((ci, (column.width + drag.drag_delta().x).max(24.0)));
                }
            }
        });
    }
    // 2. Only the rows in view are drawn (`show_rows`).
    let mut drawn = 0usize;
    let mut anchor = None;
    let area = egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, spec.row_height, spec.row_count, |ui, range| {
            for index in range {
                drawn += 1;
                let state = RowState {
                    is_selected: spec.selected.contains(&index),
                };
                let row = ui.horizontal(|ui| {
                    for ci in 0..spec.columns.len() {
                        ui.allocate_ui(egui::vec2(spec.columns[ci].width, spec.row_height), |ui| {
                            cell(ui, ci, index, state)
                        });
                    }
                });
                // 3. Selection highlight behind the row and click handling over it.
                let rect = row.response.rect;
                if state.is_selected {
                    ui.painter()
                        .rect_filled(rect, 0.0, ui.visuals().selection.bg_fill.gamma_multiply(0.5));
                }
                let response = ui.interact(rect, ui.id().with(("row", index)), Sense::click());
                tag(
                    ui.ctx(),
                    &response,
                    Some(&format!("{}-row-{index}", spec.test_id)),
                );
                if response.clicked() {
                    let (toggle, extend) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
                    let (toggle, extend) = effective_modifiers(spec.multi, toggle, extend);
                    events.selection = Some(click_selection(
                        spec.selected,
                        anchor.or_else(|| spec.selected.iter().next().copied()),
                        index,
                        toggle,
                        extend,
                    ));
                }
                if crate::widgets::click::double_clicked_here(&response) {
                    events.activated = Some(index);
                }
                if response.secondary_clicked() {
                    events.context = Some(index);
                }
                anchor = anchor.or(Some(index));
            }
        });
    tag(
        ui.ctx(),
        &ui.interact(area.inner_rect, ui.id().with("grid"), Sense::hover()),
        Some(spec.test_id),
    );
    events.rows_drawn = drawn;
    // 4. Keyboard navigation moves a single selection.
    let page = (area.inner_rect.height() / spec.row_height).floor().max(1.0) as usize;
    for key in [
        egui::Key::ArrowDown,
        egui::Key::ArrowUp,
        egui::Key::Home,
        egui::Key::End,
        egui::Key::PageDown,
        egui::Key::PageUp,
    ] {
        if ui.input(|i| i.key_pressed(key)) {
            let current = spec.selected.iter().next_back().copied();
            if let Some(next) = navigate(current, spec.row_count, key, page) {
                events.selection = Some(BTreeSet::from([next]));
            }
        }
    }
    events
}
