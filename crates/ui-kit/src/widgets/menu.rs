//! Menu model + popup menu (`$SRC` menu-model.ts, menu.tsx).

use super::a11y::{strip_mnemonic, tag, toggled};
use super::native::paint_icon_at;
use super::popover_menu::{LEAD_WIDTH, ROW_GAP, ROW_PAD, RULE_BLOCK};
use crate::theme::design::Design;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, Pos2, RichText, TextStyle, TextWrapMode, Ui, Vec2};

/// A roomy row's height. The tallest menu of the app (History: 16 rows, 4 rules) must fit the smallest window (560 px high).
const ROOMY_ROW_HEIGHT: f32 = 28.0;
/// The least distance between a roomy row's label and its shortcut or submenu arrow.
const ROOMY_SHORTCUT_GAP: f32 = 32.0;
/// The size of a roomy row's shortcut (the label is 13 px).
const ROOMY_SHORTCUT_SIZE: f32 = 12.0;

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

/// How roomy a menu is drawn. The caller picks it for its platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuLook {
    /// egui's own tight rows.
    Compact,
    /// Tall rows with a tick column and quiet shortcuts.
    Roomy,
}

/// The measures of a roomy menu, for the rows drawn in `ui` after this.
fn set_roomy_spacing(ui: &mut Ui) {
    let style = ui.style_mut();
    // 1. The rows touch: the pointer never falls between two of them. The gap in x is what egui leaves before a shortcut or an arrow.
    style.spacing.item_spacing = Vec2::new(ROOMY_SHORTCUT_GAP, 0.0);
    style.spacing.button_padding = Vec2::new(ROW_PAD, 0.0);
    style.spacing.interact_size.y = ROOMY_ROW_HEIGHT;
    // 2. A recent repository's path stays on one line: wrapped rows would make a full list taller than a small window.
    style.wrap_mode = Some(TextWrapMode::Extend);
}

/// A roomy row's label, behind the column its tick would take.
fn roomy_label(ui: &Ui, label: &str) -> LayoutJob {
    let mut job = LayoutJob::default();
    // Why the placeholder colour: the button puts its own ink there (hovered, greyed out).
    let format = TextFormat::simple(TextStyle::Button.resolve(ui.style()), Color32::PLACEHOLDER);
    job.append(label, LEAD_WIDTH + ROW_GAP, format);
    job
}

/// Draws one roomy leaf row: tick column, label, quiet shortcut.
fn roomy_row(ui: &mut Ui, item: &MenuItem, label: &str) -> egui::Response {
    let design = Design::of(ui.visuals().dark_mode);
    let mut button = egui::Button::new(roomy_label(ui, label));
    if let Some(shortcut) = &item.shortcut {
        let text = RichText::new(shortcut).size(ROOMY_SHORTCUT_SIZE);
        button = button.shortcut_text(text.color(design.label_2));
    }
    let response = ui.add_enabled(!item.disabled, button);
    // The tick is painted beside the label, not written into it; a screen reader gets it as the row's state.
    if item.checked {
        let ink = if item.disabled {
            design.label_3
        } else {
            design.label
        };
        let at = Pos2::new(response.rect.left() + ROW_PAD, response.rect.center().y);
        paint_icon_at(ui, "check-bold", at, LEAD_WIDTH, ink);
        toggled(ui.ctx(), &response, true);
    }
    response
}

/// Draws one compact leaf row: the tick is part of the label.
fn compact_row(ui: &mut Ui, item: &MenuItem, label: String) -> egui::Response {
    let mut button = egui::Button::new(if item.checked {
        format!("✓ {label}")
    } else {
        label
    });
    if let Some(shortcut) = &item.shortcut {
        button = button.shortcut_text(shortcut);
    }
    ui.add_enabled(!item.disabled, button)
}

/// Draws entries into a menu `ui`; returns the id of the chosen item. A disabled item cannot be chosen
/// and shows its reason on hover.
pub fn draw_menu_entries(
    ui: &mut Ui,
    entries: &[MenuEntry],
    test_prefix: &str,
    look: MenuLook,
) -> Option<String> {
    let mut chosen = None;
    let roomy = look == MenuLook::Roomy;
    // 0. Each menu and submenu is an area of its own that starts from egui's spacing.
    if roomy {
        set_roomy_spacing(ui);
    }
    for entry in entries {
        match entry {
            MenuEntry::Separator if roomy => {
                ui.add(egui::Separator::default().spacing(RULE_BLOCK));
            }
            MenuEntry::Separator => {
                ui.separator();
            }
            MenuEntry::Item(item) => {
                let label = strip_mnemonic(&item.label);
                let test_id = format!("{test_prefix}{}", item.id);
                // 1. A submenu opens on hover/click and bubbles the chosen id up.
                if let Some(children) = &item.children {
                    let title: egui::WidgetText = if roomy {
                        roomy_label(ui, &label).into()
                    } else {
                        label.into()
                    };
                    let inner =
                        ui.menu_button(title, |ui| draw_menu_entries(ui, children, test_prefix, look));
                    tag(ui.ctx(), &inner.response, Some(&test_id));
                    if let Some(Some(id)) = inner.inner {
                        chosen = Some(id);
                        ui.close_menu();
                    }
                    continue;
                }
                // 2. Leaf: label with shortcut, check mark, disabled state.
                let mut response = if roomy {
                    roomy_row(ui, item, &label)
                } else {
                    compact_row(ui, item, label)
                };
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
