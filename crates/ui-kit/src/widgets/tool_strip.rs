//! Tool strip (`$SRC` tool-strip.tsx): buttons, separators, labels, overflow menu.

use super::a11y::{name, strip_mnemonic, tag};
use egui::Ui;

/// How a button shows itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Display {
    #[default]
    Icon,
    Text,
    Both,
}

/// One strip item.
#[derive(Clone, Debug)]
pub enum ToolStripItem {
    Button {
        id: String,
        label: Option<String>,
        tooltip: Option<String>,
        display: Display,
        disabled: bool,
        checked: bool,
        hidden: bool,
    },
    Separator,
    Label {
        id: String,
        text: String,
    },
}

/// Visible items with leading, trailing and doubled separators removed.
pub fn visible_items(items: &[ToolStripItem]) -> Vec<&ToolStripItem> {
    let mut out: Vec<&ToolStripItem> = Vec::new();
    for item in items {
        // 1. Hidden buttons are dropped.
        if matches!(item, ToolStripItem::Button { hidden: true, .. }) {
            continue;
        }
        // 2. Leading and doubled separators are skipped.
        if matches!(item, ToolStripItem::Separator)
            && out.last().is_none_or(|p| matches!(p, ToolStripItem::Separator))
        {
            continue;
        }
        out.push(item);
    }
    // 3. A trailing separator goes.
    if matches!(out.last(), Some(ToolStripItem::Separator)) {
        out.pop();
    }
    out
}

/// Accessible name: the visible text when the button shows it, else the tooltip.
pub fn accessible_name(label: Option<&str>, tooltip: Option<&str>, display: Display) -> String {
    match (display, label, tooltip) {
        (Display::Text | Display::Both, Some(l), _) => strip_mnemonic(l),
        (_, _, Some(t)) => t.to_owned(),
        (_, Some(l), None) => strip_mnemonic(l),
        _ => String::new(),
    }
}

/// How many items fit in `available` width at `item_width` each; the rest go to the overflow menu.
pub fn split_overflow(count: usize, available: f32, item_width: f32) -> usize {
    if item_width <= 0.0 {
        return count;
    }
    // 1. Everything fits: no overflow button is needed.
    let fit = (available / item_width).floor().max(0.0) as usize;
    if fit >= count {
        return count;
    }
    // 2. Reserve one slot for the overflow button itself.
    fit.saturating_sub(1)
}

/// Draws the strip; returns the id of the clicked button.
pub fn tool_strip(
    ui: &mut Ui,
    label: &str,
    items: &[ToolStripItem],
    disabled: bool,
    item_width: f32,
) -> Option<String> {
    let visible = visible_items(items);
    let shown = split_overflow(visible.len(), ui.available_width(), item_width);
    let mut clicked = None;
    let inner = ui.horizontal(|ui| {
        for item in &visible[..shown] {
            clicked = clicked.take().or_else(|| draw_item(ui, item, disabled));
        }
        // 1. Items that do not fit move into a "»" menu, same actions.
        if shown < visible.len() {
            ui.menu_button("»", |ui| {
                for item in &visible[shown..] {
                    if let ToolStripItem::Button {
                        id,
                        label,
                        tooltip,
                        display,
                        disabled: d,
                        ..
                    } = item
                    {
                        let text = accessible_name(label.as_deref(), tooltip.as_deref(), *display);
                        if ui.add_enabled(!d && !disabled, egui::Button::new(text)).clicked() {
                            clicked = Some(id.clone());
                            ui.close_menu();
                        }
                    }
                }
            });
        }
    });
    // 2. The container is a labelled toolbar.
    name(ui.ctx(), &inner.response, label);
    clicked
}

fn draw_item(ui: &mut Ui, item: &ToolStripItem, strip_disabled: bool) -> Option<String> {
    match item {
        ToolStripItem::Separator => {
            ui.separator();
            None
        }
        ToolStripItem::Label { text, .. } => {
            ui.label(strip_mnemonic(text));
            None
        }
        ToolStripItem::Button {
            id,
            label,
            tooltip,
            display,
            disabled,
            checked,
            ..
        } => {
            let shown = match (display, label) {
                (Display::Icon, _) | (_, None) => "▫".to_owned(),
                (_, Some(l)) => strip_mnemonic(l),
            };
            let response = ui.add_enabled(
                !disabled && !strip_disabled,
                egui::SelectableLabel::new(*checked, shown),
            );
            // 3. Icon-only buttons are named by their tooltip, text buttons by their text.
            name(
                ui.ctx(),
                &response,
                &accessible_name(label.as_deref(), tooltip.as_deref(), *display),
            );
            tag(ui.ctx(), &response, Some(&format!("toolbar-{id}")));
            response.clicked().then(|| id.clone())
        }
    }
}
