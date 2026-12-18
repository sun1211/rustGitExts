//! Segmented control: a labelled radio group of pill buttons.

use super::a11y::{name, strip_mnemonic, tag};
use egui::Ui;

/// Test id of one segment, derived from the group's.
pub fn segment_test_id(group: Option<&str>, option: &str) -> Option<String> {
    group.map(|g| format!("{g}-{option}"))
}

/// Draws the control; returns the clicked option id.
pub fn segmented_control(
    ui: &mut Ui,
    options: &[(&str, &str)],
    value: &str,
    aria_label: &str,
    test_id: Option<&str>,
) -> Option<String> {
    let mut clicked = None;
    let inner = ui.horizontal(|ui| {
        for (id, label) in options {
            // 1. Only the current value is drawn selected (checked).
            let response = ui.selectable_label(*id == value, strip_mnemonic(label));
            tag(ui.ctx(), &response, segment_test_id(test_id, id).as_deref());
            if response.clicked() {
                clicked = Some((*id).to_owned());
            }
        }
    });
    name(ui.ctx(), &inner.response, aria_label);
    tag(ui.ctx(), &inner.response, test_id);
    clicked
}
