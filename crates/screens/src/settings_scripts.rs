//! The Scripts page of the Settings dialog (`settings/custom-pages.tsx` `ScriptsPage`): a list of the person's scripts on the left with
//! Add, Delete and Run under it, and the selected script's fields on the right (Name, Command, Arguments with the tokens hint, Event and
//! three check boxes).
//!
//! The page does not use the dialog's draft: like the original every change goes to the core at once (`updateScript`, `addScript`,
//! `removeScript`), so Cancel does not take it back. The rules of the page are plain functions so they are unit tests; the drawing follows
//! the original's markup measured in headless Chromium (`.scripts-page`, `.two-pane`, `.ui-list`, `.inline-row`, `.ui-form-row`, mac skin).

use egui::{Align2, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use gx_feature_scripts::ScriptsState;
use gx_scripts_model::{ScriptDefinition, ScriptEvent};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice_in, select_box, text_box_hinted, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{button_auto_width, native_button_at, Tone, TEXT_NUDGE_Y};
use gx_ui_kit::widgets::popover_menu::{self, Entry, Lead, Row};
use serde_json::{json, Value};

use crate::settings_pages::{wrap_words, BODY_WIDTH};
use crate::submodules_dialog::action_spec;
use crate::Intent;

/// What the page keeps between frames.
#[derive(Clone, Debug, Default)]
pub struct ScriptsUi {
    /// The script being edited (`selected`): its id.
    pub selected: Option<String>,
    /// The scripts the core holds; the dialog sets them every frame before it draws the page.
    pub scripts: Vec<ScriptDefinition>,
    /// The open folder, where Run runs a script (`session.workingDir`); `None` when the dialog has no repository.
    pub working_dir: Option<String>,
    /// What the page asked of the core this frame; the dialog takes it after drawing.
    pub asks: Vec<Intent>,
    /// The words under the form (`error`), empty when there is nothing to say.
    pub error: String,
    /// The text of the three boxes of the selected script, as the person has them (a box that has the keyboard keeps its own text).
    pub name: String,
    pub command: String,
    pub arguments: String,
    /// The script the three boxes belong to.
    pub boxes_of: Option<String>,
    /// The box that had the keyboard when the page was last drawn (its test id): it shows the person's own text, not the core's.
    pub typing: Option<&'static str>,
    /// The ids the list held when Add was pressed: the first id that is not among them is the new script, which becomes the selected one.
    pub adding: Option<Vec<String>>,
    /// Where the Event select is while its list is open.
    pub open_event: Option<Rect>,
    /// Delete was pressed: the id and the name of the script the question is about (the toolbar's confirmation sheet asks it).
    pub ask_delete: Option<(String, String)>,
}

/// One change of the selected script (the `patch` of the original).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScriptChange {
    Name(String),
    Command(String),
    Arguments(String),
    /// `None` is "(manual)".
    Event(Option<ScriptEvent>),
    Enabled(bool),
    AskConfirmation(bool),
    RunInBackground(bool),
}

/// The words the core answers a script without a name or a command with (`scripts.invalid`).
pub const INVALID: &str = "A script needs a name and a command";

/// The fields of a script `add` presses (`New script`, `echo`, confirm first, in the foreground).
pub fn add_params() -> Value {
    json!({
        "name": "New script",
        "command": "echo",
        "arguments": "",
        "enabled": true,
        "askConfirmation": true,
        "runInBackground": false,
    })
}

/// The choices of the Event select: "(manual)" (no event) and then every event in the original's order.
pub fn event_choices() -> Vec<(String, String)> {
    std::iter::once((String::new(), "(manual)".to_owned()))
        .chain(
            ScriptEvent::ALL
                .iter()
                .map(|event| (event.as_str().to_owned(), event.as_str().to_owned())),
        )
        .collect()
}

/// What the Event select shows for `event`.
pub fn event_label(event: Option<ScriptEvent>) -> &'static str {
    event.map_or("(manual)", ScriptEvent::as_str)
}

/// The script the page edits once the list is `ids` (`setSelected((current) => list.some(...) ? current : list[0]?.id)`): the one that
/// was selected when it is still there, the first otherwise.
pub fn kept_selection(ids: &[String], selected: Option<&str>) -> Option<String> {
    match selected {
        Some(id) if ids.iter().any(|known| known == id) => Some(id.to_owned()),
        _ => ids.first().cloned(),
    }
}

/// The script that was added: the first id of `now` that `before` did not hold.
pub fn added_script(before: &[String], now: &[String]) -> Option<String> {
    now.iter().find(|id| !before.contains(id)).cloned()
}

/// Whether the core would refuse `change` of `script`: a script keeps a name and a command (`scripts.invalid`).
pub fn refused(script: &ScriptDefinition, change: &ScriptChange) -> bool {
    match change {
        ScriptChange::Name(text) => text.is_empty(),
        ScriptChange::Command(text) => text.is_empty(),
        _ => script.name.is_empty() || script.command.is_empty(),
    }
}

/// The params of `scripts.update` for `change` of the script `id`.
pub fn update_params(id: &str, change: &ScriptChange) -> Value {
    let mut params = json!({ "id": id });
    match change {
        ScriptChange::Name(text) => params["name"] = json!(text),
        ScriptChange::Command(text) => params["command"] = json!(text),
        ScriptChange::Arguments(text) => params["arguments"] = json!(text),
        // "(manual)" sends `null`: the script has no event any more.
        ScriptChange::Event(event) => params["event"] = event.map_or(Value::Null, |e| json!(e.as_str())),
        ScriptChange::Enabled(on) => params["enabled"] = json!(on),
        ScriptChange::AskConfirmation(on) => params["askConfirmation"] = json!(on),
        ScriptChange::RunInBackground(on) => params["runInBackground"] = json!(on),
    }
    params
}

/// The params of `scripts.run`: the token context a run from the settings has (`workingDir` and the folder's name).
pub fn run_params(id: &str, working_dir: &str) -> Value {
    let repo_name = std::path::Path::new(working_dir)
        .file_name()
        .map(|part| part.to_string_lossy().into_owned())
        .unwrap_or_default();
    json!({ "id": id, "context": { "workingDir": working_dir, "repoName": repo_name } })
}

/// The question that Delete asks, and what it says will happen (`ui.dialogs.confirm`).
pub fn delete_words(script_name: &str) -> (String, String) {
    (
        format!("Delete script \"{script_name}\"?"),
        "The script is removed from your list of scripts. This cannot be undone.".to_owned(),
    )
}

/// The text a box shows: the person's own while it has the keyboard, the core's otherwise.
pub fn box_text(has_keyboard: bool, typed: &str, held: &str) -> String {
    if has_keyboard {
        typed.to_owned()
    } else {
        held.to_owned()
    }
}

/// Takes the core's scripts and the open folder into the page: the selection stays on a script that is still there, a script that was
/// just added is selected, and the boxes are loaded again when another script is selected.
pub fn sync(state: &mut ScriptsUi, scripts: Vec<ScriptDefinition>, working_dir: Option<String>) {
    state.scripts = scripts;
    state.working_dir = working_dir;
    let ids: Vec<String> = state.scripts.iter().map(|s| s.id.clone()).collect();
    // 1. A script that appeared since Add was pressed is the one to edit.
    if let Some(before) = state.adding.clone() {
        if let Some(added) = added_script(&before, &ids) {
            state.selected = Some(added);
            state.adding = None;
        }
    }
    // 2. The selection stays on a script that exists (the first one otherwise).
    state.selected = kept_selection(&ids, state.selected.as_deref());
    // 3. Another script: its boxes start from what the core holds, and an old message no longer applies.
    if state.boxes_of != state.selected {
        let current = selected_script(state).cloned();
        state.name = current.as_ref().map(|s| s.name.clone()).unwrap_or_default();
        state.command = current.as_ref().map(|s| s.command.clone()).unwrap_or_default();
        state.arguments = current.as_ref().map(|s| s.arguments.clone()).unwrap_or_default();
        state.boxes_of = state.selected.clone();
        state.error.clear();
    }
}

/// The script being edited.
pub fn selected_script(state: &ScriptsUi) -> Option<&ScriptDefinition> {
    let id = state.selected.as_deref()?;
    state.scripts.iter().find(|script| script.id == id)
}

/// The scripts the core holds, for [`sync`].
pub fn scripts_of(view: &gx_kernel::ReadView<'_>) -> Vec<ScriptDefinition> {
    view.slice::<ScriptsState>()
        .map(|state| state.scripts().to_vec())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------------------------------------------
// geometry (headless Chromium on the original's markup, mac skin; positions are relative to the page's top left)
// ---------------------------------------------------------------------------------------------------------------------------------

/// `.scripts-page { padding: 8px; gap: 4px }`.
const PAD: f32 = 8.0;
const PAGE_GAP: f32 = 4.0;
/// `.two-pane-left { width: 300px }` and the 10 px between the panes.
const LEFT_WIDTH: f32 = 300.0;
const PANE_GAP: f32 = 10.0;
/// The message under the panes: `.field-error { margin: 3px 0 0; font-size: 11px }`, a line 14.85 high.
const ERROR_MARGIN_TOP: f32 = 3.0;
const ERROR_FONT: f32 = 11.0;
const ERROR_LINE: f32 = 14.85;
/// A list row: 30 high, 10 px of padding, 12.5 px text.
const ITEM_HEIGHT: f32 = 30.0;
const ITEM_PAD: f32 = 10.0;
const ITEM_FONT: f32 = 12.5;
const ITEM_RADIUS: u8 = 6;
const LIST_RADIUS: u8 = 8;
/// The button row under the list: 4 px of margin, a rule, 8 px of padding, 32 px buttons 8 px apart.
const BUTTON_HEIGHT: f32 = 32.0;
const BUTTON_GAP: f32 = 8.0;
const ROW_MARGIN: f32 = 4.0;
const ROW_PAD_TOP: f32 = 8.0;
/// The right column: label column 32 % wide and 10 px to the box; rows 24 high with 3 px of margin; 10 px between the children.
const LABEL_SHARE: f32 = 0.32;
const FORM_GAP: f32 = 10.0;
const FORM_MARGIN: f32 = 3.0;
const RIGHT_GAP: f32 = 10.0;
const CHECK_ROW: f32 = 17.55;
const CHECK_BOX: f32 = 15.0;
const LABEL_FONT: f32 = 12.0;
/// The hint under the Arguments box: 6 px under it, 11 px text in lines of 14.85.
const HINT_GAP: f32 = 6.0;
const HINT_FONT: f32 = 11.0;
const HINT_LINE: f32 = 14.85;
/// A select keeps 290 px at most (`.settings-page .ui-form-field > select.ui-select:first-child`).
const SELECT_MAX: f32 = 290.0;

/// The words under the Arguments box.
pub const ARGUMENTS_HINT: &str = "Tokens: {sHash} {cBranch} {cRemote} {sBranch} {WorkingDir} …";

/// The width of the right column.
const RIGHT_WIDTH: f32 = BODY_WIDTH - 2.0 * PAD - LEFT_WIDTH - PANE_GAP;

/// How tall the two panes are on a page `page_height` tall, with `message_lines` lines of message under them.
pub fn panes_height(page_height: f32, message_lines: usize) -> f32 {
    let message = ERROR_MARGIN_TOP + ERROR_LINE * message_lines as f32;
    page_height - 2.0 * PAD - message - PAGE_GAP
}

/// How tall the list is in panes `panes` tall: what the button row leaves (its gap, margin and the row).
pub fn list_height(panes: f32) -> f32 {
    panes - (PAGE_GAP + ROW_MARGIN + button_row_height() + ROW_MARGIN)
}

/// The button row: a rule, the padding and the buttons.
fn button_row_height() -> f32 {
    1.0 + ROW_PAD_TOP + BUTTON_HEIGHT
}

/// The height of the Arguments row for a hint of `hint_lines` lines: the box, 6 px, the hint.
pub fn arguments_row_height(hint_lines: usize) -> f32 {
    FIELD_HEIGHT + HINT_GAP + HINT_LINE * hint_lines as f32
}

/// The test ids of the page: `scripts-page`, `scripts-list`, `scripts-item-<n>`, `script-add`, `script-delete`, `script-run`,
/// `script-name`, `script-command`, `script-arguments`, `script-event` (and `script-event-option` for its rows), `script-enabled`,
/// `script-confirm`, `script-background` and `script-error`.
pub fn draw(ui: &mut Ui, page: Rect, state: &mut ScriptsUi, d: &Design) {
    let node = ui.interact(page, ui.id().with("scripts-page"), Sense::hover());
    tag(ui.ctx(), &node, Some("scripts-page"));
    let origin = page.min;
    // 1. The message under the panes decides how tall the panes are.
    let message_lines = usize::from(!state.error.is_empty());
    let panes = Rect::from_min_size(
        Pos2::new(origin.x + PAD, origin.y + PAD),
        Vec2::new(BODY_WIDTH - 2.0 * PAD, panes_height(page.height(), message_lines)),
    );
    draw_left(
        ui,
        Rect::from_min_size(panes.min, Vec2::new(LEFT_WIDTH, panes.height())),
        state,
        d,
    );
    let right = Pos2::new(panes.min.x + LEFT_WIDTH + PANE_GAP, panes.min.y);
    draw_right(ui, right, state, d);
    // 2. The message.
    if message_lines > 0 {
        let top = panes.max.y + PAGE_GAP + ERROR_MARGIN_TOP;
        let line = Rect::from_min_size(Pos2::new(panes.min.x, top), Vec2::new(panes.width(), ERROR_LINE));
        let response = ui.interact(line, ui.id().with("script-error"), Sense::hover());
        tag(ui.ctx(), &response, Some("script-error"));
        name(ui.ctx(), &response, &state.error);
        ui.painter().text(
            Pos2::new(line.min.x, line.center().y + TEXT_NUDGE_Y),
            Align2::LEFT_CENTER,
            &state.error,
            FontId::new(ERROR_FONT, weight_family(400)),
            d.danger,
        );
    }
}

/// The list and the three buttons under it.
fn draw_left(ui: &mut Ui, column: Rect, state: &mut ScriptsUi, d: &Design) {
    let list = Rect::from_min_size(
        column.min,
        Vec2::new(column.width(), list_height(column.height())),
    );
    draw_list(ui, list, state, d);
    // 1. The rule above the buttons, 8 px under the list (the gap and the row's margin).
    let row_top = list.max.y + PAGE_GAP + ROW_MARGIN;
    ui.painter().rect_filled(
        Rect::from_min_size(Pos2::new(column.min.x, row_top), Vec2::new(column.width(), 1.0)),
        0.0,
        d.separator,
    );
    // 2. Add always works; Delete and Run need a script.
    let has_script = selected_script(state).is_some();
    let specs = [
        ("Add", "script-add", true),
        ("Delete", "script-delete", has_script),
        ("Run", "script-run", has_script),
    ];
    let mut x = column.min.x;
    for (label, id, enabled) in specs {
        let width = button_auto_width(ui, &action_spec(label, None, Tone::Default, enabled, id));
        let rect = Rect::from_min_size(
            Pos2::new(x, row_top + 1.0 + ROW_PAD_TOP),
            Vec2::new(width, BUTTON_HEIGHT),
        );
        x += width + BUTTON_GAP;
        let spec = gx_ui_kit::widgets::native::NativeButton {
            width: Some(width),
            ..action_spec(label, None, Tone::Default, enabled, id)
        };
        if !native_button_at(ui, rect, &spec).clicked() {
            continue;
        }
        press(state, id);
    }
}

/// What a press of Add, Delete or Run does.
fn press(state: &mut ScriptsUi, id: &str) {
    match id {
        // Add: a script with the starter fields; it becomes the selected one when the core lists it.
        "script-add" => {
            state.error.clear();
            state.adding = Some(state.scripts.iter().map(|s| s.id.clone()).collect());
            state.asks.push(Intent::run("scripts.add", add_params()));
        }
        // Delete: the question is asked first; the sheet's yes sends the removal.
        "script-delete" => {
            if let Some(script) = selected_script(state) {
                state.ask_delete = Some((script.id.clone(), script.name.clone()));
            }
        }
        // Run: the script runs in the open folder.
        "script-run" => {
            if let (Some(script), Some(dir)) = (selected_script(state), state.working_dir.clone()) {
                state
                    .asks
                    .push(Intent::run("scripts.run", run_params(&script.id, &dir)));
            }
        }
        _ => {}
    }
}

/// The list: a bordered box with a row for each script (its name, then its event in the second label colour); the selected row in the
/// selection tint. An empty list says so.
fn draw_list(ui: &mut Ui, list: Rect, state: &mut ScriptsUi, d: &Design) {
    ui.painter()
        .rect_filled(list, CornerRadius::same(LIST_RADIUS), d.content);
    ui.painter().rect_stroke(
        list,
        CornerRadius::same(LIST_RADIUS),
        Stroke::new(1.0_f32, d.separator),
        egui::StrokeKind::Inside,
    );
    let frame = ui.interact(list, ui.id().with("scripts-list"), Sense::hover());
    tag(ui.ctx(), &frame, Some("scripts-list"));
    let inner = list.shrink(1.0);
    if state.scripts.is_empty() {
        // The empty message sits in the list's top left corner.
        ui.painter().text(
            Pos2::new(inner.min.x, inner.min.y + 7.5 + TEXT_NUDGE_Y),
            Align2::LEFT_CENTER,
            "No scripts.",
            FontId::new(ITEM_FONT, weight_family(400)),
            d.label_2,
        );
        return;
    }
    let font = FontId::new(ITEM_FONT, weight_family(400));
    let mut picked = None;
    for (index, script) in state.scripts.iter().enumerate() {
        let rect = Rect::from_min_size(
            Pos2::new(inner.min.x, inner.min.y + index as f32 * ITEM_HEIGHT),
            Vec2::new(inner.width(), ITEM_HEIGHT),
        );
        // A row below the list's bottom edge is not drawn (the list does not scroll here).
        if rect.max.y > inner.max.y {
            break;
        }
        let response = ui.interact(rect, ui.id().with(("scripts-item", index)), Sense::click());
        gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::ListBoxOption);
        let chosen = state.selected.as_deref() == Some(script.id.as_str());
        let fill = if chosen {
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
        // The name, a space and the event, which the manual scripts leave out.
        let center = rect.center().y + TEXT_NUDGE_Y;
        let words = ui
            .painter()
            .layout_no_wrap(format!("{} ", script.name), font.clone(), d.label);
        ui.painter().text(
            Pos2::new(rect.min.x + ITEM_PAD, center),
            Align2::LEFT_CENTER,
            format!("{} ", script.name),
            font.clone(),
            d.label,
        );
        let event = script.event.map(ScriptEvent::as_str).unwrap_or_default();
        ui.painter().text(
            Pos2::new(rect.min.x + ITEM_PAD + words.size().x, center),
            Align2::LEFT_CENTER,
            event,
            font.clone(),
            d.label_2,
        );
        tag(ui.ctx(), &response, Some(&format!("scripts-item-{index}")));
        name(ui.ctx(), &response, format!("{} {event}", script.name).trim_end());
        if response.clicked() {
            picked = Some(script.id.clone());
        }
    }
    if picked.is_some() {
        state.selected = picked;
    }
}

/// The selected script's fields. With no script the boxes show nothing and are off.
fn draw_right(ui: &mut Ui, top_left: Pos2, state: &mut ScriptsUi, d: &Design) {
    let current = selected_script(state).cloned();
    let enabled = current.is_some();
    let mut change: Option<ScriptChange> = None;
    let mut y = top_left.y;
    let label_column = RIGHT_WIDTH * LABEL_SHARE;
    // 1. Name and Command: a box that had the keyboard last frame keeps what the person typed; any other takes what the core holds, so a
    //    text the core refused does not come back when the box is pressed again.
    let typing = state.typing;
    let mut keyboard: Option<&'static str> = None;
    let held_name = current.as_ref().map(|s| s.name.clone()).unwrap_or_default();
    let held_command = current.as_ref().map(|s| s.command.clone()).unwrap_or_default();
    let held_arguments = current.as_ref().map(|s| s.arguments.clone()).unwrap_or_default();
    state.name = box_text(typing == Some("script-name"), &state.name, &held_name);
    state.command = box_text(typing == Some("script-command"), &state.command, &held_command);
    state.arguments = box_text(
        typing == Some("script-arguments"),
        &state.arguments,
        &held_arguments,
    );
    y += FORM_MARGIN;
    let shown = state.name.clone();
    let edit = text_row(
        ui,
        Pos2::new(top_left.x, y),
        "Name",
        "script-name",
        &shown,
        enabled,
        label_column,
        d,
    );
    if edit.focused {
        keyboard = Some("script-name");
    }
    if let Some(text) = edit.edited {
        state.name = text.clone();
        change = Some(ScriptChange::Name(text));
    }
    y += FIELD_HEIGHT + FORM_MARGIN + RIGHT_GAP + FORM_MARGIN;
    let shown = state.command.clone();
    let edit = text_row(
        ui,
        Pos2::new(top_left.x, y),
        "Command",
        "script-command",
        &shown,
        enabled,
        label_column,
        d,
    );
    if edit.focused {
        keyboard = Some("script-command");
    }
    if let Some(text) = edit.edited {
        state.command = text.clone();
        change = Some(ScriptChange::Command(text));
    }
    y += FIELD_HEIGHT + FORM_MARGIN + RIGHT_GAP + FORM_MARGIN;
    // 2. Arguments, with the tokens under the box (the row is as tall as the box and the hint).
    let box_width = RIGHT_WIDTH - label_column - FORM_GAP;
    let hint_font = FontId::new(HINT_FONT, weight_family(400));
    let measure = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), hint_font.clone(), d.label_2)
            .size()
            .x
    };
    let hint_lines = wrap_words(ARGUMENTS_HINT, box_width, &measure);
    let row_height = arguments_row_height(hint_lines.len());
    let shown = state.arguments.clone();
    let edit = arguments_row(
        ui,
        Pos2::new(top_left.x, y),
        &shown,
        enabled,
        label_column,
        row_height,
        d,
    );
    if edit.focused {
        keyboard = Some("script-arguments");
    }
    if let Some(text) = edit.edited {
        state.arguments = text.clone();
        change = Some(ScriptChange::Arguments(text));
    }
    state.typing = keyboard;
    let hint_top = y + FIELD_HEIGHT + HINT_GAP;
    for (index, line) in hint_lines.iter().enumerate() {
        ui.painter().text(
            Pos2::new(
                top_left.x + label_column + FORM_GAP,
                hint_top + (index as f32 + 0.5) * HINT_LINE + TEXT_NUDGE_Y,
            ),
            Align2::LEFT_CENTER,
            line,
            hint_font.clone(),
            d.label_2,
        );
    }
    y += row_height + FORM_MARGIN + RIGHT_GAP + FORM_MARGIN;
    // 3. Event: a select of the original's choices; its list opens above the dialog.
    paint_label(
        ui,
        Pos2::new(top_left.x, y),
        "Event",
        "script-event-label",
        label_column,
        FIELD_HEIGHT,
        d,
    );
    let select = Rect::from_min_size(
        Pos2::new(top_left.x + label_column + FORM_GAP, y),
        Vec2::new(box_width.min(SELECT_MAX), FIELD_HEIGHT),
    );
    let event = current.as_ref().and_then(|s| s.event);
    let response = select_box(ui, select, event_label(event), enabled, "script-event");
    if enabled && response.clicked() {
        state.open_event = if state.open_event.is_some() {
            None
        } else {
            Some(select)
        };
    }
    y += FIELD_HEIGHT + FORM_MARGIN + RIGHT_GAP;
    // 4. The three check boxes, 10 px apart.
    let boxes = [
        (
            "Enabled",
            "script-enabled",
            current.as_ref().is_some_and(|s| s.enabled),
        ),
        (
            "Ask for confirmation",
            "script-confirm",
            current.as_ref().is_some_and(|s| s.ask_confirmation),
        ),
        (
            "Run in background",
            "script-background",
            current.as_ref().is_some_and(|s| s.run_in_background),
        ),
    ];
    for (label, id, on) in boxes {
        let response = choice_in(
            ui,
            Pos2::new(top_left.x, y + (CHECK_ROW - CHECK_BOX) / 2.0),
            label,
            on,
            false,
            id,
            enabled,
            None,
            None,
        );
        if enabled && response.clicked() {
            change = Some(match id {
                "script-enabled" => ScriptChange::Enabled(!on),
                "script-confirm" => ScriptChange::AskConfirmation(!on),
                _ => ScriptChange::RunInBackground(!on),
            });
        }
        y += CHECK_ROW + RIGHT_GAP;
    }
    // 5. A change goes to the core, unless the core would refuse it: then the page says why and keeps what the core holds.
    let (Some(change), Some(script)) = (change, current) else {
        return;
    };
    if refused(&script, &change) {
        state.error = INVALID.to_owned();
        return;
    }
    state.error.clear();
    state
        .asks
        .push(Intent::run("scripts.update", update_params(&script.id, &change)));
}

/// A label right-aligned in its column and centred on a row `height` tall at `top_left`.
fn paint_label(ui: &mut Ui, top_left: Pos2, text: &str, id: &str, column: f32, height: f32, d: &Design) {
    ui.painter().text(
        Pos2::new(top_left.x + column, top_left.y + height / 2.0 + TEXT_NUDGE_Y),
        Align2::RIGHT_CENTER,
        text,
        FontId::new(LABEL_FONT, weight_family(400)),
        d.label,
    );
    let node = ui.interact(
        Rect::from_min_size(
            Pos2::new(top_left.x, top_left.y + height / 2.0 - 8.1),
            Vec2::new(column, 16.2),
        ),
        ui.id().with(("scripts-label", id)),
        Sense::hover(),
    );
    tag(ui.ctx(), &node, Some(id));
    name(ui.ctx(), &node, text);
}

/// What a box of the page did this frame: the new text when the person edited it, and whether it has the keyboard.
struct Edit {
    edited: Option<String>,
    focused: bool,
}

/// A label and a box.
#[allow(clippy::too_many_arguments)]
fn text_row(
    ui: &mut Ui,
    top_left: Pos2,
    label: &str,
    id: &str,
    shown: &str,
    enabled: bool,
    column: f32,
    d: &Design,
) -> Edit {
    paint_label(
        ui,
        top_left,
        label,
        &format!("{id}-label"),
        column,
        FIELD_HEIGHT,
        d,
    );
    let rect = Rect::from_min_size(
        Pos2::new(top_left.x + column + FORM_GAP, top_left.y),
        Vec2::new(RIGHT_WIDTH - column - FORM_GAP, FIELD_HEIGHT),
    );
    let mut text = shown.to_owned();
    let response = text_box_hinted(ui, rect, &mut text, enabled, Some(id), "");
    Edit {
        edited: (enabled && response.changed() && text != shown).then_some(text),
        focused: response.has_focus(),
    }
}

/// The Arguments row: the label centred on the row (box and hint), the box at the top.
fn arguments_row(
    ui: &mut Ui,
    top_left: Pos2,
    shown: &str,
    enabled: bool,
    column: f32,
    row_height: f32,
    d: &Design,
) -> Edit {
    paint_label(
        ui,
        top_left,
        "Arguments",
        "script-arguments-label",
        column,
        row_height,
        d,
    );
    let rect = Rect::from_min_size(
        Pos2::new(top_left.x + column + FORM_GAP, top_left.y),
        Vec2::new(RIGHT_WIDTH - column - FORM_GAP, FIELD_HEIGHT),
    );
    let mut text = shown.to_owned();
    let response = text_box_hinted(ui, rect, &mut text, enabled, Some("script-arguments"), "");
    Edit {
        edited: (enabled && response.changed() && text != shown).then_some(text),
        focused: response.has_focus(),
    }
}

/// The list of the open Event select, above the dialog: "(manual)" and the events, the current one checked. A pick goes to the core; a
/// press outside, or Escape, only closes the list.
pub fn show_event_list(ctx: &egui::Context, state: &mut ScriptsUi) {
    let Some(anchor) = state.open_event else {
        return;
    };
    let Some(script) = selected_script(state).cloned() else {
        state.open_event = None;
        return;
    };
    let current = script.event.map(ScriptEvent::as_str).unwrap_or_default();
    let entries: Vec<Entry> = event_choices()
        .into_iter()
        .map(|(value, label)| {
            Entry::Row(Row {
                id: value.clone(),
                test_id: "script-event-option".to_owned(),
                label,
                lead: Lead::Check(value == current),
                shortcut: None,
                enabled: true,
                tooltip: None,
            })
        })
        .collect();
    let outcome = popover_menu::show_ordered(
        ctx,
        "script-event-list",
        anchor,
        anchor.width(),
        &entries,
        &mut [],
        false,
        egui::Order::Debug,
    );
    if let Some(chosen) = outcome.chosen {
        let event = ScriptEvent::parse(&chosen);
        state.error.clear();
        state.asks.push(Intent::run(
            "scripts.update",
            update_params(&script.id, &ScriptChange::Event(event)),
        ));
        state.open_event = None;
    } else if outcome.close {
        state.open_event = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Map;

    fn script(id: &str, name: &str) -> ScriptDefinition {
        ScriptDefinition {
            id: id.into(),
            name: name.into(),
            command: "echo".into(),
            arguments: String::new(),
            event: None,
            enabled: true,
            ask_confirmation: true,
            run_in_background: false,
            extra: Map::new(),
        }
    }

    /// Spec (`add()`): the starter script is "New script" running `echo`, enabled, asking first, in the foreground.
    #[test]
    fn a_new_script_has_the_starter_fields_of_the_original() {
        assert_eq!(
            add_params(),
            json!({
                "name": "New script", "command": "echo", "arguments": "",
                "enabled": true, "askConfirmation": true, "runInBackground": false
            })
        );
    }

    /// Spec (`<Select options={[{ value: "", label: "(manual)" }, ...SCRIPT_EVENTS]}>`): "(manual)" first, then the 13 events in order.
    #[test]
    fn the_event_select_offers_manual_then_every_event_in_order() {
        let choices = event_choices();
        assert_eq!(choices.len(), 14);
        assert_eq!(choices[0], (String::new(), "(manual)".to_owned()));
        let events: Vec<&str> = choices.iter().skip(1).map(|(value, _)| value.as_str()).collect();
        assert_eq!(
            events,
            [
                "BeforeCommit",
                "AfterCommit",
                "BeforePull",
                "AfterPull",
                "BeforePush",
                "AfterPush",
                "BeforeCheckout",
                "AfterCheckout",
                "BeforeMerge",
                "AfterMerge",
                "BeforeFetch",
                "AfterFetch",
                "ShowInUserMenuBar"
            ]
        );
        assert_eq!(event_label(None), "(manual)");
        assert_eq!(event_label(Some(ScriptEvent::AfterPush)), "AfterPush");
    }

    /// Spec (`useEffect` keeping the selection): the selected script stays selected while it exists; otherwise the first one is.
    #[test]
    fn the_selection_stays_on_a_script_that_exists_else_the_first() {
        let ids = ["a".to_owned(), "b".to_owned()];
        assert_eq!(kept_selection(&ids, Some("b")), Some("b".to_owned()));
        assert_eq!(kept_selection(&ids, Some("gone")), Some("a".to_owned()));
        assert_eq!(kept_selection(&ids, None), Some("a".to_owned()));
        assert_eq!(kept_selection(&[], Some("a")), None);
    }

    /// Spec (`setSelected(created.id)`): the script that Add made becomes the selected one.
    #[test]
    fn the_added_script_is_the_id_that_was_not_there_before() {
        let before = ["a".to_owned(), "b".to_owned()];
        assert_eq!(added_script(&before, &["a".into(), "b".into()]), None);
        assert_eq!(
            added_script(&before, &["a".into(), "b".into(), "c".into()]),
            Some("c".to_owned())
        );
    }

    /// Spec (`eventPatch`): "(manual)" sends no event at all, an event sends its name; the other fields send themselves.
    #[test]
    fn a_change_becomes_the_patch_the_core_takes() {
        assert_eq!(
            update_params("s1", &ScriptChange::Event(None)),
            json!({ "id": "s1", "event": null })
        );
        assert_eq!(
            update_params("s1", &ScriptChange::Event(Some(ScriptEvent::BeforeCommit))),
            json!({ "id": "s1", "event": "BeforeCommit" })
        );
        assert_eq!(
            update_params("s1", &ScriptChange::Arguments("x {sHash}".into())),
            json!({ "id": "s1", "arguments": "x {sHash}" })
        );
        assert_eq!(
            update_params("s1", &ScriptChange::AskConfirmation(false)),
            json!({ "id": "s1", "askConfirmation": false })
        );
        assert_eq!(
            update_params("s1", &ScriptChange::RunInBackground(true)),
            json!({ "id": "s1", "runInBackground": true })
        );
        assert_eq!(
            update_params("s1", &ScriptChange::Enabled(false)),
            json!({ "id": "s1", "enabled": false })
        );
    }

    /// Spec (`ScriptDefinition`: a name and a command that are not empty): an empty name or command is not sent, the arguments may be empty.
    #[test]
    fn a_script_keeps_a_name_and_a_command() {
        let s = script("s1", "Hello");
        assert!(refused(&s, &ScriptChange::Name(String::new())));
        assert!(refused(&s, &ScriptChange::Command(String::new())));
        assert!(!refused(&s, &ScriptChange::Arguments(String::new())));
        assert!(!refused(&s, &ScriptChange::Name("x".into())));
        assert!(!refused(&s, &ScriptChange::Enabled(false)));
    }

    /// Spec (`runScript`): the context of a run from the settings is the open folder and its name.
    #[test]
    fn a_run_carries_the_working_dir_and_its_name() {
        assert_eq!(
            run_params("s1", "/Users/me/projects/demo"),
            json!({ "id": "s1", "context": { "workingDir": "/Users/me/projects/demo", "repoName": "demo" } })
        );
    }

    /// Spec (`confirm({ question: 'Delete script "name"?', message: ... })`).
    #[test]
    fn delete_asks_with_the_originals_words() {
        let (question, message) = delete_words("Say hello");
        assert_eq!(question, "Delete script \"Say hello\"?");
        assert_eq!(
            message,
            "The script is removed from your list of scripts. This cannot be undone."
        );
    }

    /// Spec (`key={...}` boxes): a box that has the keyboard keeps what was typed, any other shows what the core holds.
    #[test]
    fn a_box_with_the_keyboard_keeps_its_own_text() {
        assert_eq!(box_text(true, "typed", "held"), "typed");
        assert_eq!(box_text(false, "typed", "held"), "held");
    }

    /// Syncing selects the first script, loads its boxes, selects a script Add made, and drops a selection whose script is gone.
    #[test]
    fn syncing_follows_the_core_list() {
        let mut state = ScriptsUi::default();
        sync(
            &mut state,
            vec![script("a", "First"), script("b", "Second")],
            Some("/r".into()),
        );
        assert_eq!(state.selected.as_deref(), Some("a"));
        assert_eq!(state.name, "First");
        // A press on Add remembers the ids; the next list with a new id selects it and loads its boxes.
        state.adding = Some(vec!["a".into(), "b".into()]);
        state.error = INVALID.to_owned();
        sync(
            &mut state,
            vec![
                script("a", "First"),
                script("b", "Second"),
                script("c", "New script"),
            ],
            Some("/r".into()),
        );
        assert_eq!(state.selected.as_deref(), Some("c"));
        assert_eq!(state.name, "New script");
        assert!(state.adding.is_none());
        assert!(
            state.error.is_empty(),
            "another script: the old message no longer applies"
        );
        // The selected script is removed: the first one is selected.
        sync(&mut state, vec![script("a", "First")], Some("/r".into()));
        assert_eq!(state.selected.as_deref(), Some("a"));
        // No scripts at all: nothing is selected and the boxes are empty.
        sync(&mut state, vec![], Some("/r".into()));
        assert_eq!(state.selected, None);
        assert_eq!(state.name, "");
    }

    /// Chromium on the original's markup (page 535.41 high): with no message the panes are 512.41 high and the list 459.41; with one line
    /// of message 497.56 and 444.56; the Arguments row with a two-line hint is 59.69.
    #[test]
    fn the_geometry_is_the_originals() {
        let page = 535.41;
        assert!((panes_height(page, 0) - 512.41).abs() < 0.02);
        assert!((panes_height(page, 1) - 497.56).abs() < 0.02);
        assert!((list_height(panes_height(page, 0)) - 459.41).abs() < 0.02);
        assert!((list_height(panes_height(page, 1)) - 444.56).abs() < 0.02);
        assert!((arguments_row_height(2) - 59.7).abs() < 0.02);
        assert!((arguments_row_height(1) - 44.85).abs() < 0.02);
    }
}
