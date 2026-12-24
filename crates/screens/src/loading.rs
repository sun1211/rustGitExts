//! What stands in for content that is on its way or could not be read (`app/loading-ui.tsx`: `LoadError`, the grid's skeleton rows).

use egui::{CornerRadius, FontId, Pos2, Rect, Sense, Ui, Vec2};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::native::{native_button_at, NativeButton};

/// `.loading-block`: 12 px inside, 8 px between its parts, 13 px text.
const PAD: f32 = 12.0;
const GAP: f32 = 8.0;
const FONT: f32 = 13.0;
/// The small "Retry" button.
const RETRY: Vec2 = Vec2::new(56.0, 24.0);

/// Where the words (of size `text`) and the button go, centred in `area`: side by side, or the button under words that need the width.
fn places(area: Rect, text: Vec2) -> (Pos2, Pos2) {
    let centre = area.center();
    let row = text.x + GAP + RETRY.x;
    if row <= area.width() - 2.0 * PAD {
        let left = centre.x - row / 2.0;
        return (
            Pos2::new(left, centre.y - text.y / 2.0),
            Pos2::new(left + text.x + GAP, centre.y - RETRY.y / 2.0),
        );
    }
    let top = centre.y - (text.y + GAP + RETRY.y) / 2.0;
    (
        Pos2::new(centre.x - text.x / 2.0, top),
        Pos2::new(centre.x - RETRY.x / 2.0, top + text.y + GAP),
    )
}

/// The reason a read failed, in the danger ink, and "Retry" in the middle of `area`; whether Retry was pressed.
pub(crate) fn load_error(ui: &mut Ui, d: &Design, area: Rect, message: &str) -> bool {
    // 1. The words, wrapped where the area is narrow.
    let font = FontId::new(FONT, weight_family(400));
    let room = (area.width() - 2.0 * PAD).max(1.0);
    let text = ui.painter().layout(message.to_owned(), font, d.danger, room);
    let size = text.size();
    let (words_at, retry_at) = places(area, size);
    ui.painter().galley(words_at, text, d.danger);
    let node = ui.interact(
        Rect::from_min_size(words_at, size),
        ui.id().with("load-error"),
        Sense::hover(),
    );
    tag(ui.ctx(), &node, Some("load-error"));
    name(ui.ctx(), &node, message);
    // 2. The way to try again.
    let spec = NativeButton {
        label: Some("Retry"),
        width: Some(RETRY.x),
        height: RETRY.y,
        font_size: 12.0,
        test_id: Some("load-error-retry"),
        ..NativeButton::default()
    };
    native_button_at(ui, Rect::from_min_size(retry_at, RETRY), &spec).clicked()
}

/// The commit list while its first page is read (`renderGridSkeleton`): seven rows of a circle and a bar, 32 px high, 1 px apart.
pub(crate) fn grid_skeleton(ui: &mut Ui, d: &Design, body: Rect) {
    let node = ui.interact(body, ui.id().with("grid-loading"), Sense::hover());
    tag(ui.ctx(), &node, Some("grid-loading"));
    name(ui.ctx(), &node, "Loading…");
    let inner = body.shrink2(Vec2::new(12.0, 4.0));
    for (row, share) in [0.7_f32, 0.45, 0.6, 0.35, 0.55, 0.4, 0.65].iter().enumerate() {
        let middle = inner.min.y + row as f32 * 33.0 + 16.0;
        let circle = Pos2::new(inner.min.x + 10.0, middle);
        ui.painter().circle_filled(circle, 10.0, d.label_4);
        let bar = Rect::from_min_size(
            Pos2::new(inner.min.x + 28.0, middle - 5.0),
            Vec2::new(inner.width() * share, 10.0),
        );
        ui.painter()
            .rect_filled(bar.intersect(inner), CornerRadius::same(3), d.label_4);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `.loading-block { flex-wrap: wrap; justify-content: center }`.
    #[test]
    fn retry_stands_beside_short_words_and_under_long_ones() {
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 100.0));
        let (words, retry) = places(area, Vec2::new(100.0, 16.0));
        assert_eq!(words, Pos2::new(68.0, 42.0));
        assert_eq!(retry, Pos2::new(176.0, 38.0));
        let (words, retry) = places(area, Vec2::new(270.0, 32.0));
        assert_eq!(words, Pos2::new(15.0, 18.0));
        assert_eq!(retry, Pos2::new(122.0, 58.0));
    }
}
