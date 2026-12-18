//! Popover placement and host (`$SRC` popover.tsx).

const MARGIN: f32 = 8.0;

/// Anchor edge used for placement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnchorEdge {
    pub left: f32,
    pub bottom: f32,
}

/// Width/height pair.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size2 {
    pub width: f32,
    pub height: f32,
}

/// Top-left position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pos2 {
    pub left: f32,
    pub top: f32,
}

/// Places a popover under its anchor, slid inside the viewport, flipped above when no room below.
pub fn place_popover(anchor: AnchorEdge, size: Size2, viewport: Size2) -> Pos2 {
    // 1. Left-aligned to the anchor, clamped so the box stays inside the right/left margins.
    let left = MARGIN.max(anchor.left.min(viewport.width - size.width - MARGIN));
    // 2. Prefer 4px under the anchor.
    let below = anchor.bottom + 4.0;
    // 3. Flip above (same `-40` offset as `$SRC`) when the bottom would leave the viewport.
    let top = if below + size.height + MARGIN > viewport.height {
        MARGIN.max(anchor.bottom - size.height - 40.0)
    } else {
        below
    };
    Pos2 { left, top }
}

/// What the popover asks for this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PopoverOutcome {
    pub close: bool,
}

/// Shows a popover under `anchor`; closes on Escape or a click outside it and the anchor.
/// Does not listen for Escape while not shown (it must not steal the key from dialogs).
pub fn show_popover(
    ctx: &egui::Context,
    id: &str,
    anchor: Option<egui::Rect>,
    label: &str,
    body: impl FnOnce(&mut egui::Ui),
) -> PopoverOutcome {
    // 1. Without an anchor nothing is drawn and no key is consumed.
    let Some(anchor) = anchor else {
        return PopoverOutcome::default();
    };
    let mut outcome = PopoverOutcome::default();
    // 2. Escape closes it (consumed so a dialog below does not also close).
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        outcome.close = true;
    }
    let screen = ctx.screen_rect();
    let pos = place_popover(
        AnchorEdge {
            left: anchor.left(),
            bottom: anchor.bottom(),
        },
        Size2 {
            width: 240.0,
            height: 120.0,
        },
        Size2 {
            width: screen.width(),
            height: screen.height(),
        },
    );
    let area = egui::Area::new(egui::Id::new(("popover", id)))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(pos.left, pos.top))
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                let r = ui.scope(body).response;
                super::a11y::name(ui.ctx(), &r, label);
            });
        });
    // 3. A press outside both the popover and its anchor closes it.
    let pressed = ctx.input(|i| i.pointer.any_pressed());
    if pressed {
        if let Some(p) = ctx.input(|i| i.pointer.interact_pos()) {
            if !area.response.rect.contains(p) && !anchor.contains(p) {
                outcome.close = true;
            }
        }
    }
    outcome
}
