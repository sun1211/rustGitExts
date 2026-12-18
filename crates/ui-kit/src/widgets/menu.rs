//! Menu model + popup menu (`$SRC` menu-model.ts, menu.tsx).

use super::a11y::{strip_mnemonic, tag};
use egui::Ui;

/// One selectable menu item.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuItem {
    pub id: String,
    pub label: String,
    pub shortcut: Option<String>,
    pub checked: bool,
    pub disabled: bool,
    /// Why the item is disabled (shown as its hover text).
    pub disabled_reason: Option<String>,
    pub hidden: bool,
    pub children: Option<Vec<MenuEntry>>,
}

impl MenuItem {
    /// An enabled, visible leaf item.
    pub fn new(id: &str, label: &str) -> Self {
        Self {
            id: id.to_owned(),
            label: label.to_owned(),
            ..Self::default()
        }
    }
}

/// Item or separator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuEntry {
    Item(MenuItem),
    Separator,
}

/// Drops hidden items, then removes leading, trailing and doubled separators, recursing into submenus.
pub fn normalize_menu(entries: &[MenuEntry]) -> Vec<MenuEntry> {
    // 1. Hidden items go; submenus are normalised recursively.
    let mut visible = Vec::new();
    for entry in entries {
        match entry {
            MenuEntry::Separator => visible.push(MenuEntry::Separator),
            MenuEntry::Item(item) if item.hidden => {}
            MenuEntry::Item(item) => {
                let mut item = item.clone();
                item.children = item.children.as_deref().map(normalize_menu);
                visible.push(MenuEntry::Item(item));
            }
        }
    }
    // 2. Leading and doubled separators are dropped as they are met.
    let mut result: Vec<MenuEntry> = Vec::new();
    for entry in visible {
        let skip = entry == MenuEntry::Separator && result.last().is_none_or(|p| *p == MenuEntry::Separator);
        if !skip {
            result.push(entry);
        }
    }
    // 3. A trailing separator is dropped.
    if result.last() == Some(&MenuEntry::Separator) {
        result.pop();
    }
    result
}

/// Evaluates a lazily built menu source and normalises it.
pub fn resolve_menu_source(source: impl FnOnce() -> Vec<MenuEntry>) -> Vec<MenuEntry> {
    normalize_menu(&source())
}

/// Draws entries into a menu `ui`; returns the id of the chosen item. A disabled item cannot be chosen
/// and shows its reason on hover.
pub fn draw_menu_entries(ui: &mut Ui, entries: &[MenuEntry], test_prefix: &str) -> Option<String> {
    let mut chosen = None;
    for entry in entries {
        match entry {
            MenuEntry::Separator => {
                ui.separator();
            }
            MenuEntry::Item(item) => {
                let label = strip_mnemonic(&item.label);
                let test_id = format!("{test_prefix}{}", item.id);
                // 1. A submenu opens on hover/click and bubbles the chosen id up.
                if let Some(children) = &item.children {
                    let inner = ui.menu_button(&label, |ui| draw_menu_entries(ui, children, test_prefix));
                    tag(ui.ctx(), &inner.response, Some(&test_id));
                    if let Some(Some(id)) = inner.inner {
                        chosen = Some(id);
                        ui.close_menu();
                    }
                    continue;
                }
                // 2. Leaf: label with shortcut, check mark, disabled state.
                let mut button = egui::Button::new(if item.checked {
                    format!("✓ {label}")
                } else {
                    label
                });
                if let Some(shortcut) = &item.shortcut {
                    button = button.shortcut_text(shortcut);
                }
                let mut response = ui.add_enabled(!item.disabled, button);
                // 3. The reason a command is disabled is shown on hover.
                if item.disabled {
                    if let Some(reason) = &item.disabled_reason {
                        response = response.on_disabled_hover_text(reason);
                    }
                }
                tag(ui.ctx(), &response, Some(&test_id));
                if response.clicked() {
                    chosen = Some(item.id.clone());
                    ui.close_menu();
                }
            }
        }
    }
    chosen
}
