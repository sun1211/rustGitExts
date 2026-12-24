//! The Hotkeys page of the Settings dialog (`settings/custom-pages.tsx` `HotkeysPage`): the scopes on the left with a button that resets
//! every key, the commands of the chosen scope with their keys on the right, and under them the box that records a new chord with Apply and
//! Clear. A change goes to the core at once (`hotkeys.setBinding`, `hotkeys.reset`), not through the dialog's draft: the menus and the
//! shortcuts follow the keymap the moment it changes.
//!
//! What the page decides is plain functions, so they are unit tests; the drawing follows the original's markup measured in headless
//! Chromium (`.hotkeys-page`, `.two-pane`, `.push-grid`, `.kbd`, `.inline-row`, `.field-error` under the mac skin).

use egui::{Align2, CornerRadius, Event, FontId, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, Vec2};
use gx_hotkeys_model::{
    format_binding, is_reserved_mac_binding, HotkeyBinding, HotkeyCommand, HotkeyDefinition, HotkeyPlatform,
    HotkeyScope,
};
use gx_shell::hotkeys::key_input;
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{key_box, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{button_auto_width, native_button_at, Tone, TEXT_NUDGE_Y};
use gx_ui_kit::widgets::popover_menu::{chord_width, paint_chord};
use serde_json::{json, Value};

use crate::settings_pages::{wrap_words, BODY_WIDTH};
use crate::submodules_dialog::action_spec;
use crate::Intent;

/// What the page keeps between frames. It starts afresh whenever the page is entered (the original's component state).
#[derive(Clone, Debug)]
pub struct HotkeysUi {
    /// The scope whose commands the grid lists (`scope`).
    pub scope: HotkeyScope,
    /// The command whose row was pressed (`selectedCommand`): every row of that command in the scope is shown chosen.
    pub selected: Option<HotkeyCommand>,
    /// The chord the box recorded and that Apply would store (`recorded`).
    pub recorded: Option<HotkeyBinding>,
    /// The effective keymap, as the core holds it; the dialog sets it every frame before it draws the page.
    pub keymap: Vec<HotkeyDefinition>,
    /// What the page asked of the core this frame (Apply, Clear, Reset); the dialog takes it after drawing.
    pub asks: Vec<Intent>,
    /// The recording box has the keyboard: Escape and Enter are recorded, not the dialog's.
    pub recording: bool,
}

impl Default for HotkeysUi {
    fn default() -> Self {
        Self {
            scope: HotkeyScope::Browse,
            selected: None,
            recorded: None,
            keymap: Vec::new(),
            asks: Vec::new(),
            recording: false,
        }
    }
}

/// The platform whose keys the page records and shows (the one the app runs on).
pub fn platform() -> HotkeyPlatform {
    crate::commit_keys::platform()
}

/// The scopes of the keymap, in the order they first appear in it (`new Set(keymap.map(scope))`).
pub fn scopes_of(keymap: &[HotkeyDefinition]) -> Vec<HotkeyScope> {
    let mut scopes: Vec<HotkeyScope> = Vec::new();
    for definition in keymap {
        if !scopes.contains(&definition.scope) {
            scopes.push(definition.scope);
        }
    }
    scopes
}

/// The rows of one scope: every definition of it, in keymap order (a command with two keys has two rows).
pub fn rows_of(keymap: &[HotkeyDefinition], scope: HotkeyScope) -> Vec<&HotkeyDefinition> {
    keymap.iter().filter(|d| d.scope == scope).collect()
}

/// A command's name as the grid writes it: `goToCurrentRevision` is "Go To Current Revision" (a space before every capital, the first
/// letter capital).
pub fn humanize(command: HotkeyCommand) -> String {
    let mut words = String::new();
    for (index, letter) in command.as_str().chars().enumerate() {
        if letter.is_ascii_uppercase() {
            words.push(' ');
        }
        if index == 0 {
            words.extend(letter.to_uppercase());
        } else {
            words.push(letter);
        }
    }
    words
}

/// Two bindings are the same chord: the same key whatever its case, and the same modifiers. Whether the chord also works while typing in a
/// field does not make it another chord.
pub fn same_binding(a: &HotkeyBinding, b: &HotkeyBinding) -> bool {
    a.key.to_uppercase() == b.key.to_uppercase()
        && a.mod_key == b.mod_key
        && a.shift == b.shift
        && a.alt == b.alt
}

/// Another command that would fire on the same keys while `scope` is active: one of its own scope, or, because the browse window is live
/// under the grid, one of Browse for a RevisionGrid key and one of RevisionGrid for a Browse key. The command being edited never clashes
/// with itself.
pub fn find_conflict<'a>(
    keymap: &'a [HotkeyDefinition],
    scope: HotkeyScope,
    command: Option<HotkeyCommand>,
    binding: &HotkeyBinding,
) -> Option<&'a HotkeyDefinition> {
    let clashing = |definition: &HotkeyDefinition| {
        definition.scope == scope
            || (definition.scope == HotkeyScope::Browse && scope == HotkeyScope::RevisionGrid)
            || (definition.scope == HotkeyScope::RevisionGrid && scope == HotkeyScope::Browse)
    };
    keymap.iter().find(|definition| {
        clashing(definition)
            && Some(definition.command) != command
            && same_binding(&definition.binding, binding)
    })
}

/// The chord of a key press: the key as the keymap writes it, with ⌘ (Ctrl elsewhere) as the "mod" key, Shift and Alt as they are.
pub fn binding_from_press(
    key: egui::Key,
    modifiers: egui::Modifiers,
    platform: HotkeyPlatform,
) -> HotkeyBinding {
    let input = key_input(key, modifiers, platform);
    HotkeyBinding {
        key: input.key,
        mod_key: match platform {
            HotkeyPlatform::Mac => input.meta_key,
            HotkeyPlatform::Other => input.ctrl_key,
        },
        shift: input.shift_key,
        alt: input.alt_key,
        allow_in_text_fields: false,
    }
}

/// A key as the grid and the box show it; a binding without a key is "None".
pub fn key_text(binding: &HotkeyBinding, platform: HotkeyPlatform) -> String {
    if binding.key.is_empty() {
        return "None".to_owned();
    }
    format_binding(binding, platform)
}

/// What the recording box holds: "None" until a chord was recorded.
pub fn recorded_text(binding: Option<&HotkeyBinding>, platform: HotkeyPlatform) -> String {
    binding.map_or_else(|| "None".to_owned(), |b| key_text(b, platform))
}

/// The line under the box: who uses the chord already, or why macOS keeps it; nothing when the chord is free.
pub fn conflict_text(conflict: Option<&HotkeyDefinition>, reserved: bool) -> String {
    if let Some(definition) = conflict {
        return format!("Already used by {}.", humanize(definition.command));
    }
    if reserved {
        return "macOS uses this shortcut for text editing or the system; pick another one.".to_owned();
    }
    String::new()
}

/// Whether macOS keeps the chord for itself (text editing or the system); only a Mac has that rule.
pub fn is_reserved(binding: Option<&HotkeyBinding>, platform: HotkeyPlatform) -> bool {
    platform == HotkeyPlatform::Mac && binding.is_some_and(is_reserved_mac_binding)
}

/// Apply is on when a chord was recorded and nothing else uses it and macOS does not keep it.
pub fn apply_enabled(recorded: Option<&HotkeyBinding>, conflict: bool, reserved: bool) -> bool {
    recorded.is_some() && !conflict && !reserved
}

/// The command `hotkeys.setBinding` takes: the chord for one command of one scope. A flag that is off is left out, as the original's
/// binding leaves it out; a chord without a key clears the command.
pub fn set_binding_params(scope: HotkeyScope, command: HotkeyCommand, binding: &HotkeyBinding) -> Value {
    let mut chord = serde_json::Map::new();
    chord.insert("key".into(), json!(binding.key));
    for (name, on) in [
        ("mod", binding.mod_key),
        ("shift", binding.shift),
        ("alt", binding.alt),
    ] {
        if on {
            chord.insert(name.into(), json!(true));
        }
    }
    json!({ "scope": scope.as_str(), "command": command.as_str(), "binding": chord })
}

/// Apply (`apply(recorded)`) and Clear (`apply({ key: "" })`): store `binding` for the selected command, and forget the recorded chord. With
/// no command selected nothing is stored.
pub fn apply(state: &mut HotkeysUi, binding: &HotkeyBinding) {
    // The command must have a row in the shown scope (`current = inScope.find(...)`).
    let Some(command) = state.selected.filter(|command| {
        state
            .keymap
            .iter()
            .any(|d| d.scope == state.scope && d.command == *command)
    }) else {
        return;
    };
    state.asks.push(Intent::run(
        "hotkeys.setBinding",
        set_binding_params(state.scope, command, binding),
    ));
    state.recorded = None;
}

/// "Reset all Hotkeys to defaults": the core drops every override.
pub fn reset_all(state: &mut HotkeysUi) {
    state.asks.push(Intent::run("hotkeys.reset", Value::Null));
}

/// Chooses a scope: its commands are listed and no command is selected (the recorded chord stays, as in the original).
pub fn choose_scope(state: &mut HotkeysUi, scope: HotkeyScope) {
    state.scope = scope;
    state.selected = None;
}

/// Chooses a command: the chord recorded for another one is dropped.
pub fn choose_command(state: &mut HotkeysUi, command: HotkeyCommand) {
    state.selected = Some(command);
    state.recorded = None;
}

// ---- Layout: measured on the original's markup in headless Chromium (mac skin, the dialog's 1000 x 700) ----------------------------

/// The page's padding (`.hotkeys-page`) and the gap between its two panes (`.two-pane`).
const PAD: f32 = 8.0;
const PANE_GAP: f32 = 10.0;
/// The left column and its list (`.two-pane-left .ui-list`): 30 px rows with 10 px of padding, in a box with a 1 px rule and 8 px corners.
const LEFT_WIDTH: f32 = 300.0;
const COLUMN_GAP: f32 = 4.0;
const ITEM_HEIGHT: f32 = 30.0;
const ITEM_PAD: f32 = 10.0;
const ITEM_FONT: f32 = 12.5;
const ITEM_RADIUS: u8 = 6;
const LIST_RADIUS: u8 = 8;
const BUTTON_HEIGHT: f32 = 32.0;
/// The grid (`.push-grid`): half a pixel of border round it (the borders collapse), a header of 23.84 and rows of 25.875.
const EDGE: f32 = 0.5;
const HEADER_HEIGHT: f32 = 23.84;
const ROW_HEIGHT: f32 = 25.875;
const CELL_PAD_X: f32 = 8.0;
const GRID_RADIUS: u8 = 8;
const CELL_FONT: f32 = 12.5;
const HEADER_FONT: f32 = 11.0;
/// The text of a cell sits 4.5 px under the row's top (4 px padding and the half pixel of the collapsed border) in a 15 px box.
const CELL_TOP: f32 = 4.5;
const CELL_BOX: f32 = 15.0;
/// The key chip (`.kbd`): 11 px text with 6 px at each side in a 15 px high box with 4 px corners.
const KBD_FONT: f32 = 11.0;
const KBD_PAD_X: f32 = 6.0;
const KBD_RADIUS: u8 = 4;
/// The row under the grid (`.inline-row`): 14 px under it (the gap and the margin), a rule, 8 px of padding and the 32 px controls.
const ROW_GAP: f32 = 14.0;
const ROW_RULE: f32 = 1.0;
const ROW_PAD_TOP: f32 = 8.0;
const ROW_CONTROLS: f32 = 32.0;
const ROW_ITEM_GAP: f32 = 8.0;
const ROW_FONT: f32 = 13.0;
const RECORDER_WIDTH: f32 = 160.0;
/// The message under the row (`.field-error`): 11 px text on a 14.85 line, 17 px under the row (its margin, the gap and the row's own).
const ERROR_TOP: f32 = 17.0;
const ERROR_FONT: f32 = 11.0;
const ERROR_LINE: f32 = 14.85;
/// A page that scrolls gives 12 px of its width to the scroll bar.
const SCROLL_GUTTER: f32 = 12.0;

/// The height of the grid for `rows` rows.
pub fn grid_height(rows: usize) -> f32 {
    2.0 * EDGE + HEADER_HEIGHT + ROW_HEIGHT * rows as f32
}

/// How far down the page its content reaches (what the page would scroll to): the bottom of the row with the box, or of the message under
/// it when there is one.
pub fn content_height(rows: usize, message_lines: usize) -> f32 {
    let row_bottom = PAD + grid_height(rows) + ROW_GAP + ROW_RULE + ROW_PAD_TOP + ROW_CONTROLS;
    if message_lines == 0 {
        return row_bottom;
    }
    row_bottom + ERROR_TOP + ERROR_LINE * message_lines as f32
}

/// The widths of the two columns of a grid `total` wide: each is as wide as its widest cell asks, and what is left over is shared in that
/// proportion (an auto table).
pub fn column_widths(first: f32, second: f32, total: f32) -> (f32, f32) {
    let wanted = first + second;
    if wanted <= 0.0 {
        return (total, 0.0);
    }
    let one = total * first / wanted;
    (one, total - one)
}

/// The width of `text` set in `font`, with `spacing` px added after each letter (CSS `letter-spacing`).
fn width_of(ui: &Ui, text: &str, font: FontId, spacing: f32) -> f32 {
    let base = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE)
        .size()
        .x;
    base + spacing * text.chars().count() as f32
}

/// Draws the page into `page` (the area under the dialog's title). It scrolls when the grid is taller than the area.
pub fn draw(ui: &mut Ui, page: Rect, state: &mut HotkeysUi, d: &Design) {
    let platform = platform();
    let node = ui.interact(page, ui.id().with("hotkeys-page"), Sense::hover());
    tag(ui.ctx(), &node, Some("hotkeys-page"));
    // 1. What the page shows and what the recorded chord says about itself.
    let rows = rows_of(&state.keymap, state.scope);
    let has_selection = state
        .selected
        .is_some_and(|command| rows.iter().any(|row| row.command == command));
    let conflict = state
        .recorded
        .as_ref()
        .and_then(|b| find_conflict(&state.keymap, state.scope, state.selected, b))
        .cloned();
    let reserved = is_reserved(state.recorded.as_ref(), platform);
    let message = conflict_text(conflict.as_ref(), reserved);
    // 2. Whether it scrolls decides the width: the bar takes its gutter from the page.
    let measure_message = |text: &str, width: f32| -> usize {
        if text.is_empty() {
            return 0;
        }
        let font = FontId::new(ERROR_FONT, weight_family(400));
        let measure = |t: &str| width_of(ui, t, font.clone(), 0.0);
        wrap_words(text, width, &measure).len()
    };
    let wide = BODY_WIDTH - 2.0 * PAD - LEFT_WIDTH - PANE_GAP;
    let lines = measure_message(&message, wide);
    let scrolls = content_height(rows.len(), lines) > page.height();
    let width = if scrolls {
        BODY_WIDTH - SCROLL_GUTTER
    } else {
        BODY_WIDTH
    };
    let right_width = width - 2.0 * PAD - LEFT_WIDTH - PANE_GAP;
    let lines = measure_message(&message, right_width);
    let height = content_height(rows.len(), lines).max(page.height());
    let rows: Vec<HotkeyDefinition> = rows.into_iter().cloned().collect();
    // 3. The content, in a scroll area the size of the page.
    ui.scope_builder(UiBuilder::new().max_rect(page), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("hotkeys-scroll")
            .max_height(page.height())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let origin = ui.cursor().min;
                ui.allocate_space(Vec2::new(width, height));
                draw_left(ui, d, origin, page.height(), state);
                draw_right(
                    ui,
                    d,
                    Pos2::new(origin.x + PAD + LEFT_WIDTH + PANE_GAP, origin.y + PAD),
                    right_width,
                    &rows,
                    has_selection,
                    conflict.as_ref(),
                    reserved,
                    &message,
                    lines,
                    state,
                );
            });
    });
}

/// The scopes in a bordered list, and the button that resets every key under it.
fn draw_left(ui: &mut Ui, d: &Design, origin: Pos2, page_height: f32, state: &mut HotkeysUi) {
    let column_height = page_height - 2.0 * PAD;
    let list = Rect::from_min_size(
        Pos2::new(origin.x + PAD, origin.y + PAD),
        Vec2::new(LEFT_WIDTH, column_height - BUTTON_HEIGHT - COLUMN_GAP),
    );
    ui.painter()
        .rect_filled(list, CornerRadius::same(LIST_RADIUS), d.content);
    ui.painter().rect_stroke(
        list,
        CornerRadius::same(LIST_RADIUS),
        Stroke::new(1.0_f32, d.separator),
        egui::StrokeKind::Inside,
    );
    let frame = ui.interact(list, ui.id().with("hotkey-scopes"), Sense::hover());
    tag(ui.ctx(), &frame, Some("hotkey-scopes"));
    let inner = list.shrink(1.0);
    for (index, scope) in scopes_of(&state.keymap).into_iter().enumerate() {
        let rect = Rect::from_min_size(
            Pos2::new(inner.min.x, inner.min.y + index as f32 * ITEM_HEIGHT),
            Vec2::new(inner.width(), ITEM_HEIGHT),
        );
        if rect.max.y > inner.max.y {
            break;
        }
        let response = ui.interact(
            rect,
            ui.id().with(("hotkey-scope", scope.as_str())),
            Sense::click(),
        );
        let fill = if state.scope == scope {
            Some(d.selection_tint)
        } else if response.hovered() {
            Some(d.control_hover)
        } else {
            None
        };
        if let Some(fill) = fill {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(ITEM_RADIUS), fill);
        }
        ui.painter().text(
            Pos2::new(rect.min.x + ITEM_PAD, rect.center().y + TEXT_NUDGE_Y),
            Align2::LEFT_CENTER,
            scope.as_str(),
            FontId::new(ITEM_FONT, weight_family(400)),
            d.label,
        );
        tag(
            ui.ctx(),
            &response,
            Some(&format!("hotkey-scope-{}", scope.as_str())),
        );
        name(ui.ctx(), &response, scope.as_str());
        if response.clicked() {
            choose_scope(state, scope);
        }
    }
    let reset = Rect::from_min_size(
        Pos2::new(list.min.x, list.max.y + COLUMN_GAP),
        Vec2::new(LEFT_WIDTH, BUTTON_HEIGHT),
    );
    let spec = gx_ui_kit::widgets::native::NativeButton {
        width: Some(reset.width()),
        ..action_spec(
            "Reset all Hotkeys to defaults",
            None,
            Tone::Default,
            true,
            "hotkeys-reset",
        )
    };
    if native_button_at(ui, reset, &spec).clicked() {
        reset_all(state);
    }
}

/// The grid, the row with the recording box, and the message under it.
#[allow(clippy::too_many_arguments)]
fn draw_right(
    ui: &mut Ui,
    d: &Design,
    top_left: Pos2,
    width: f32,
    rows: &[HotkeyDefinition],
    has_selection: bool,
    conflict: Option<&HotkeyDefinition>,
    reserved: bool,
    message: &str,
    message_lines: usize,
    state: &mut HotkeysUi,
) {
    let platform = platform();
    // 1. The grid.
    let table = Rect::from_min_size(top_left, Vec2::new(width, grid_height(rows.len())));
    draw_grid(ui, d, table, rows, state, platform);
    // 2. The row under it: a rule, then the word, the box and the two buttons, 8 px apart.
    let row_top = table.max.y + ROW_GAP;
    ui.painter().rect_filled(
        Rect::from_min_size(Pos2::new(top_left.x, row_top), Vec2::new(width, ROW_RULE)),
        0.0,
        d.separator,
    );
    let controls_top = row_top + ROW_RULE + ROW_PAD_TOP;
    let centre = controls_top + ROW_CONTROLS / 2.0;
    let label_font = FontId::new(ROW_FONT, weight_family(400));
    let label_width = width_of(ui, "Hotkey", label_font.clone(), 0.0);
    ui.painter().text(
        Pos2::new(top_left.x, centre + TEXT_NUDGE_Y),
        Align2::LEFT_CENTER,
        "Hotkey",
        label_font,
        d.label,
    );
    let recorder = Rect::from_min_size(
        Pos2::new(
            top_left.x + label_width + ROW_ITEM_GAP,
            centre - FIELD_HEIGHT / 2.0,
        ),
        Vec2::new(RECORDER_WIDTH, FIELD_HEIGHT),
    );
    let shown = recorded_text(state.recorded.as_ref(), platform);
    let response = key_box(
        ui,
        recorder,
        &shown,
        has_selection,
        conflict.is_some(),
        Some("hotkey-recorder"),
    );
    // 3. While the box has the keyboard every key press in it is a chord to record, and nothing else sees it.
    state.recording = response.has_focus();
    if state.recording {
        let presses: Vec<(egui::Key, egui::Modifiers)> = ui.input(|input| {
            input
                .events
                .iter()
                .filter_map(|event| match event {
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => Some((*key, *modifiers)),
                    _ => None,
                })
                .collect()
        });
        if let Some((key, modifiers)) = presses.last() {
            state.recorded = Some(binding_from_press(*key, *modifiers, platform));
        }
        ui.input_mut(|input| input.events.retain(|event| !matches!(event, Event::Key { .. })));
    }
    // 4. Apply stores the recorded chord, Clear stores none.
    let apply_on = apply_enabled(state.recorded.as_ref(), conflict.is_some(), reserved);
    let mut x = recorder.max.x + ROW_ITEM_GAP;
    for (label, id, on) in [
        ("Apply", "hotkey-apply", apply_on),
        ("Clear", "hotkey-clear", has_selection),
    ] {
        let spec = action_spec(label, None, Tone::Default, on, id);
        let button = Rect::from_min_size(
            Pos2::new(x, controls_top),
            Vec2::new(button_auto_width(ui, &spec), ROW_CONTROLS),
        );
        x = button.max.x + ROW_ITEM_GAP;
        if !native_button_at(ui, button, &spec).clicked() {
            continue;
        }
        if id == "hotkey-apply" {
            if let Some(binding) = state.recorded.clone() {
                apply(state, &binding);
            }
        } else {
            apply(state, &HotkeyBinding::new(""));
        }
    }
    // 5. The message: one line of 11 px danger text under the row (empty when the chord is free).
    let message_top = row_top + ROW_RULE + ROW_PAD_TOP + ROW_CONTROLS + ERROR_TOP;
    let area = Rect::from_min_size(
        Pos2::new(top_left.x, message_top),
        Vec2::new(width, ERROR_LINE * message_lines.max(1) as f32),
    );
    let node = ui.interact(area, ui.id().with("hotkey-error"), Sense::hover());
    tag(ui.ctx(), &node, Some("hotkey-error"));
    name(ui.ctx(), &node, message);
    if message.is_empty() {
        return;
    }
    let font = FontId::new(ERROR_FONT, weight_family(400));
    let measure = |text: &str| width_of(ui, text, font.clone(), 0.0);
    for (index, line) in wrap_words(message, width, &measure).iter().enumerate() {
        ui.painter().text(
            Pos2::new(
                top_left.x,
                message_top + (index as f32 + 0.5) * ERROR_LINE + TEXT_NUDGE_Y,
            ),
            Align2::LEFT_CENTER,
            line,
            font.clone(),
            d.danger,
        );
    }
}

/// The grid: the header band, a row per binding of the scope with the command and its key in a chip; a press chooses the command.
fn draw_grid(
    ui: &mut Ui,
    d: &Design,
    table: Rect,
    rows: &[HotkeyDefinition],
    state: &mut HotkeysUi,
    platform: HotkeyPlatform,
) {
    let node = ui.interact(table, ui.id().with("hotkey-commands"), Sense::hover());
    tag(ui.ctx(), &node, Some("hotkey-commands"));
    // 1. The frame: a rule round it with 8 px corners (the rows and the header are clipped to it by painting inside the half pixel).
    ui.painter().rect_stroke(
        table,
        CornerRadius::same(GRID_RADIUS),
        Stroke::new(1.0_f32, d.separator),
        egui::StrokeKind::Inside,
    );
    let inner_left = table.min.x + EDGE;
    let inner_width = table.width() - 2.0 * EDGE;
    // 2. The columns are as wide as their widest cell asks; the rest is shared in that proportion.
    let cell_font = FontId::new(CELL_FONT, weight_family(400));
    let header_font = FontId::new(HEADER_FONT, weight_family(600));
    let first_wanted = rows
        .iter()
        .map(|row| width_of(ui, &humanize(row.command), cell_font.clone(), 0.0))
        .chain(std::iter::once(width_of(ui, "COMMAND", header_font.clone(), 0.3)))
        .fold(0.0_f32, f32::max)
        + 2.0 * CELL_PAD_X;
    let second_wanted = rows
        .iter()
        .map(|row| chord_width(ui, &key_text(&row.binding, platform), KBD_FONT) + 2.0 * KBD_PAD_X)
        .chain(std::iter::once(width_of(ui, "KEY", header_font.clone(), 0.3)))
        .fold(0.0_f32, f32::max)
        + 2.0 * CELL_PAD_X;
    let (first, _) = column_widths(first_wanted, second_wanted, inner_width);
    // 3. The header: a tinted band with its top corners rounded, the names in small capitals, a rule under it.
    let header = Rect::from_min_size(
        Pos2::new(inner_left, table.min.y + EDGE),
        Vec2::new(inner_width, HEADER_HEIGHT),
    );
    ui.painter().rect_filled(
        header,
        CornerRadius {
            nw: GRID_RADIUS,
            ne: GRID_RADIUS,
            sw: 0,
            se: 0,
        },
        d.label_4,
    );
    for (title, x) in [("Command", inner_left), ("Key", inner_left + first)] {
        let mut job = egui::text::LayoutJob::single_section(
            title.to_uppercase(),
            egui::TextFormat {
                font_id: header_font.clone(),
                color: d.label_2,
                extra_letter_spacing: 0.3,
                ..egui::TextFormat::default()
            },
        );
        job.wrap.max_width = f32::INFINITY;
        let galley = ui.painter().layout_job(job);
        let top = header.min.y + (HEADER_HEIGHT - galley.size().y) / 2.0;
        ui.painter()
            .galley(Pos2::new(x + CELL_PAD_X, top), galley, d.label_2);
    }
    ui.painter().hline(
        inner_left..=inner_left + inner_width,
        header.max.y - 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    // 4. The rows: the hover tint, the chosen command's rows in the selection colour, a rule under each but the last.
    let last = rows.len().saturating_sub(1);
    let mut y = header.max.y;
    for (index, row) in rows.iter().enumerate() {
        let band = Rect::from_min_size(Pos2::new(inner_left, y), Vec2::new(inner_width, ROW_HEIGHT));
        let response = ui.interact(band, ui.id().with(("hotkey-row", index)), Sense::click());
        gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::ListBoxOption);
        let chosen = state.selected == Some(row.command);
        if chosen {
            ui.painter().rect_filled(band, 0.0, d.selection);
        } else if response.hovered() {
            ui.painter().rect_filled(band, 0.0, d.control_hover);
        }
        let ink = if chosen { d.on_accent } else { d.label };
        let text_y = band.min.y + CELL_TOP + CELL_BOX / 2.0 + TEXT_NUDGE_Y;
        ui.painter().text(
            Pos2::new(band.min.x + CELL_PAD_X, text_y),
            Align2::LEFT_CENTER,
            humanize(row.command),
            cell_font.clone(),
            ink,
        );
        // The chip keeps its own colours inside a chosen row.
        let key = key_text(&row.binding, platform);
        let chip_width = chord_width(ui, &key, KBD_FONT) + 2.0 * KBD_PAD_X;
        let chip = Rect::from_min_size(
            Pos2::new(band.min.x + first + CELL_PAD_X, band.min.y + CELL_TOP),
            Vec2::new(chip_width, CELL_BOX),
        );
        ui.painter()
            .rect_filled(chip, CornerRadius::same(KBD_RADIUS), d.label_4);
        // The key's modifiers are icons (Inter has no ⌥), the rest is text, both in the chip's ink.
        paint_chord(
            ui,
            chip.min.x + KBD_PAD_X,
            chip.center().y,
            &key,
            KBD_FONT,
            d.label_2,
            TEXT_NUDGE_Y,
        );
        if index != last {
            ui.painter().hline(
                band.min.x..=band.max.x,
                band.max.y - 0.5,
                Stroke::new(1.0_f32, d.separator),
            );
        }
        tag(ui.ctx(), &response, Some(&format!("hotkey-row-{index}")));
        name(ui.ctx(), &response, &format!("{} {}", humanize(row.command), key));
        if response.clicked() {
            choose_command(state, row.command);
        }
        y = band.max.y;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_hotkeys_model::{default_hotkeys, default_hotkeys_mac};
    use HotkeyCommand as C;
    use HotkeyPlatform::{Mac, Other};
    use HotkeyScope::{Browse, Commit, FileViewer, RevisionGrid};

    fn chord(key: &str) -> HotkeyBinding {
        HotkeyBinding::new(key)
    }

    fn selected(scope: HotkeyScope, command: C) -> HotkeysUi {
        HotkeysUi {
            scope,
            selected: Some(command),
            keymap: default_hotkeys_mac().to_vec(),
            ..HotkeysUi::default()
        }
    }

    // custom-pages.tsx `scopes`: "[...new Set(keymap.map((definition) => definition.scope))]".
    #[test]
    fn the_scopes_are_listed_in_the_order_the_keymap_first_names_them() {
        assert_eq!(
            scopes_of(default_hotkeys_mac()),
            vec![Browse, RevisionGrid, Commit, FileViewer]
        );
        assert_eq!(
            scopes_of(default_hotkeys()),
            vec![Browse, RevisionGrid, Commit, FileViewer]
        );
        // A scope that only an override names comes after the ones before it.
        let mut keymap = vec![HotkeyDefinition {
            scope: Commit,
            command: C::CommitCurrent,
            binding: chord("Enter"),
        }];
        keymap.push(HotkeyDefinition {
            scope: Browse,
            command: C::Refresh,
            binding: chord("F5"),
        });
        assert_eq!(scopes_of(&keymap), vec![Commit, Browse]);
    }

    // settings-pages.test.ts: "macOS adds a second row for ⌘R" — a command with two keys has two rows, in keymap order.
    #[test]
    fn a_command_with_two_keys_has_a_row_for_each_and_the_rows_keep_keymap_order() {
        let rows = rows_of(default_hotkeys_mac(), Browse);
        let refresh: Vec<&str> = rows
            .iter()
            .filter(|r| r.command == C::Refresh)
            .map(|r| r.binding.key.as_str())
            .collect();
        assert_eq!(refresh, vec!["R", "F5"]);
        assert_eq!(rows.len(), 27);
        assert_eq!(rows_of(default_hotkeys_mac(), RevisionGrid).len(), 3);
        assert_eq!(rows_of(default_hotkeys_mac(), Commit).len(), 2);
        assert_eq!(rows_of(default_hotkeys_mac(), FileViewer).len(), 2);
    }

    // custom-pages.tsx `humanize`: `command.replace(/([A-Z])/g, " $1").replace(/^./, (letter) => letter.toUpperCase())`.
    #[test]
    fn a_command_is_written_with_a_space_before_each_capital() {
        assert_eq!(humanize(C::Pull), "Pull");
        assert_eq!(humanize(C::PopStash), "Pop Stash");
        assert_eq!(humanize(C::GoToCurrentRevision), "Go To Current Revision");
        assert_eq!(humanize(C::OpenSettings), "Open Settings");
    }

    // custom-pages.tsx `sameBinding`.
    #[test]
    fn two_chords_are_the_same_when_key_and_modifiers_agree_whatever_the_key_s_case() {
        assert!(same_binding(&chord("f5"), &chord("F5")));
        assert!(same_binding(
            &chord("j").with_mod().with_shift(),
            &chord("J").with_mod().with_shift().in_text_fields()
        ));
        // Each modifier alone makes another chord.
        assert!(!same_binding(&chord("J").with_mod(), &chord("J")));
        assert!(!same_binding(&chord("J").with_shift(), &chord("J")));
        assert!(!same_binding(&chord("J").with_alt(), &chord("J")));
        assert!(!same_binding(
            &chord("J").with_mod().with_alt(),
            &chord("J").with_mod().with_alt().with_shift()
        ));
        assert!(!same_binding(&chord("J"), &chord("K")));
    }

    // settings-pages.test.ts "a key already used in the scope is flagged as a conflict and cannot be applied": Pull's key on Refresh.
    #[test]
    fn a_chord_another_command_of_the_scope_uses_is_a_conflict() {
        let pull = chord("ArrowDown").with_mod().with_alt();
        let found = find_conflict(default_hotkeys_mac(), Browse, Some(C::Refresh), &pull).unwrap();
        assert_eq!(found.command, C::Pull);
        // The command itself never clashes with its own key.
        assert!(find_conflict(default_hotkeys_mac(), Browse, Some(C::Pull), &pull).is_none());
        // A free chord clashes with nothing.
        let free = chord("J").with_mod().with_shift().with_alt();
        assert!(find_conflict(default_hotkeys_mac(), Browse, Some(C::Refresh), &free).is_none());
    }

    // custom-pages.tsx `findConflict`: "Browse is active underneath every other scope, so its bindings clash with them too" — for the
    // grid's keys and the browse keys, and for no other pair.
    #[test]
    fn browse_and_the_revision_grid_clash_with_each_other_and_no_other_scopes_do() {
        let fetch = chord("F").with_mod().with_shift();
        let cherry = chord("C").with_mod().with_shift();
        let amend = chord("Enter").with_mod().with_shift().in_text_fields();
        // A grid key equal to a Browse key.
        assert_eq!(
            find_conflict(default_hotkeys_mac(), RevisionGrid, Some(C::CherryPick), &fetch)
                .map(|d| d.command),
            Some(C::Fetch)
        );
        // A Browse key equal to a grid key.
        assert_eq!(
            find_conflict(default_hotkeys_mac(), Browse, Some(C::Fetch), &cherry).map(|d| d.command),
            Some(C::CherryPick)
        );
        // The Commit and FileViewer scopes are live in their own place: Browse keys do not clash with them.
        assert!(find_conflict(default_hotkeys_mac(), Commit, Some(C::CommitCurrent), &fetch).is_none());
        assert!(find_conflict(default_hotkeys_mac(), FileViewer, Some(C::NextHunk), &fetch).is_none());
        // Inside the Commit scope the amend key is Commit's own.
        assert!(find_conflict(default_hotkeys_mac(), Commit, Some(C::CommitCurrent), &amend).is_some());
        assert!(find_conflict(default_hotkeys_mac(), Commit, Some(C::AmendCommit), &amend).is_none());
    }

    // custom-pages.tsx `bindingFromEvent`: `mod` is ⌘ on a Mac and Ctrl elsewhere; Shift and Alt as they are.
    #[test]
    fn a_key_press_becomes_a_chord_with_the_platforms_mod_key() {
        let cmd = egui::Modifiers {
            command: true,
            mac_cmd: true,
            shift: true,
            alt: true,
            ..Default::default()
        };
        let mac = binding_from_press(egui::Key::J, cmd, Mac);
        assert_eq!(
            (mac.key.as_str(), mac.mod_key, mac.shift, mac.alt),
            ("J", true, true, true)
        );
        // Ctrl alone is not the mod key on a Mac.
        let ctrl = egui::Modifiers {
            ctrl: true,
            ..Default::default()
        };
        assert!(!binding_from_press(egui::Key::J, ctrl, Mac).mod_key);
        // Elsewhere Ctrl is.
        let other_ctrl = egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        };
        assert!(binding_from_press(egui::Key::J, other_ctrl, Other).mod_key);
        // Arrows and punctuation are named as the keymap writes them.
        let alt = egui::Modifiers {
            alt: true,
            ..Default::default()
        };
        assert_eq!(
            binding_from_press(egui::Key::ArrowDown, alt, Mac).key,
            "ArrowDown"
        );
        assert_eq!(binding_from_press(egui::Key::Comma, cmd, Mac).key, ",");
    }

    // custom-pages.tsx `recordedText` / `formatBinding`: "None" for no chord and for a key-less one.
    #[test]
    fn a_missing_or_key_less_chord_reads_none_and_a_chord_reads_as_the_platform_writes_it() {
        assert_eq!(recorded_text(None, Mac), "None");
        assert_eq!(key_text(&chord(""), Mac), "None");
        assert_eq!(key_text(&chord(""), Other), "None");
        let chord_j = chord("J").with_mod().with_shift().with_alt();
        assert_eq!(key_text(&chord_j, Mac), "⌥⇧⌘J");
        assert_eq!(key_text(&chord_j, Other), "Ctrl+Alt+Shift+J");
        assert_eq!(recorded_text(Some(&chord_j), Mac), "⌥⇧⌘J");
    }

    // custom-pages.tsx `conflictText`.
    #[test]
    fn the_message_names_the_command_that_has_the_key_or_says_macos_keeps_it() {
        let pull = HotkeyDefinition {
            scope: Browse,
            command: C::Pull,
            binding: chord("ArrowDown").with_mod().with_alt(),
        };
        assert_eq!(conflict_text(Some(&pull), false), "Already used by Pull.");
        // A conflict wins over the reserved note.
        assert_eq!(conflict_text(Some(&pull), true), "Already used by Pull.");
        assert_eq!(
            conflict_text(None, true),
            "macOS uses this shortcut for text editing or the system; pick another one."
        );
        assert_eq!(conflict_text(None, false), "");
    }

    // custom-pages.tsx `reserved`: "recorded !== undefined && IS_MAC && isReservedMacBinding(recorded)".
    #[test]
    fn only_a_mac_keeps_chords_for_itself() {
        let copy = chord("C").with_mod();
        assert!(is_reserved(Some(&copy), Mac));
        assert!(!is_reserved(Some(&copy), Other));
        assert!(!is_reserved(None, Mac));
        assert!(!is_reserved(
            Some(&chord("J").with_mod().with_shift().with_alt()),
            Mac
        ));
    }

    // custom-pages.tsx Apply: `disabled={anyOf(recorded === undefined, conflict !== undefined, reserved, busy)}`.
    #[test]
    fn apply_needs_a_recorded_chord_that_is_free_and_not_kept_by_macos() {
        let some = chord("J");
        assert!(apply_enabled(Some(&some), false, false));
        assert!(!apply_enabled(None, false, false));
        assert!(!apply_enabled(Some(&some), true, false));
        assert!(!apply_enabled(Some(&some), false, true));
    }

    // The wire form of the command (`features/core/hotkeys`): the flags that are off are left out; a cleared command has the key only.
    #[test]
    fn the_command_carries_the_scope_the_command_and_the_chord_with_only_the_flags_that_are_on() {
        assert_eq!(
            set_binding_params(Browse, C::Refresh, &chord("J").with_mod().with_shift().with_alt()),
            json!({"scope":"Browse","command":"refresh","binding":{"key":"J","mod":true,"shift":true,"alt":true}})
        );
        assert_eq!(
            set_binding_params(RevisionGrid, C::CherryPick, &chord("")),
            json!({"scope":"RevisionGrid","command":"cherryPick","binding":{"key":""}})
        );
    }

    // custom-pages.tsx `apply`: "if (current === undefined) return" — Apply and Clear do nothing without a selected command; with one
    // they store the chord for it and forget the recorded chord.
    #[test]
    fn apply_and_clear_store_for_the_selected_command_and_do_nothing_without_one() {
        let mut none = HotkeysUi {
            recorded: Some(chord("J")),
            keymap: default_hotkeys_mac().to_vec(),
            ..HotkeysUi::default()
        };
        apply(&mut none, &chord("J"));
        assert!(none.asks.is_empty());
        assert_eq!(none.recorded, Some(chord("J")));
        let mut state = selected(Browse, C::Refresh);
        state.recorded = Some(chord("J").with_mod());
        apply(&mut state, &chord("J").with_mod());
        assert_eq!(
            state.asks,
            vec![Intent::run(
                "hotkeys.setBinding",
                json!({"scope":"Browse","command":"refresh","binding":{"key":"J","mod":true}})
            )]
        );
        assert_eq!(state.recorded, None);
        // Clear is Apply with a chord that has no key.
        let mut cleared = selected(Browse, C::Pull);
        apply(&mut cleared, &chord(""));
        assert_eq!(
            cleared.asks,
            vec![Intent::run(
                "hotkeys.setBinding",
                json!({"scope":"Browse","command":"pull","binding":{"key":""}})
            )]
        );
    }

    // A command of another scope cannot be stored under the shown one: the selection belongs to the scope that was chosen.
    #[test]
    fn a_command_that_is_not_in_the_shown_scope_is_not_stored() {
        let mut state = selected(Commit, C::Refresh);
        apply(&mut state, &chord("J"));
        assert!(state.asks.is_empty());
    }

    // custom-pages.tsx `chooseScope` / `chooseCommand`.
    #[test]
    fn choosing_a_scope_clears_the_selection_and_choosing_a_command_drops_the_recorded_chord() {
        let mut state = selected(Browse, C::Pull);
        state.recorded = Some(chord("J"));
        choose_scope(&mut state, Commit);
        assert_eq!((state.scope, state.selected), (Commit, None));
        // The chord recorded before stays (the original does not clear it).
        assert_eq!(state.recorded, Some(chord("J")));
        choose_command(&mut state, C::CommitCurrent);
        assert_eq!(state.selected, Some(C::CommitCurrent));
        assert_eq!(state.recorded, None);
    }

    #[test]
    fn reset_asks_the_core_to_drop_every_override() {
        let mut state = HotkeysUi::default();
        reset_all(&mut state);
        assert_eq!(state.asks, vec![Intent::run("hotkeys.reset", Value::Null)]);
    }

    // Measured in Chromium: 27 rows make a grid 723.47 high and a page 786.47 deep; with a message under the box, 17 + 14.85 more.
    #[test]
    fn the_page_is_as_deep_as_chromium_measured_it() {
        assert!((grid_height(27) - 723.5).abs() < 0.1, "{}", grid_height(27));
        assert!(
            (content_height(27, 0) - 786.5).abs() < 0.1,
            "{}",
            content_height(27, 0)
        );
        assert!(
            (content_height(27, 1) - 818.3).abs() < 0.2,
            "{}",
            content_height(27, 1)
        );
    }

    // An auto table: the widest cells ask for 146 and 57 px, the table is 397 wide: the 285.19 / 111.81 Chromium measured are that share.
    #[test]
    fn the_columns_share_the_width_in_proportion_to_what_their_widest_cells_ask() {
        let (first, second) = column_widths(146.0, 57.0, 397.0);
        assert!((first - 285.5).abs() < 1.0, "{first}");
        assert!((first + second - 397.0).abs() < 0.001);
        assert_eq!(column_widths(0.0, 0.0, 100.0), (100.0, 0.0));
    }
}
