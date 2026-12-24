//! Single/multi-select list (`$SRC` list-box.tsx).

use super::a11y::tag;
use egui::{Sense, Ui};
use std::collections::BTreeSet;

/// One row.
#[derive(Clone, Debug)]
pub struct ListItem {
    pub id: String,
    pub text: String,
    pub disabled: bool,
}

/// What happened in the list this frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListEvents {
    pub selected: Option<Vec<String>>,
    pub activated: Option<String>,
    pub context: Option<Option<String>>,
}

/// Next selection after a click: ctrl/cmd toggles in multi-select, otherwise replaces; disabled items are ignored.
pub fn click_selection(
    selected: &BTreeSet<String>,
    item: &ListItem,
    multi: bool,
    toggle_modifier: bool,
) -> Option<Vec<String>> {
    // 1. A disabled item never changes the selection.
    if item.disabled {
        return None;
    }
    // 2. ctrl/cmd-click toggles membership only when multi-select is on.
    if multi && toggle_modifier {
        let mut next = selected.clone();
        if !next.remove(&item.id) {
            next.insert(item.id.clone());
        }
        return Some(next.into_iter().collect());
    }
    Some(vec![item.id.clone()])
}

/// Arrow-key move of the active row, clamped to the ends; `step` is +1/-1.
pub fn step_selection(items: &[ListItem], selected: &BTreeSet<String>, step: i32) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    // 1. Current position (-1 when nothing selected, so Down picks row 0).
    let current = items
        .iter()
        .position(|i| selected.contains(&i.id))
        .map_or(-1, |p| p as i32);
    // 2. Clamp into range.
    let next = (current + step).clamp(0, items.len() as i32 - 1);
    items.get(next as usize).map(|i| i.id.clone())
}

/// Draws the list; `empty_message` shows only when there are no items.
pub fn list_box(
    ui: &mut Ui,
    items: &[ListItem],
    selected: &BTreeSet<String>,
    multi: bool,
    empty_message: Option<&str>,
    test_id: Option<&str>,
) -> ListEvents {
    let mut events = ListEvents::default();
    // Focus of any row counts as focus of the list (keyboard navigation).
    let mut focused = false;
    let outer = ui.vertical(|ui| {
        for item in items {
            let is_selected = selected.contains(&item.id);
            let response = ui.add_enabled(
                !item.disabled,
                egui::SelectableLabel::new(is_selected, &item.text),
            );
            tag(
                ui.ctx(),
                &response,
                Some(&format!("{}-{}", test_id.unwrap_or("list"), item.id)),
            );
            focused |= response.has_focus();
            if response.clicked() {
                let modifier = ui.input(|i| i.modifiers.command);
                events.selected = click_selection(selected, item, multi, modifier);
            }
            if crate::widgets::click::double_clicked_here(&response) {
                events.activated = Some(item.id.clone());
            }
            if response.secondary_clicked() {
                events.context = Some(Some(item.id.clone()));
            }
        }
        // 3. Empty message only when there are no items.
        if items.is_empty() {
            if let Some(message) = empty_message {
                ui.weak(message);
            }
        }
    });
    let response = outer.response.interact(Sense::click());
    tag(ui.ctx(), &response, test_id);
    // 4. Arrow keys move the active row while the list is hovered or focused.
    if response.hovered() || focused {
        let step = ui.input(|i| {
            i32::from(i.key_pressed(egui::Key::ArrowDown)) - i32::from(i.key_pressed(egui::Key::ArrowUp))
        });
        if step != 0 {
            if let Some(id) = step_selection(items, selected, step) {
                events.selected = Some(vec![id]);
            }
        }
    }
    events
}
