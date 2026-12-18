//! Split container model + drawing (`$SRC` split-container.tsx).

use super::a11y::{name, tag};
use egui::{Sense, Ui};

/// Keyboard step in px, same as `$SRC`.
pub const KEYBOARD_STEP: f32 = 16.0;
/// Splitter thickness in px.
pub const SPLITTER_SIZE: f32 = 5.0;

/// Row = side by side (vertical separator), Column = stacked (horizontal separator).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direction {
    Row,
    Column,
}

/// Which pane has the fixed size.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pane {
    First,
    Second,
}

/// Size limits of one split.
#[derive(Clone, Copy, Debug)]
pub struct SplitLimits {
    pub fixed: Pane,
    pub min_first: f32,
    pub min_second: f32,
}

/// Clamps the fixed pane's size so both panes keep their minimum.
pub fn clamp_size(size: f32, total: f32, limits: SplitLimits) -> f32 {
    let (fixed_min, flexible_min) = if limits.fixed == Pane::First {
        (limits.min_first, limits.min_second)
    } else {
        (limits.min_second, limits.min_first)
    };
    // 1. The fixed pane can grow until the flexible one hits its minimum.
    let max = fixed_min.max(total - flexible_min - SPLITTER_SIZE);
    size.max(fixed_min).min(max)
}

/// Size change for an arrow key: positive grows the fixed pane. `toward_end` is true for Right/Down.
pub fn keyboard_delta(toward_end: bool, fixed: Pane) -> f32 {
    if toward_end == (fixed == Pane::First) {
        KEYBOARD_STEP
    } else {
        -KEYBOARD_STEP
    }
}

/// Fixed-pane size for a pointer position measured from the container's start.
pub fn size_from_pointer(pointer: f32, total: f32, fixed: Pane) -> f32 {
    if fixed == Pane::First {
        pointer - SPLITTER_SIZE / 2.0
    } else {
        total - pointer - SPLITTER_SIZE / 2.0
    }
}

/// Draws two panes and a draggable separator; returns the new fixed-pane size when it changed.
/// A collapsed pane is not drawn at all, and neither is the separator.
#[allow(clippy::too_many_arguments)]
pub fn split_container(
    ui: &mut Ui,
    direction: Direction,
    size: f32,
    limits: SplitLimits,
    collapsed: Option<Pane>,
    test_id: Option<&str>,
    first: impl FnOnce(&mut Ui),
    second: impl FnOnce(&mut Ui),
) -> Option<f32> {
    let rect = ui.available_rect_before_wrap();
    let total = if direction == Direction::Row {
        rect.width()
    } else {
        rect.height()
    };
    // 1. One pane collapsed: the other takes everything, no separator.
    if let Some(which) = collapsed {
        if which == Pane::First {
            second(ui);
        } else {
            first(ui);
        }
        return None;
    }
    let size = clamp_size(size, total, limits);
    let mut new_size = None;
    // 2. Panes are placed by explicit rects so the splitter can be a widget between them.
    let (first_rect, bar_rect, second_rect) = layout(rect, direction, size, limits.fixed);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(first_rect));
    child.set_clip_rect(first_rect);
    first(&mut child);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(second_rect));
    child.set_clip_rect(second_rect);
    second(&mut child);
    // 3. The separator takes drag and focus; keys resize it.
    let response = ui.interact(
        bar_rect,
        ui.id().with("split-bar"),
        Sense::click_and_drag().union(Sense::focusable_noninteractive()),
    );
    tag(ui.ctx(), &response, test_id);
    name(
        ui.ctx(),
        &response,
        if direction == Direction::Row {
            "vertical separator"
        } else {
            "horizontal separator"
        },
    );
    if response.dragged() {
        if let Some(p) = response.interact_pointer_pos() {
            let pointer = if direction == Direction::Row {
                p.x - rect.left()
            } else {
                p.y - rect.top()
            };
            new_size =
                Some(clamp_size(size_from_pointer(pointer, total, limits.fixed), total, limits).round());
        }
    }
    if response.hovered() || response.has_focus() {
        let (grow, shrink) = if direction == Direction::Row {
            (egui::Key::ArrowRight, egui::Key::ArrowLeft)
        } else {
            (egui::Key::ArrowDown, egui::Key::ArrowUp)
        };
        for (key, toward_end) in [(grow, true), (shrink, false)] {
            if ui.input(|i| i.key_pressed(key)) {
                new_size =
                    Some(clamp_size(size + keyboard_delta(toward_end, limits.fixed), total, limits).round());
            }
        }
    }
    ui.painter()
        .rect_filled(bar_rect, 0.0, ui.visuals().widgets.noninteractive.bg_stroke.color);
    new_size
}

/// Rects of (first pane, separator, second pane).
pub fn layout(
    rect: egui::Rect,
    direction: Direction,
    size: f32,
    fixed: Pane,
) -> (egui::Rect, egui::Rect, egui::Rect) {
    let total = if direction == Direction::Row {
        rect.width()
    } else {
        rect.height()
    };
    // 1. Position of the separator along the main axis.
    let bar_start = if fixed == Pane::First {
        size
    } else {
        total - size - SPLITTER_SIZE
    };
    let cut = |from: f32, to: f32| {
        if direction == Direction::Row {
            egui::Rect::from_min_max(
                egui::pos2(rect.left() + from, rect.top()),
                egui::pos2(rect.left() + to, rect.bottom()),
            )
        } else {
            egui::Rect::from_min_max(
                egui::pos2(rect.left(), rect.top() + from),
                egui::pos2(rect.right(), rect.top() + to),
            )
        }
    };
    (
        cut(0.0, bar_start),
        cut(bar_start, bar_start + SPLITTER_SIZE),
        cut(bar_start + SPLITTER_SIZE, total),
    )
}
