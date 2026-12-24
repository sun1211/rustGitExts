//! The Prompt dialog (spec: `dialogs/basic-dialogs.tsx` `PromptDialog`, `mac.css` `.prompt-label`): a sheet 420 px wide with a title,
//! a label over one text box that holds the initial value and has the keyboard, and Cancel / OK. OK (or Enter) hands the text to
//! whoever asked; Cancel, Escape and the close control hand nothing. Whoever asked names itself with a token and takes the answer on a
//! later frame, as it does for the confirmation sheet.
//!
//! The original's `validate` hook is built as a list of values the asker refuses with the words to tell (`Prompt::refusing`): the box
//! turns red, the words show under it, OK is disabled and Enter submits nothing while the value is refused; nothing is said before
//! the person has typed anything. The Dashboard's "Add new…" category is the asker that needs it (it refuses an existing category).
//!
//! No reference picture exists for it (the 42 captured states have none), so its geometry comes from the CSS and is tested against
//! those numbers, not against a photograph.

use egui::{Align2, Context, FontId, Pos2, Rect, Sense, Ui, Vec2};
use gx_ui_kit::fonts::{drawn_size, weight_family};
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{text_box_invalid, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::TEXT_NUDGE_Y;
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};

use crate::confirm_dialog::{lay_out, Keys};

/// `<Dialog width={420}>`.
const WIDTH: f32 = 420.0;
/// The sheet's inner width: 420 less the two borders and the 20 px sides.
const BODY_WIDTH: f32 = WIDTH - 42.0;
/// `.prompt-label`: 11 px text on a 14 px line (the Init dialog's captions measure the same), a 4 px gap above the box.
const LABEL_FONT: f32 = 11.0;
const LABEL_LINE: f32 = 14.0;
const GAP: f32 = 4.0;

/// One question for text: who asks, how it is worded, and what the box holds when it opens.
#[derive(Clone, Debug)]
pub struct Prompt {
    /// Names the asker, which takes the answer with [`PromptState::take_answer`].
    pub token: &'static str,
    pub title: String,
    pub label: String,
    /// `initialValue`.
    pub initial: String,
    /// `okLabel`, "OK" unless the asker words it.
    pub ok_label: String,
    /// The values the asker refuses (`validate`), compared exactly, and the words to tell when the box holds one.
    refused: Vec<String>,
    refusal: String,
}

impl Prompt {
    /// A prompt with the default OK button.
    pub fn new(token: &'static str, title: &str, label: &str, initial: &str) -> Self {
        Self {
            token,
            title: title.to_owned(),
            label: label.to_owned(),
            initial: initial.to_owned(),
            ok_label: "OK".to_owned(),
            refused: Vec::new(),
            refusal: String::new(),
        }
    }

    /// The same prompt refusing `taken` with the words `message` (`validate: (value) => taken.includes(value) ? message : undefined`).
    pub fn refusing(mut self, taken: Vec<String>, message: &str) -> Self {
        self.refused = taken;
        self.refusal = message.to_owned();
        self
    }

    /// The words to tell when `value` is one the asker refuses.
    pub fn refusal_of(&self, value: &str) -> Option<&str> {
        self.refused
            .iter()
            .any(|taken| taken == value)
            .then_some(self.refusal.as_str())
    }
}

/// What the box shows under itself: the refusal, once something was typed (`pick(value.length === 0, undefined, error)`).
fn shown_refusal<'a>(refusal: Option<&'a str>, value: &str) -> Option<&'a str> {
    if value.is_empty() {
        return None;
    }
    refusal
}

/// How a frame ends the dialog: OK and Enter do nothing while the value is refused (`submit` checks the error); Cancel always ends it.
fn settle(ended: Option<Ended>, refused: bool) -> Option<Ended> {
    match ended {
        Some(Ended::Ok) if refused => None,
        other => other,
    }
}

/// How the dialog ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    Ok,
    Cancel,
}

/// The question being asked, with what the box holds now.
#[derive(Clone, Debug)]
struct Asked {
    prompt: Prompt,
    value: String,
    /// The box under the sheet gave up the keyboard (once per question).
    released: bool,
    /// The first frame: the box takes the keyboard (`autoFocus`).
    opening: bool,
}

/// UI-only state: the open prompt, and how the last one ended until its asker takes it.
#[derive(Clone, Debug, Default)]
pub struct PromptState {
    asked: Option<Asked>,
    answered: Option<(&'static str, Option<String>)>,
}

impl PromptState {
    /// Opens `prompt`; the box holds its initial value.
    pub fn ask(&mut self, prompt: Prompt) {
        self.asked = Some(Asked {
            value: prompt.initial.clone(),
            prompt,
            released: false,
            opening: true,
        });
    }

    /// Whether a prompt is open.
    pub fn is_open(&self) -> bool {
        self.asked.is_some()
    }

    /// The prompt that is open: its wording.
    pub fn asking(&self) -> Option<&Prompt> {
        self.asked.as_ref().map(|a| &a.prompt)
    }

    /// What the box holds now, while a prompt is open.
    pub fn value(&self) -> Option<&str> {
        self.asked.as_ref().map(|a| a.value.as_str())
    }

    /// Replaces what the box holds (what typing does).
    pub fn set_value(&mut self, value: &str) {
        if let Some(asked) = self.asked.as_mut() {
            asked.value = value.to_owned();
        }
    }

    /// Ends the open prompt: OK keeps the text for its asker, Cancel keeps none.
    pub fn finish(&mut self, ended: Ended) {
        if let Some(asked) = self.asked.take() {
            let text = (ended == Ended::Ok).then_some(asked.value);
            self.answered = Some((asked.prompt.token, text));
        }
    }

    /// How the prompt of `token` ended, once: `Some(Some(text))` after OK, `Some(None)` after a cancel, `None` while it is open or
    /// when it ended for another asker.
    pub fn take_answer(&mut self, token: &'static str) -> Option<Option<String>> {
        match self.answered.take() {
            Some((answered, text)) if answered == token => Some(text),
            other => {
                self.answered = other;
                None
            }
        }
    }
}

/// How the dialog ends, if it does: Escape, Cancel and the close control cancel; OK and Enter (the form's submit) say OK.
pub fn decide(keys: Keys, pressed: Option<&str>, closed: bool) -> Option<Ended> {
    if pressed == Some("dialog-cancel") || keys.escape || closed {
        return Some(Ended::Cancel);
    }
    if pressed == Some("dialog-ok") || keys.enter {
        return Some(Ended::Ok);
    }
    None
}

/// The body's height: the label's lines, 4 px, the 24 px box.
pub fn body_height(label_lines: usize) -> f32 {
    label_lines as f32 * LABEL_LINE + GAP + FIELD_HEIGHT
}

/// Where the label wraps, in egui's units: the body's width as the design's 11 px text measures it, so a label that fits in the
/// design on one line does here too, though egui draws the glyphs a little wider.
fn wrap_width(pixels_per_point: f32) -> f32 {
    BODY_WIDTH * drawn_size(LABEL_FONT, pixels_per_point) / LABEL_FONT
}

/// Takes Escape and Enter while a prompt is open, before anything else is drawn, and makes whatever had the keyboard under it let go
/// of it (once): the dialog below must neither type the Enter into its own box nor close itself on the Escape.
pub fn take_keys(ctx: &Context, state: &mut PromptState) -> Keys {
    let Some(asked) = state.asked.as_mut() else {
        return Keys::default();
    };
    if !asked.released {
        asked.released = true;
        ctx.memory_mut(|m| {
            if let Some(focused) = m.focused() {
                m.surrender_focus(focused);
            }
        });
    }
    Keys {
        escape: ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)),
        // Enter on a button presses that button.
        enter: !gx_ui_kit::widgets::a11y::button_has_keyboard(ctx)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)),
    }
}

/// Draws the sheet when a prompt is open, above the dialogs; the end of it is kept for the asker.
pub fn show(ctx: &Context, state: &mut PromptState, keys: Keys) {
    let Some(mut asked) = state.asked.take() else {
        return;
    };
    let opening = std::mem::take(&mut asked.opening);
    let scale = ctx.pixels_per_point();
    let title = asked.prompt.title.clone();
    let label = asked.prompt.label.clone();
    let ok_label = asked.prompt.ok_label.clone();
    // The asker may refuse what the box holds: OK is off then, and the words show under the box once something was typed.
    let refusal = asked.prompt.refusal_of(&asked.value).map(str::to_owned);
    let shown = shown_refusal(refusal.as_deref(), &asked.value).map(str::to_owned);
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: &ok_label,
            test_id: "dialog-ok",
            primary: true,
            enabled: refusal.is_none(),
        },
    ];
    let spec = SheetSpec {
        test_id: "prompt-dialog",
        title: &title,
        // The original passes no icon: the title bar keeps the blank 18 px slot, so the title starts where the others do.
        icon: "",
        tint: Tint::Accent,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: true,
    };
    let outcome = show_sheet(ctx, &spec, |ui| {
        draw_body(ui, &label, &mut asked.value, opening, scale, shown.as_deref());
    });
    // The keys were taken before the dialog below was drawn; the sheet's own read of them finds none.
    let keys = Keys {
        escape: keys.escape || outcome.escape,
        enter: keys.enter || outcome.enter,
    };
    let ended = settle(
        decide(keys, outcome.pressed.as_deref(), outcome.close),
        refusal.is_some(),
    );
    state.asked = Some(asked);
    if let Some(ended) = ended {
        state.finish(ended);
    }
}

/// `.field-error` (`mac.css`): 11 px text on a 14.85 px line, 3 px above it, and 12 px under the box (`.ui-dialog-body`'s gap).
const ERROR_LINE: f32 = 14.85;
const ERROR_TOP: f32 = 12.0 + 3.0;

/// The label over the box, and the words of a refusal under it.
fn draw_body(ui: &mut Ui, label: &str, value: &mut String, opening: bool, scale: f32, refusal: Option<&str>) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let font = FontId::new(LABEL_FONT, weight_family(400));
    // 1. The label, wrapped by the design's width, one 14 px line at a time.
    let galley = lay_out(
        ui,
        label,
        font.clone(),
        d.label_2,
        0.0,
        LABEL_LINE,
        wrap_width(scale),
    );
    let lines = galley.rows.len().max(1);
    let (area, _) = ui.allocate_exact_size(Vec2::new(BODY_WIDTH, body_height(lines)), Sense::hover());
    for (i, row) in galley.rows.iter().enumerate() {
        let centre = area.min.y + i as f32 * LABEL_LINE + LABEL_LINE / 2.0 + TEXT_NUDGE_Y;
        ui.painter().text(
            Pos2::new(area.min.x, centre),
            Align2::LEFT_CENTER,
            row.text(),
            font.clone(),
            d.label_2,
        );
    }
    let label_rect = Rect::from_min_size(area.min, Vec2::new(BODY_WIDTH, lines as f32 * LABEL_LINE));
    let node = ui.interact(label_rect, ui.id().with("prompt-label"), Sense::hover());
    tag(ui.ctx(), &node, Some("prompt-label"));
    name(ui.ctx(), &node, label);
    // 2. The box, 4 px under the label, the full width; it takes the keyboard when the dialog opens.
    let field_rect = Rect::from_min_size(
        Pos2::new(area.min.x, area.min.y + lines as f32 * LABEL_LINE + GAP),
        Vec2::new(BODY_WIDTH, FIELD_HEIGHT),
    );
    let field = text_box_invalid(ui, field_rect, value, Some("prompt-input"), "", refusal.is_some());
    if opening {
        field.request_focus();
    }
    // 3. A refused value: its words in the danger ink under the box.
    if let Some(words) = refusal {
        let (line, _) = ui.allocate_exact_size(Vec2::new(BODY_WIDTH, ERROR_TOP + ERROR_LINE), Sense::hover());
        ui.painter().text(
            Pos2::new(
                line.min.x,
                line.min.y + ERROR_TOP + ERROR_LINE / 2.0 + TEXT_NUDGE_Y,
            ),
            Align2::LEFT_CENTER,
            words,
            FontId::new(LABEL_FONT, weight_family(400)),
            d.danger,
        );
        let node = ui.interact(line, ui.id().with("prompt-error"), Sense::hover());
        tag(ui.ctx(), &node, Some("prompt-error"));
        name(ui.ctx(), &node, words);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(escape: bool, enter: bool) -> Keys {
        Keys { escape, enter }
    }

    /// `PromptDialog`: OK (button or Enter) hands the text over; Cancel, Escape and the close control hand none.
    #[test]
    fn ok_and_enter_submit_and_everything_else_cancels() {
        assert_eq!(
            decide(keys(false, false), Some("dialog-ok"), false),
            Some(Ended::Ok)
        );
        assert_eq!(decide(keys(false, true), None, false), Some(Ended::Ok));
        assert_eq!(
            decide(keys(false, false), Some("dialog-cancel"), false),
            Some(Ended::Cancel)
        );
        assert_eq!(decide(keys(true, false), None, false), Some(Ended::Cancel));
        assert_eq!(decide(keys(false, false), None, true), Some(Ended::Cancel));
        // Nothing happened.
        assert_eq!(decide(keys(false, false), None, false), None);
    }

    /// `mac.css`: `.prompt-label` is a column with a 4 px gap, its text 11 px (a 14 px line, as the Init dialog's captions) over a
    /// 24 px text box.
    #[test]
    fn the_body_is_the_label_a_gap_and_the_box() {
        assert_eq!(body_height(1), 14.0 + 4.0 + 24.0);
        assert_eq!(body_height(2), 28.0 + 4.0 + 24.0);
        // Width 420 less the two borders and the 20 px sides.
        assert_eq!(BODY_WIDTH, 378.0);
    }

    /// The label wraps where the design's text would, not where egui's wider glyphs would: the wrap width is the body's width scaled
    /// by how much wider egui draws 11 px text, never far from the body's width.
    #[test]
    fn the_label_wraps_by_the_designed_width() {
        for scale in [1.0, 1.5, 2.0, 3.0] {
            let wide = wrap_width(scale);
            assert!(
                (BODY_WIDTH * 0.95..=BODY_WIDTH * 1.05).contains(&wide),
                "{scale}: {wide}"
            );
        }
    }

    /// `validate` of `PromptDialog`: the asker names the values it refuses and the words to tell; the exact value is compared (the
    /// original asks `categories.includes(value)`), so a different case or an empty box is not refused.
    #[test]
    fn a_prompt_refuses_the_values_its_asker_names() {
        let prompt = Prompt::new("cat", "Category", "Category name", "").refusing(
            vec!["Work".to_owned(), "OSS".to_owned()],
            "That category already exists.",
        );
        assert_eq!(prompt.refusal_of("Work"), Some("That category already exists."));
        assert_eq!(prompt.refusal_of("OSS"), Some("That category already exists."));
        assert_eq!(prompt.refusal_of("work"), None, "the comparison is exact");
        assert_eq!(prompt.refusal_of(""), None);
        // An asker that names nothing refuses nothing.
        assert_eq!(
            Prompt::new("gpg", "GPG key", "Key id", "").refusal_of("Work"),
            None
        );
    }

    /// `PromptDialog`: "Don't nag before the user has typed anything" (the error is shown for a non-empty value only), and a refused
    /// value cannot be submitted, by OK or by Enter (`submit` does nothing while there is an error); Cancel always works.
    #[test]
    fn a_refused_value_is_not_submitted_and_nothing_is_said_before_typing() {
        assert_eq!(
            shown_refusal(Some("That category already exists."), "Work"),
            Some("That category already exists.")
        );
        assert_eq!(
            shown_refusal(Some("That category already exists."), ""),
            None,
            "an empty box is not nagged"
        );
        assert_eq!(shown_refusal(None, "Work"), None);
        // OK or Enter on a refused value: the dialog stays; on an accepted value it ends.
        assert_eq!(settle(Some(Ended::Ok), true), None);
        assert_eq!(settle(Some(Ended::Ok), false), Some(Ended::Ok));
        // Cancel ends it either way, and nothing pressed ends nothing.
        assert_eq!(settle(Some(Ended::Cancel), true), Some(Ended::Cancel));
        assert_eq!(settle(None, true), None);
    }

    /// The answer is kept for the asker that named itself, once: `Some(Some(text))` for OK, `Some(None)` for a cancel.
    #[test]
    fn an_answer_is_taken_once_by_the_token_that_asked() {
        let mut state = PromptState::default();
        assert!(!state.is_open());
        state.ask(Prompt::new("gpg", "GPG key", "Key id", "ABCD"));
        assert!(state.is_open());
        assert_eq!(state.take_answer("gpg"), None, "still open: nothing to take");
        state.finish(Ended::Ok);
        assert!(!state.is_open());
        assert_eq!(
            state.take_answer("author"),
            None,
            "another asker's token takes nothing"
        );
        assert_eq!(
            state.take_answer("gpg"),
            Some(Some("ABCD".to_owned())),
            "and left it for its own"
        );
        assert_eq!(state.take_answer("gpg"), None, "taken once");
        // A cancel is an answer too, with no text.
        state.ask(Prompt::new("gpg", "GPG key", "Key id", "ABCD"));
        state.finish(Ended::Cancel);
        assert_eq!(state.take_answer("gpg"), Some(None));
    }

    /// `initialValue` is what the box holds when it opens; typing changes the value that OK hands over.
    #[test]
    fn the_box_opens_with_the_initial_value_and_ok_hands_over_what_was_typed() {
        let mut state = PromptState::default();
        state.ask(Prompt::new("author", "Author", "Author (…)", "Ann <ann@x.org>"));
        assert_eq!(state.value(), Some("Ann <ann@x.org>"));
        state.set_value("Bob <bob@x.org>");
        state.finish(Ended::Ok);
        assert_eq!(
            state.take_answer("author"),
            Some(Some("Bob <bob@x.org>".to_owned()))
        );
    }
}
