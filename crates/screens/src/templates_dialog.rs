//! The Commit templates dialog (spec: `dialogs/commit-templates.tsx` `CommitTemplatesDialog`, `mac.css` `.templates-layout` /
//! `.templates-list` / `.templates-detail`, `skins/mac.css` `.ui-list-item`, `.ui-textarea`, `.ui-dialog-sheet .ui-form-row`): a sheet
//! 560 x 360 with the templates in a list (Add and Remove under it) and, beside it, the selected template's name and text. OK saves
//! the draft (a template without a name is dropped), Cancel and Escape drop it.
//!
//! Decision (for review): the original finds the selected template by its name, so two templates with one name edit each other (a
//! rename changes both). Here the selection is the place in the list, so each template edits alone; with names that differ the two
//! behave the same.
//!
//! No reference picture exists for it (the 42 captured states have none), so its geometry comes from the CSS and is tested against
//! those numbers, not against a photograph.

use egui::{Context, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{text_area, text_box_hinted, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{
    button_auto_width, native_button_at, NativeButton, DIALOG_LABEL_DY, TEXT_NUDGE_Y,
};
use gx_ui_kit::widgets::sheet::{keep_enter, sheet_height, show_sheet, FooterButton, SheetSpec, Tint};

use crate::commit_messages::{kept, templates_to_pref, unique_name, Template, TEMPLATES_KEY};
use crate::Intent;

/// `<Dialog width={560} height={360}>`.
const WIDTH: f32 = 560.0;
const HEIGHT: f32 = 360.0;
/// The sheet's inner width: 560 less the two borders and the 20 px sides.
const BODY_WIDTH: f32 = WIDTH - 42.0;
/// `.templates-layout` gap, `.templates-list` width and its column's gap.
const COLUMN_GAP: f32 = 14.0;
const LIST_WIDTH: f32 = 220.0;
const LIST_GAP: f32 = 8.0;
/// `.inline-row` under the list: 4 px margin above and below, a 1 px rule, 8 px padding, then the 32 px buttons, 8 px apart.
const INLINE_MARGIN: f32 = 4.0;
const INLINE_PAD: f32 = 8.0;
const BUTTON_HEIGHT: f32 = 32.0;
const BUTTON_GAP: f32 = 8.0;
/// `.templates-detail`: a 10 px gap between the Name row and the text; the row's caption is 11 px on a 14 px line, 4 px above the box.
const DETAIL_GAP: f32 = 10.0;
const CAPTION_LINE: f32 = 14.0;
const CAPTION_GAP: f32 = 4.0;
const CAPTION_FONT: f32 = 11.0;
/// `.ui-list-item`: 30 px high, 10 px side padding, 6 px corners, 12.5 px text.
const ITEM_HEIGHT: f32 = 30.0;
const ITEM_PAD: f32 = 10.0;
const ITEM_RADIUS: u8 = 6;
const ITEM_FONT: f32 = 12.5;
/// The list's frame (`border: 1px solid`, `border-radius: 8px`).
const LIST_RADIUS: u8 = 8;

/// The dialog's rectangles inside the body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// The list with its border.
    pub list: Rect,
    /// The top of the rule over Add and Remove, and of the buttons.
    pub rule_y: f32,
    pub buttons_y: f32,
    /// The Name caption, the Name box and the template's text box.
    pub caption: Rect,
    pub name: Rect,
    pub text: Rect,
}

/// The body's height: the dialog's 360 less the sheet's own borders, title bar, paddings and footer.
pub fn body_height() -> f32 {
    HEIGHT - sheet_height(0.0)
}

/// Where everything goes inside a body that starts at `origin` (CSS flex layout worked through: the list takes what the row of
/// buttons leaves, the text box what the Name row leaves).
pub fn layout(origin: Pos2) -> Layout {
    let body = body_height();
    // 1. Left column: the list, 8 px, then the row of buttons (4 px margin, rule, 8 px padding, button, 4 px margin).
    let row = INLINE_MARGIN + 1.0 + INLINE_PAD + BUTTON_HEIGHT + INLINE_MARGIN;
    let list = Rect::from_min_size(origin, Vec2::new(LIST_WIDTH, body - LIST_GAP - row));
    let rule_y = list.max.y + LIST_GAP + INLINE_MARGIN;
    let buttons_y = rule_y + 1.0 + INLINE_PAD;
    // 2. Right column: the caption over the Name box, 10 px, then the text box down to the bottom.
    let x = origin.x + LIST_WIDTH + COLUMN_GAP;
    let width = BODY_WIDTH - LIST_WIDTH - COLUMN_GAP;
    let caption = Rect::from_min_size(Pos2::new(x, origin.y), Vec2::new(width, CAPTION_LINE));
    let name = Rect::from_min_size(
        Pos2::new(x, caption.max.y + CAPTION_GAP),
        Vec2::new(width, FIELD_HEIGHT),
    );
    let top = name.max.y + DETAIL_GAP;
    let text = Rect::from_min_size(Pos2::new(x, top), Vec2::new(width, origin.y + body - top));
    Layout {
        list,
        rule_y,
        buttons_y,
        caption,
        name,
        text,
    }
}

/// UI-only state of the dialog: the draft being edited and which template of it is selected.
#[derive(Clone, Debug, Default)]
pub struct TemplatesState {
    open: bool,
    draft: Vec<Template>,
    selected: Option<usize>,
    /// Escape was pressed while it was open and not yet read by `show` (taken before the dialog under it could see it).
    escape: bool,
    /// The keyboard of whatever the dialog is over was let go of (once per opening).
    released: bool,
    /// The first frame: the Name box takes the keyboard.
    opening: bool,
}

impl TemplatesState {
    /// Opens the dialog on a copy of the stored templates with the first one selected (`useState(templates)`, `templates[0]?.name`).
    pub fn open(&mut self, stored: &[Template]) {
        *self = Self {
            open: true,
            draft: stored.to_vec(),
            selected: if stored.is_empty() { None } else { Some(0) },
            opening: true,
            ..Self::default()
        };
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The draft as it is now.
    pub fn draft(&self) -> &[Template] {
        &self.draft
    }

    /// The selected template's place in the draft.
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Selects the template at `index` (a click on its row).
    pub fn select(&mut self, index: usize) {
        if index < self.draft.len() {
            self.selected = Some(index);
        }
    }

    /// Moves the selection by `step` rows, staying inside the list (the arrow keys of the list box); with nothing selected a step
    /// down selects the first row and a step up the last.
    pub fn step(&mut self, step: isize) {
        if self.draft.is_empty() {
            return;
        }
        let last = self.draft.len() - 1;
        let next = match (self.selected, step < 0) {
            (None, false) => 0,
            (None, true) => last,
            (Some(at), _) => at.saturating_add_signed(step).min(last),
        };
        self.selected = Some(next);
    }

    /// Add: a template named `Template N` with no text, selected (`add`).
    pub fn add(&mut self) {
        let name = unique_name(&self.draft);
        self.draft.push(Template {
            name,
            text: String::new(),
        });
        self.selected = Some(self.draft.len() - 1);
    }

    /// Remove: the selected template goes and nothing is selected (`remove`); with nothing selected nothing happens (the button is off).
    pub fn remove(&mut self) {
        if let Some(at) = self.selected.filter(|at| *at < self.draft.len()) {
            self.draft.remove(at);
            self.selected = None;
        }
    }

    /// OK: what is stored when saved (`save`: the templates with a name), and the dialog closes.
    pub fn save(&mut self) -> Intent {
        self.open = false;
        Intent::Run {
            id: "uiPrefs.set".to_owned(),
            params: serde_json::json!({
                "key": TEMPLATES_KEY,
                "value": templates_to_pref(&kept(&self.draft)),
            }),
            repo: None,
        }
    }

    /// Cancel, Escape, the close control: the draft is dropped and nothing is stored.
    pub fn cancel(&mut self) {
        self.open = false;
    }
}

/// What a press of the footer or a key does: `Some(true)` saves, `Some(false)` drops, `None` goes on.
pub fn decide(escape: bool, enter_in_name: bool, pressed: Option<&str>, closed: bool) -> Option<bool> {
    if pressed == Some("dialog-cancel") || escape || closed {
        return Some(false);
    }
    if pressed == Some("dialog-ok") || enter_in_name {
        return Some(true);
    }
    None
}

/// Takes Escape while the dialog is open, before anything else is drawn, and makes whatever had the keyboard under it let go of it
/// (once): the Commit dialog below must neither close itself on the Escape nor type into its message box.
pub fn take_keys(ctx: &Context, state: &mut TemplatesState) {
    if !state.open {
        return;
    }
    if !state.released {
        state.released = true;
        ctx.memory_mut(|m| {
            if let Some(focused) = m.focused() {
                m.surrender_focus(focused);
            }
        });
    }
    state.escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
}

/// Draws the sheet when it is open, above the dialogs; OK stores the templates.
pub fn show(ctx: &Context, state: &mut TemplatesState, out: &mut Vec<Intent>) {
    if !state.open {
        return;
    }
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "OK",
            test_id: "dialog-ok",
            primary: true,
            enabled: true,
        },
    ];
    let spec = SheetSpec {
        test_id: "commit-templates-dialog",
        title: "Commit templates",
        icon: "clipboard-list",
        tint: Tint::Accent,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: true,
    };
    let mut enter_in_name = false;
    let mut area_has_keyboard = false;
    let opening = std::mem::take(&mut state.opening);
    let outcome = show_sheet(ctx, &spec, |ui| {
        let (enter, area) = draw_body(ui, state, opening);
        enter_in_name = enter;
        area_has_keyboard = area;
    });
    // The text box keeps Enter for itself while it has the keyboard; the next frame's sheet reads this.
    keep_enter(ctx, spec.test_id, area_has_keyboard);
    let escape = std::mem::take(&mut state.escape) || outcome.escape;
    match decide(
        escape,
        outcome.enter && enter_in_name,
        outcome.pressed.as_deref(),
        outcome.close,
    ) {
        Some(true) => out.push(state.save()),
        Some(false) => state.cancel(),
        None => {}
    }
}

/// The body: the list column and the detail column. Returns whether Enter was pressed with the keyboard in the Name box (not read
/// here: the sheet reads Enter), and whether the text box has the keyboard.
fn draw_body(ui: &mut Ui, state: &mut TemplatesState, opening: bool) -> (bool, bool) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let (area, _) = ui.allocate_exact_size(Vec2::new(BODY_WIDTH, body_height()), Sense::hover());
    let at = layout(area.min);
    draw_list(ui, &d, state, at.list);
    draw_buttons(ui, &d, state, &at);
    // The detail column: the caption, the Name box, the text box; all off while nothing is selected.
    let selected = state.selected.filter(|i| *i < state.draft.len());
    ui.painter().text(
        at.caption.left_center() + Vec2::new(0.0, TEXT_NUDGE_Y),
        egui::Align2::LEFT_CENTER,
        "Name",
        FontId::new(CAPTION_FONT, weight_family(400)),
        d.label_2,
    );
    let mut empty = String::new();
    let (name_box, text_box) = match selected {
        Some(i) => {
            let template = &mut state.draft[i];
            let name_box = text_box_hinted(
                ui,
                at.name,
                &mut template.name,
                true,
                Some("commit-templates-name"),
                "",
            );
            let text_box = text_area(
                ui,
                at.text,
                &mut template.text,
                true,
                Some("commit-templates-text"),
            );
            (name_box, text_box)
        }
        None => {
            let name_box = text_box_hinted(ui, at.name, &mut empty, false, Some("commit-templates-name"), "");
            let mut none = String::new();
            let text_box = text_area(ui, at.text, &mut none, false, Some("commit-templates-text"));
            (name_box, text_box)
        }
    };
    // The first field takes the keyboard when the dialog opens (`autoFocus`); there is none to take while nothing is selected.
    if opening && selected.is_some() {
        name_box.request_focus();
    }
    let enter_in_name = name_box.has_focus();
    (enter_in_name, text_box.has_focus())
}

/// The list: a bordered box with a row per template; the selected one in the selection tint, the one under the pointer in the
/// hover fill. Up and Down move the selection while the list has the keyboard.
fn draw_list(ui: &mut Ui, d: &Design, state: &mut TemplatesState, list: Rect) {
    ui.painter()
        .rect_filled(list, CornerRadius::same(LIST_RADIUS), d.content);
    ui.painter().rect_stroke(
        list,
        CornerRadius::same(LIST_RADIUS),
        Stroke::new(1.0_f32, d.separator),
        egui::StrokeKind::Inside,
    );
    let frame = ui.interact(list, ui.id().with("commit-templates-list"), Sense::click());
    tag(ui.ctx(), &frame, Some("commit-templates-list"));
    if frame.clicked() {
        frame.request_focus();
    }
    // The arrow keys of the list box, while it has the keyboard.
    if frame.has_focus() {
        let down = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown));
        let up = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp));
        if down {
            state.step(1);
        }
        if up {
            state.step(-1);
        }
    }
    let inner = list.shrink(1.0);
    // An empty list says so (`emptyMessage`), in the list's 12 px ink at its top left.
    if state.draft.is_empty() {
        ui.painter().text(
            inner.left_top() + Vec2::new(0.0, 7.0 + TEXT_NUDGE_Y),
            egui::Align2::LEFT_TOP,
            "No templates yet.",
            FontId::new(12.0, weight_family(400)),
            d.label,
        );
        return;
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    egui::ScrollArea::vertical()
        .id_salt("commit-templates-scroll")
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            for index in 0..state.draft.len() {
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(inner.width(), ITEM_HEIGHT), Sense::CLICK);
                gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::ListBoxOption);
                let selected = state.selected == Some(index);
                let fill = if selected {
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
                let label = state.draft[index].name.clone();
                ui.painter().text(
                    Pos2::new(rect.min.x + ITEM_PAD, rect.center().y + TEXT_NUDGE_Y),
                    egui::Align2::LEFT_CENTER,
                    &label,
                    FontId::new(ITEM_FONT, weight_family(400)),
                    d.label,
                );
                tag(
                    ui.ctx(),
                    &response,
                    Some(&format!("commit-templates-item-{index}")),
                );
                name(ui.ctx(), &response, &label);
                if response.clicked() {
                    state.select(index);
                }
            }
        });
}

/// The rule under the list and the buttons on it: Add, and Remove (off while nothing is selected).
fn draw_buttons(ui: &mut Ui, d: &Design, state: &mut TemplatesState, at: &Layout) {
    let rule = Rect::from_min_size(Pos2::new(at.list.min.x, at.rule_y), Vec2::new(LIST_WIDTH, 1.0));
    ui.painter().rect_filled(rule, 0.0, d.separator);
    let button = |label: &'static str, test_id: &'static str, enabled: bool| NativeButton {
        label: Some(label),
        test_id: Some(test_id),
        font_size: 14.0,
        padding_x: 15.0,
        label_dy: DIALOG_LABEL_DY,
        enabled,
        ..NativeButton::default()
    };
    let add = button("Add", "commit-templates-add", true);
    let remove = button("Remove", "commit-templates-remove", state.selected.is_some());
    let add_width = button_auto_width(ui, &add);
    let remove_width = button_auto_width(ui, &remove);
    let add_rect = Rect::from_min_size(
        Pos2::new(at.list.min.x, at.buttons_y),
        Vec2::new(add_width, BUTTON_HEIGHT),
    );
    let remove_rect = Rect::from_min_size(
        Pos2::new(add_rect.max.x + BUTTON_GAP, at.buttons_y),
        Vec2::new(remove_width, BUTTON_HEIGHT),
    );
    if native_button_at(ui, add_rect, &add).clicked() {
        state.add();
    }
    if native_button_at(ui, remove_rect, &remove).clicked() {
        state.remove();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn template(name: &str, text: &str) -> Template {
        Template {
            name: name.to_owned(),
            text: text.to_owned(),
        }
    }

    fn opened(templates: &[Template]) -> TemplatesState {
        let mut state = TemplatesState::default();
        state.open(templates);
        state
    }

    /// Spec (`useState(templates)`, `useState(templates[0]?.name)`): opens on a copy with the first template selected, or nothing
    /// selected when there is none.
    #[test]
    fn it_opens_on_a_copy_with_the_first_template_selected() {
        let stored = [template("A", "a"), template("B", "b")];
        let state = opened(&stored);
        assert!(state.is_open());
        assert_eq!(state.draft(), stored);
        assert_eq!(state.selected(), Some(0));
        assert_eq!(opened(&[]).selected(), None);
    }

    /// Spec (`add`, `uniqueName`): Add appends "Template N" with no text and selects it.
    #[test]
    fn add_appends_a_numbered_template_and_selects_it() {
        let mut state = opened(&[template("Fix", "x")]);
        state.add();
        assert_eq!(state.draft(), [template("Fix", "x"), template("Template 2", "")]);
        assert_eq!(state.selected(), Some(1));
        state.add();
        assert_eq!(state.draft()[2].name, "Template 3");
        assert_eq!(state.selected(), Some(2));
    }

    /// Spec (`remove`): the selected template goes and nothing stays selected; with nothing selected nothing goes.
    #[test]
    fn remove_drops_the_selected_template_and_selects_nothing() {
        let mut state = opened(&[template("A", ""), template("B", "")]);
        state.select(1);
        state.remove();
        assert_eq!(state.draft(), [template("A", "")]);
        assert_eq!(state.selected(), None);
        state.remove();
        assert_eq!(state.draft().len(), 1, "nothing selected: nothing removed");
    }

    /// Spec (`ListBox` keys): Down and Up move the selection and stop at the ends; with nothing selected Down takes the first row and Up
    /// the last.
    #[test]
    fn the_arrow_keys_move_the_selection_inside_the_list() {
        let mut state = opened(&[template("A", ""), template("B", ""), template("C", "")]);
        state.step(-1);
        assert_eq!(state.selected(), Some(0), "stays at the top");
        state.step(1);
        state.step(1);
        state.step(1);
        assert_eq!(state.selected(), Some(2), "stays at the bottom");
        state.remove();
        state.step(-1);
        assert_eq!(
            state.selected(),
            Some(1),
            "Up with nothing selected: the last row"
        );
        state.remove();
        state.step(1);
        assert_eq!(
            state.selected(),
            Some(0),
            "Down with nothing selected: the first row"
        );
    }

    /// Spec (`save`): OK stores the templates that have a name under `commit.templates` and closes; Cancel stores nothing.
    #[test]
    fn ok_stores_the_named_templates_and_cancel_stores_nothing() {
        let mut state = opened(&[template("A", "a"), template(" ", "b")]);
        let saved = state.save();
        assert!(!state.is_open());
        assert_eq!(
            saved,
            Intent::Run {
                id: "uiPrefs.set".to_owned(),
                params: serde_json::json!({
                    "key": "commit.templates",
                    "value": [{ "name": "A", "text": "a" }],
                }),
                repo: None,
            }
        );
        let mut state = opened(&[template("A", "a")]);
        state.add();
        state.cancel();
        assert!(!state.is_open());
    }

    /// Spec (`<Dialog onClose onSubmit footer={<DialogButtons onCancel/>}>`): Cancel, Escape and the close control drop; OK and an Enter
    /// in the Name box save; an Enter anywhere else (the text box takes it as a line break) saves nothing.
    #[test]
    fn the_footer_and_the_keys_decide_how_it_ends() {
        assert_eq!(decide(false, false, Some("dialog-cancel"), false), Some(false));
        assert_eq!(decide(true, false, None, false), Some(false));
        assert_eq!(decide(false, false, None, true), Some(false));
        assert_eq!(decide(false, false, Some("dialog-ok"), false), Some(true));
        assert_eq!(decide(false, true, None, false), Some(true));
        assert_eq!(decide(false, false, None, false), None);
        // Escape wins over an Enter pressed in the same frame.
        assert_eq!(decide(true, true, None, false), Some(false));
    }

    /// `mac.css`: the dialog is 360 high, so its body is 228 (the sheet's chrome is 132); the list is 220 wide and 171 high (the row of
    /// buttons takes 4 + 1 + 8 + 32 + 4 and a gap of 8 separates them), the detail column starts 14 px right of it; the Name box is 24 px
    /// under a 14 px caption and 4 px; the text box starts 10 px under it and ends with the body.
    #[test]
    fn the_rectangles_come_from_the_css() {
        assert_eq!(body_height(), 228.0);
        let at = layout(Pos2::new(100.0, 200.0));
        assert_eq!(
            at.list,
            Rect::from_min_size(Pos2::new(100.0, 200.0), Vec2::new(220.0, 171.0))
        );
        assert_eq!(at.rule_y, 200.0 + 171.0 + 8.0 + 4.0);
        assert_eq!(at.buttons_y, at.rule_y + 1.0 + 8.0);
        assert_eq!(
            at.buttons_y + 32.0 + 4.0,
            200.0 + 228.0,
            "the buttons end 4 px above the body's bottom"
        );
        assert_eq!(
            at.name,
            Rect::from_min_size(Pos2::new(334.0, 218.0), Vec2::new(284.0, 24.0))
        );
        assert_eq!(at.text.min, Pos2::new(334.0, 252.0));
        assert_eq!(at.text.max, Pos2::new(618.0, 428.0));
    }
}
