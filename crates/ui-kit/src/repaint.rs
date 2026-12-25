//! How often a window draws while nobody touches it (ARCHITECTURE I12, RES-C2). A frame is asked for by an input, by a message of the kernel
//! (it wakes the window), or here: by what moves on the screen, at the pace it moves.

use std::time::Duration;

use egui::{Context, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo, WidgetType};

/// A dialog or a window that waits for a command looks again this often; the end of the command wakes it at once.
const WAITING: Duration = Duration::from_millis(100);
/// The spinner turns in steps of this length.
const SPINNING: Duration = Duration::from_millis(50);

/// The time of one frame. Why: egui takes it off every delay, so that 16 ms means "now", and a window that no display slows down draws
/// without a pause; added first, the delay is what it says.
fn a_frame(ctx: &Context) -> Duration {
    Duration::from_secs_f32(ctx.input(|i| i.predicted_dt).max(0.0))
}

/// Something runs whose progress or end is on the screen. Call it in every frame that still waits, never in one that does not.
pub fn while_waiting(ctx: &Context) {
    ctx.request_repaint_after(WAITING + a_frame(ctx));
}

/// The toolkit's busy indicator with a pace: `egui::Spinner` draws the same arc but asks for the next frame at once, every time.
pub fn spinner_at(ui: &mut Ui, rect: Rect) -> Response {
    let response = ui.interact(rect, ui.next_auto_id(), Sense::hover());
    ui.skip_ahead_auto_ids(1);
    response.widget_info(|| WidgetInfo::new(WidgetType::ProgressIndicator));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    ui.ctx().request_repaint_after(SPINNING + a_frame(ui.ctx()));
    // The arc of `egui::Spinner` 0.31: its start turns once a second, its length breathes with the sine of the clock.
    let radius = rect.height() / 2.0 - 2.0;
    let time = ui.input(|i| i.time);
    let start = time * std::f64::consts::TAU;
    let end = start + 240_f64.to_radians() * time.sin();
    let points = (0..20)
        .map(|n| {
            let (sin, cos) = egui::lerp(start..=end, f64::from(n) / 20.0).sin_cos();
            rect.center() + radius * Vec2::new(cos as f32, sin as f32)
        })
        .collect();
    let color = ui.visuals().strong_text_color();
    ui.painter().add(Shape::line(points, Stroke::new(3.0_f32, color)));
    response
}
