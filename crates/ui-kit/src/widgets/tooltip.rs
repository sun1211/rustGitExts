//! Tooltip placement and hover-delay model (`$SRC` tooltip.tsx).

use super::popover::{Pos2, Size2};

/// Delay before a tooltip shows, same as `$SRC`.
pub const SHOW_DELAY_MS: u64 = 500;
const GAP: f32 = 6.0;
const MARGIN: f32 = 8.0;

/// Anchor box edges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnchorBox {
    pub left: f32,
    pub top: f32,
    pub bottom: f32,
}

/// Below-left of the anchor when there is room, inside the viewport edges, flipped above otherwise.
pub fn place_tooltip(anchor: AnchorBox, size: Size2, viewport: Size2) -> Pos2 {
    // 1. Shift 6px left of the anchor, then keep inside the left/right margins.
    let left = MARGIN.max((anchor.left - 6.0).min(viewport.width - size.width - MARGIN));
    // 2. Below by GAP, unless that leaves the viewport.
    let below = anchor.bottom + GAP;
    let top = if below + size.height + MARGIN > viewport.height {
        MARGIN.max(anchor.top - size.height - GAP)
    } else {
        below
    };
    Pos2 { left, top }
}

/// Hover state machine: shows after the delay, hides on pointer-down, key, scroll or leaving.
#[derive(Clone, Debug, Default)]
pub struct TooltipState {
    target: Option<String>,
    since_ms: u64,
}

impl TooltipState {
    /// Pointer is over `target` (a stable id) at `now_ms`; moving to another target restarts the delay.
    pub fn hover(&mut self, target: Option<&str>, now_ms: u64) {
        if self.target.as_deref() != target {
            self.target = target.map(str::to_owned);
            self.since_ms = now_ms;
        }
    }
    /// Pointer down, key down, scroll or window blur hides the tooltip until the pointer re-enters.
    pub fn dismiss(&mut self) {
        self.target = None;
    }
    /// The target whose tooltip should be visible at `now_ms`.
    pub fn visible(&self, now_ms: u64) -> Option<&str> {
        let target = self.target.as_deref()?;
        (now_ms.saturating_sub(self.since_ms) >= SHOW_DELAY_MS).then_some(target)
    }
}
