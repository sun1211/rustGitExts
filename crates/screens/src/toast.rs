//! The small notices at the window's bottom right corner (`app/app-context.tsx` `notify`, `mac.css` `.toast`): each stays four seconds.
//! Different on purpose: egui cannot blur what lies behind, so the background is opaque.

use egui::{Align2, Color32, Context, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};

/// `TOAST_LIFETIME_MS`, in seconds.
const LIFETIME: f64 = 4.0;
/// `.toast-host`: 14 px from the corner, 6 px between notices; `.toast`: 8 px above and 14 px at the sides, 8 px after the icon.
const EDGE: f32 = 14.0;
const GAP: f32 = 6.0;
const PAD: Vec2 = Vec2::new(14.0, 8.0);
const ICON: f32 = 17.0;
const ICON_GAP: f32 = 8.0;
/// The coloured bar at the left.
const BAR: f32 = 3.0;
const RADIUS: u8 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Info,
    Warning,
    Error,
}

/// The notices on screen, oldest first, with the time each goes away.
#[derive(Clone, Debug, Default)]
pub struct Toasts(Vec<(String, Tone, f64)>);

impl Toasts {
    /// Adds a notice at time `now` (seconds).
    pub fn notify(&mut self, message: impl Into<String>, tone: Tone, now: f64) {
        self.0.push((message.into(), tone, now + LIFETIME));
    }

    /// Drops what has had its time; how long until the next one goes.
    fn expire(&mut self, now: f64) -> Option<f64> {
        self.0.retain(|(_, _, until)| *until > now);
        self.0.iter().map(|(_, _, until)| until - now).reduce(f64::min)
    }
}

/// Draws the notices over everything; they take no clicks.
pub fn show(ctx: &Context, toasts: &mut Toasts) {
    let Some(next) = toasts.expire(ctx.input(|i| i.time)) else {
        return;
    };
    ctx.request_repaint_after(std::time::Duration::from_secs_f64(next));
    let screen = ctx.screen_rect();
    egui::Area::new("toasts".into())
        .order(egui::Order::Tooltip)
        .fixed_pos(screen.min)
        .interactable(false)
        .show(ctx, |ui| {
            let d = Design::of(ui.visuals().dark_mode);
            // The newest sits lowest, as in the original's column.
            let mut bottom = screen.max.y - EDGE;
            for (index, (message, tone, _)) in toasts.0.iter().enumerate().rev() {
                let (color, icon) = match tone {
                    Tone::Info => (d.accent, "information"),
                    Tone::Warning => (d.warning, "warning"),
                    Tone::Error => (d.danger, "status-badge-error"),
                };
                let font = FontId::new(13.0, weight_family(400));
                let room = screen.width() - 2.0 * (EDGE + PAD.x) - ICON - ICON_GAP - BAR;
                let galley = ui.painter().layout(message.clone(), font, d.label, room);
                let inner = Vec2::new(ICON + ICON_GAP + galley.size().x, galley.size().y.max(ICON));
                let size = inner + 2.0 * PAD + Vec2::new(BAR, 0.0);
                let rect =
                    Rect::from_min_size(Pos2::new(screen.max.x - EDGE - size.x, bottom - size.y), size);
                // 1. The box: its shadow, the coloured bar showing at the left, the surface over it, the border.
                let radius = CornerRadius::same(RADIUS);
                let shadow = egui::Shadow {
                    offset: [0, 4],
                    blur: 14,
                    spread: 0,
                    color: Color32::from_black_alpha(40),
                };
                ui.painter().add(shadow.as_shape(rect, radius));
                ui.painter().rect_filled(rect, radius, color);
                let surface = Rect::from_min_max(rect.min + Vec2::new(BAR, 0.0), rect.max);
                ui.painter().rect_filled(surface, radius, d.content);
                let border = Stroke::new(1.0_f32, d.separator);
                ui.painter()
                    .rect_stroke(surface, radius, border, StrokeKind::Inside);
                // 2. The icon and the words.
                let left = surface.min.x + PAD.x;
                let slot =
                    Rect::from_center_size(Pos2::new(left + ICON / 2.0, rect.center().y), Vec2::splat(ICON));
                if let Some(image) = gx_ui_kit::icons::image(icon, ICON, color) {
                    image.paint_at(ui, slot);
                }
                let at = Align2::LEFT_CENTER
                    .anchor_size(Pos2::new(slot.max.x + ICON_GAP, rect.center().y), galley.size())
                    .min;
                ui.painter().galley(at, galley, d.label);
                let node = ui.interact(rect, ui.id().with(("toast", index)), egui::Sense::hover());
                tag(ui.ctx(), &node, Some("toast"));
                name(ui.ctx(), &node, message);
                bottom -= size.y + GAP;
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notice_stays_four_seconds() {
        let mut toasts = Toasts::default();
        assert_eq!(toasts.expire(0.0), None);
        toasts.notify("one", Tone::Info, 1.0);
        toasts.notify("two", Tone::Error, 3.0);
        assert_eq!(toasts.expire(4.0), Some(1.0));
        assert_eq!(toasts.expire(5.0), Some(2.0));
        assert_eq!(toasts.0.len(), 1);
        assert_eq!(toasts.expire(7.0), None);
    }
}
