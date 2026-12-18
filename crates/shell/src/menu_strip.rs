//! Menu strip built from `menu-model` output and command metadata.

use gx_menu_model::{MenuModelMenu, MenuModelNode, NodeKind};
use gx_ui_kit::widgets::menu::{draw_menu_entries, MenuEntry, MenuItem};

/// Converts a built menu tree into widget entries; `reason` explains why an item is disabled
/// (the command's `enabled()` message).
pub fn to_entries(nodes: &[MenuModelNode], reason: &dyn Fn(&str) -> Option<String>) -> Vec<MenuEntry> {
    nodes
        .iter()
        .map(|node| {
            // 1. Dividers stay dividers.
            if node.kind == NodeKind::Separator {
                return MenuEntry::Separator;
            }
            // 2. A disabled item carries the reason its command gave.
            let disabled_reason = if node.enabled {
                None
            } else {
                node.command.as_ref().and_then(|c| reason(&c.id))
            };
            MenuEntry::Item(MenuItem {
                id: node.id.clone(),
                label: node.label.clone(),
                shortcut: node.shortcut_text.clone(),
                checked: node.checked.unwrap_or(false),
                disabled: !node.enabled,
                disabled_reason,
                hidden: false,
                children: node.children.as_ref().map(|c| to_entries(c, reason)),
            })
        })
        .collect()
}

/// Draws the menu bar; returns the id of the chosen item.
pub fn menu_strip(
    ui: &mut egui::Ui,
    menus: &[MenuModelMenu],
    reason: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    let mut chosen = None;
    egui::menu::bar(ui, |ui| {
        for menu in menus {
            let entries = to_entries(&menu.items, reason);
            let inner = ui.menu_button(gx_ui_kit::widgets::a11y::strip_mnemonic(&menu.label), |ui| {
                draw_menu_entries(ui, &entries, "menu-")
            });
            gx_ui_kit::widgets::a11y::tag(ui.ctx(), &inner.response, Some(&format!("menu-top-{}", menu.id)));
            if let Some(Some(id)) = inner.inner {
                chosen = Some(id);
            }
        }
    });
    chosen
}
