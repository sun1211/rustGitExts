//! A double click on one thing. egui counts any two clicks within its double-click time as a double click wherever they land, so two
//! quick presses on two different rows would act on the second one; the original's `dblclick` needs both on the same row.

use egui::{Id, Response};

/// Where the last press of a row is remembered.
fn last_press_id() -> Id {
    Id::new("same-target-last-press")
}

/// Whether this frame's click on `response` is the second click on that same widget within egui's double-click time. Call it for every
/// row that acts on a double click, every frame (it remembers the first click).
pub fn double_clicked_here(response: &Response) -> bool {
    if !response.clicked() {
        return false;
    }
    let ctx = &response.ctx;
    let now = ctx.input(|i| i.time);
    let limit = ctx.options(|o| o.input_options.max_double_click_delay);
    let last: Option<(Id, f64)> = ctx.data(|d| d.get_temp(last_press_id()));
    let again = matches!(last, Some((id, at)) if id == response.id && now - at < limit);
    // Both presses can arrive in one frame (a slow frame): then they are two releases on this widget in this frame's events.
    // egui's own count is not used: it takes an earlier click elsewhere into account.
    let in_one_frame = ctx.input(|i| {
            let releases = i.events.iter().filter(|event| {
                matches!(event, egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, .. }
                    if response.rect.contains(*pos))
            });
            releases.count() >= 2
    });
    let double = again || in_one_frame;
    // A double click is used up: a third quick press starts over.
    ctx.data_mut(|d| {
        if double {
            d.remove::<(Id, f64)>(last_press_id());
        } else {
            d.insert_temp(last_press_id(), (response.id, now));
        }
    });
    double
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Sense, Vec2};

    /// Presses and releases at `at` at `time`; returns which of the two rows saw a double click.
    fn press(ctx: &egui::Context, at: Pos2, time: f64) -> [bool; 2] {
        frames(ctx, at, &[(0.0, &[true]), (0.01, &[false])], time)
    }

    /// One frame per entry: at that offset from `time`, those button states in that order.
    fn frames(ctx: &egui::Context, at: Pos2, steps: &[(f64, &[bool])], time: f64) -> [bool; 2] {
        let mut seen = [false; 2];
        for (step, states) in steps {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(200.0))),
                time: Some(time + step),
                events: std::iter::once(Event::PointerMoved(at))
                    .chain(states.iter().map(|&pressed| Event::PointerButton {
                        pos: at,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }))
                    .collect(),
                ..RawInput::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    for (index, seen) in seen.iter_mut().enumerate() {
                        let rect = Rect::from_min_size(
                            Pos2::new(10.0, 10.0 + 40.0 * index as f32),
                            Vec2::new(100.0, 30.0),
                        );
                        let response = ui.interact(rect, Id::new(("row", index)), Sense::click());
                        *seen |= double_clicked_here(&response);
                    }
                });
            });
        }
        seen
    }

    const FIRST: Pos2 = Pos2::new(20.0, 20.0);
    const SECOND: Pos2 = Pos2::new(20.0, 60.0);

    // Spec (the DOM's `dblclick`): both presses on the same row, within the double-click time.
    #[test]
    fn a_double_click_needs_both_presses_on_the_same_row() {
        let ctx = egui::Context::default();
        press(&ctx, Pos2::new(150.0, 150.0), 0.0);
        // Two rows pressed quickly one after the other: neither is double clicked.
        assert_eq!(press(&ctx, FIRST, 1.0), [false, false]);
        assert_eq!(press(&ctx, SECOND, 1.1), [false, false]);
        // The second row again, quickly: it is.
        assert_eq!(press(&ctx, SECOND, 1.2), [false, true]);
        // Too slow is two single clicks.
        assert_eq!(press(&ctx, FIRST, 2.0), [false, false]);
        assert_eq!(press(&ctx, FIRST, 2.5), [false, false]);
        // A third quick press after a double click starts over.
        assert_eq!(press(&ctx, FIRST, 3.0), [false, false]);
        assert_eq!(press(&ctx, FIRST, 3.1), [true, false]);
        assert_eq!(press(&ctx, FIRST, 3.2), [false, false]);
        // Both presses in one frame count for the row they are on.
        assert_eq!(
            frames(&ctx, SECOND, &[(0.0, &[true, false, true, false])], 5.0),
            [false, true]
        );
    }
}
