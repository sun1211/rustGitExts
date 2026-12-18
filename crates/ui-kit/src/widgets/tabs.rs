//! Tab control (`$SRC` tab-control.tsx).

use super::a11y::{strip_mnemonic, tag};
use egui::Ui;

/// One tab.
#[derive(Clone, Debug)]
pub struct TabSpec {
    pub id: String,
    pub title: String,
    pub hidden: bool,
}

/// Visible tabs only (a hidden tab's button is not rendered).
pub fn visible_tabs(tabs: &[TabSpec]) -> Vec<&TabSpec> {
    tabs.iter().filter(|t| !t.hidden).collect()
}

/// Next/previous visible tab with wrap-around; `step` is +1/-1.
pub fn step_tab(tabs: &[TabSpec], selected: &str, step: i32) -> Option<String> {
    let visible = visible_tabs(tabs);
    if visible.is_empty() {
        return None;
    }
    // 1. Position of the selected tab (0 when it is hidden or unknown).
    let index = visible.iter().position(|t| t.id == selected).unwrap_or(0) as i32;
    // 2. Wrap around both ends.
    let next = (index + step).rem_euclid(visible.len() as i32);
    visible.get(next as usize).map(|t| t.id.clone())
}

/// Draws the strip; returns the tab selected by click or by arrow keys. Pages are drawn by the caller
/// (only the selected one, unless it keeps others mounted).
pub fn tab_strip(ui: &mut Ui, tabs: &[TabSpec], selected: &str, test_id: Option<&str>) -> Option<String> {
    let mut next = None;
    let mut focused = false;
    let inner = ui.horizontal(|ui| {
        for tab in visible_tabs(tabs) {
            let response = ui.selectable_label(tab.id == selected, strip_mnemonic(&tab.title));
            tag(ui.ctx(), &response, Some(&format!("tab-{}", tab.id)));
            focused |= response.has_focus();
            if response.clicked() {
                next = Some(tab.id.clone());
            }
        }
    });
    tag(ui.ctx(), &inner.response, test_id);
    // 3. Arrow keys move between visible tabs.
    let step = ui.input(|i| {
        i32::from(i.key_pressed(egui::Key::ArrowRight)) - i32::from(i.key_pressed(egui::Key::ArrowLeft))
    });
    if step != 0 && (inner.response.hovered() || focused) {
        next = step_tab(tabs, selected, step);
    }
    next
}
