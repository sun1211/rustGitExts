//! The confirmation sheet (spec: `dialogs/basic-dialogs.tsx` `ConfirmDialog` / `ConfirmSheetBody`, `mac.css` `.confirm-*`,
//! `.ui-dialog-titleless`): a titleless sheet 400 px wide with a tinted badge, the question, what will happen, and Cancel / OK.
//! A destructive question has a red OK button and starts with Cancel focused, so Enter cancels; a plain one has the accent OK and
//! Enter confirms. What OK does is a list of intents the asker prepared; nothing runs unless the person says yes.
//!
//! No reference picture exists for it (the 42 captured states have none), so its geometry comes from the CSS and is tested
//! against those numbers, not against a photograph.

use egui::{text::LayoutJob, Context, CornerRadius, FontId, Galley, Pos2, Rect, Sense, TextFormat, Ui, Vec2};
use gx_feature_settings::SettingsState;
use gx_kernel::ReadView;
use gx_settings_model::Confirmations;
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::choice_in;
use gx_ui_kit::widgets::native::paint_icon_at;
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};
use std::sync::Arc;

use crate::Intent;

/// `.ui-dialog-sheet` in the confirmation: 400 px (`pick(isMac, 400, 420)`).
const WIDTH: f32 = 400.0;
/// `.confirm-badge`: 32 px square, 8 px corners, a 17 px icon; `.confirm-sheet { gap: 12px }`.
const BADGE: f32 = 32.0;
const BADGE_RADIUS: u8 = 8;
const BADGE_ICON: f32 = 17.0;
const GAP: f32 = 12.0;
/// `.confirm-question`: 15 px, weight 600, letter spacing -0.1 px, line height 1.3.
const QUESTION_FONT: f32 = 15.0;
const QUESTION_LINE: f32 = 19.5;
/// `.confirm-message`: 6 px under the question, 12 px, line height 1.5.
const MESSAGE_TOP: f32 = 6.0;
const MESSAGE_FONT: f32 = 12.0;
const MESSAGE_LINE: f32 = 18.0;
/// Between the text and the "Don't ask again" box: the body's gap and `.confirm-suppress { padding-top: 2px }`.
const SUPPRESS_TOP: f32 = 12.0;
/// The box's own height (its 12 px label is lower).
const SUPPRESS_ROW: f32 = 15.0;
/// The sheet's inner width (400 less the borders and the 20 px sides).
const BODY_WIDTH: f32 = WIDTH - 42.0;

/// The setting that can turn a question off (`settings.confirmations.*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asking {
    /// "Reset all changes" (`confirmations.resetHard`).
    ResetHard,
    /// "Amend last commit" (`confirmations.amend`).
    Amend,
    /// Deleting branches HEAD does not reach (`confirmations.deleteUnmergedBranch`).
    DeleteUnmergedBranch,
    /// Dropping a stash (`confirmations.dropStash`).
    DropStash,
    /// "Push to …?" before a plain push (`confirmations.push`).
    Push,
    /// "Force-push to …?" before a push that overwrites (`confirmations.forcePush`).
    ForcePush,
    /// "Cleanup repository" (`confirmations.cleanUntracked`).
    CleanUntracked,
    /// A question no setting turns off ("Undo the last commit?").
    Always,
}

impl Asking {
    /// Whether the person still wants this question asked.
    pub fn is_on(self, confirmations: &Confirmations) -> bool {
        match self {
            Self::ResetHard => confirmations.reset_hard,
            Self::Amend => confirmations.amend,
            Self::DeleteUnmergedBranch => confirmations.delete_unmerged_branch,
            Self::DropStash => confirmations.drop_stash,
            Self::Push => confirmations.push,
            Self::ForcePush => confirmations.force_push,
            Self::CleanUntracked => confirmations.clean_untracked,
            Self::Always => true,
        }
    }
}

/// One question: what is asked, how it is worded, and what runs when the answer is yes.
#[derive(Clone, Debug, PartialEq)]
pub struct Confirmation {
    pub question: String,
    pub message: String,
    pub ok_label: String,
    pub cancel_label: String,
    /// A destructive action: red OK, warning badge, Cancel is the default.
    pub danger: bool,
    /// The setting that may switch the question off.
    pub asking: Asking,
    /// What OK runs.
    pub on_ok: Vec<Intent>,
    /// Names the asker when it wants to be told how the question ended (`ConfirmState::take_answer`), for state of its own that
    /// depends on the answer; the intents of OK run either way.
    pub token: Option<&'static str>,
}

/// The check box that turns one question off for good (`ConfirmSuppression`); the choice is kept with the window's other preferences.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Suppression {
    pub key: &'static str,
    pub label: &'static str,
}

impl Suppression {
    /// Whether the person ticked it before (`isConfirmSuppressed`); anything but a stored `true` asks.
    pub fn is_set(self, view: &ReadView<'_>) -> bool {
        view.slice::<gx_feature_ui_prefs::UiPrefsState>()
            .and_then(|prefs| prefs.get(self.key))
            == Some(&serde_json::Value::Bool(true))
    }
}

/// UI-only state: the question being asked, if any.
#[derive(Clone, Debug, Default)]
pub struct ConfirmState {
    asked: Option<Confirmation>,
    /// The question's "Don't ask again" box and whether it is ticked.
    suppress: Option<(Suppression, bool)>,
    /// The text box under the sheet gave up the keyboard (once per question).
    released: bool,
    /// How the last question with a token ended, until its asker takes it.
    answered: Option<(&'static str, Answer)>,
}

impl ConfirmState {
    /// Asks `confirmation`.
    pub fn ask(&mut self, confirmation: Confirmation) {
        self.asked = Some(confirmation);
        self.suppress = None;
        self.released = false;
    }

    /// Asks `confirmation` with a box that turns the question off from the next time on.
    pub fn ask_with_box(&mut self, confirmation: Confirmation, suppression: Suppression) {
        self.ask(confirmation);
        self.suppress = Some((suppression, false));
    }

    /// Whether a question is open.
    pub fn is_open(&self) -> bool {
        self.asked.is_some()
    }

    /// How the question of `token` ended, once; `None` while it is open or when it ended in a way someone else already took.
    pub fn take_answer(&mut self, token: &'static str) -> Option<Answer> {
        match self.answered {
            Some((answered, answer)) if answered == token => {
                self.answered = None;
                Some(answer)
            }
            _ => None,
        }
    }
}

/// What the person did with the question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
}

/// The keys of this frame that belong to the sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    pub escape: bool,
    pub enter: bool,
}

/// How the question ends, if it does: Escape and Cancel say no; OK says yes; Enter presses the focused button, which is Cancel for a
/// destructive question (`focusCancel={isDanger}`) and OK otherwise (the form's submit).
pub fn decide(danger: bool, keys: Keys, pressed: Option<&str>) -> Option<Answer> {
    match pressed {
        Some("dialog-ok") => return Some(Answer::Yes),
        Some("dialog-cancel") => return Some(Answer::No),
        _ => {}
    }
    if keys.escape {
        return Some(Answer::No);
    }
    if keys.enter {
        return Some(if danger { Answer::No } else { Answer::Yes });
    }
    None
}

/// The body's height: the badge, or the text beside it when that is taller.
pub fn body_height(question: f32, message: f32) -> f32 {
    BADGE.max(question + MESSAGE_TOP + message)
}

/// The badge: its icon and whether it is red. A destructive question carries the warning, a plain one the information sign.
pub fn badge(danger: bool) -> (&'static str, bool) {
    if danger {
        ("warning", true)
    } else {
        ("information", false)
    }
}

/// Takes Escape and Enter while a question is open, before anything else is drawn: the dialog under the sheet must neither type the
/// Enter into its text box nor close itself on the Escape, and its text box gives up the keyboard.
pub fn take_keys(ctx: &Context, state: &mut ConfirmState) -> Keys {
    if !state.is_open() {
        return Keys::default();
    }
    if !state.released {
        state.released = true;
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

/// Whether the person wants this question asked at all (settings unreadable: ask, never discard work unasked).
pub fn is_asked(view: &ReadView<'_>, asking: Asking) -> bool {
    view.slice::<SettingsState>()
        .is_none_or(|s| asking.is_on(&s.settings().confirmations))
}

/// The question before a repository's tab closes (`closeRepository` in `App.tsx`): no setting turns it off, it is a danger question
/// (red "Close Repo", Cancel is the default), and a yes runs `close`.
pub fn close_repository_question(name: &str, close: Intent) -> Confirmation {
    Confirmation {
        // 1. The words are the original's; the name is the folder's last part.
        question: format!("Close \"{name}\"?"),
        message: "Its tab closes; nothing on disk changes, and you can reopen it from Recent Repositories."
            .to_owned(),
        ok_label: "Close Repo".to_owned(),
        cancel_label: "Cancel".to_owned(),
        danger: true,
        asking: Asking::Always,
        // 2. A yes closes the session, which shows the Dashboard when it was the last one.
        on_ok: vec![close],
        token: None,
    }
}

/// Draws the sheet when a question is open; the answer Yes sends what OK runs, either answer closes it.
pub fn show(ctx: &Context, state: &mut ConfirmState, keys: Keys, out: &mut Vec<Intent>) {
    let Some(asked) = state.asked.clone() else {
        return;
    };
    let buttons = [
        FooterButton {
            label: &asked.cancel_label,
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: &asked.ok_label,
            test_id: "dialog-ok",
            primary: true,
            enabled: true,
        },
    ];
    let spec = SheetSpec {
        test_id: "confirm-dialog",
        title: "",
        icon: "",
        tint: Tint::Accent,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: true,
        danger_ok: asked.danger,
        above_dialogs: true,
    };
    let outcome = show_sheet(ctx, &spec, |ui| {
        draw_question(
            ui,
            BODY_WIDTH,
            &asked.question,
            &asked.message,
            asked.danger,
            ("confirm-question", "confirm-message"),
        );
        let Some((suppression, ticked)) = state.suppress.as_mut() else {
            return;
        };
        ui.add_space(SUPPRESS_TOP);
        ui.scope(|ui| {
            ui.style_mut().override_font_id = Some(FontId::new(MESSAGE_FONT, weight_family(400)));
            let ink = Design::of(ui.visuals().dark_mode).label_2;
            let (row, _) = ui.allocate_exact_size(Vec2::new(BODY_WIDTH, SUPPRESS_ROW), Sense::hover());
            let label = suppression.label;
            let response = choice_in(
                ui,
                row.min,
                label,
                *ticked,
                false,
                "confirm-suppress",
                true,
                None,
                Some(ink),
            );
            *ticked ^= response.clicked();
        });
    });
    // The keys were taken before the dialog below was drawn; the sheet's own read of them finds none.
    let keys = Keys {
        escape: keys.escape || outcome.escape,
        enter: keys.enter || outcome.enter,
    };
    let Some(answer) = decide(asked.danger, keys, outcome.pressed.as_deref()) else {
        return;
    };
    // The answer is remembered for an asker that named itself; a yes sends what OK runs.
    state.answered = asked.token.map(|token| (token, answer));
    if answer == Answer::Yes {
        // Only a yes remembers the box: a cancelled question changes nothing.
        if let Some((suppression, true)) = state.suppress {
            out.push(Intent::run(
                "uiPrefs.set",
                serde_json::json!({ "key": suppression.key, "value": true }),
            ));
        }
        out.extend(asked.on_ok);
    }
    state.asked = None;
}

/// The text laid out at `width`.
pub(crate) fn lay_out(
    ui: &Ui,
    text: &str,
    font: FontId,
    color: egui::Color32,
    spacing: f32,
    line: f32,
    width: f32,
) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    job.append(
        text,
        0.0,
        TextFormat {
            font_id: font,
            color,
            extra_letter_spacing: spacing,
            line_height: Some(line),
            ..TextFormat::default()
        },
    );
    ui.painter().layout_job(job)
}

/// The badge beside the question and the message (`ConfirmSheetBody`), `body_width` wide; the two texts are nodes with the ids given.
pub(crate) fn draw_question(
    ui: &mut Ui,
    body_width: f32,
    question: &str,
    message: &str,
    danger: bool,
    ids: (&str, &str),
) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let text_width = body_width - BADGE - GAP;
    let question_text = question;
    let message_text = message;
    let question = lay_out(
        ui,
        question_text,
        FontId::new(QUESTION_FONT, weight_family(600)),
        d.label,
        -0.1,
        QUESTION_LINE,
        text_width,
    );
    let message = lay_out(
        ui,
        message_text,
        FontId::new(MESSAGE_FONT, weight_family(400)),
        d.label_2,
        0.0,
        MESSAGE_LINE,
        text_width,
    );
    let height = body_height(question.size().y, message.size().y);
    let (area, _) = ui.allocate_exact_size(Vec2::new(body_width, height), Sense::hover());
    // 1. The badge: a tinted rounded square with the icon centred in it.
    let (icon, red) = badge(danger);
    let (tint, ink) = if red {
        (d.danger_tint, d.danger)
    } else {
        (d.accent_tint, d.accent)
    };
    let badge_rect = Rect::from_min_size(area.min, Vec2::splat(BADGE));
    ui.painter()
        .rect_filled(badge_rect, CornerRadius::same(BADGE_RADIUS), tint);
    // The icon is placed by the middle of its left edge.
    let icon_at = badge_rect.center() - Vec2::new(BADGE_ICON / 2.0, 0.0);
    paint_icon_at(ui, icon, icon_at, BADGE_ICON, ink);
    // 2. The question, then the message 6 px under it, both beside the badge.
    let text_x = area.min.x + BADGE + GAP;
    let question_rect = Rect::from_min_size(Pos2::new(text_x, area.min.y), question.size());
    let message_rect = Rect::from_min_size(
        Pos2::new(text_x, question_rect.max.y + MESSAGE_TOP),
        message.size(),
    );
    ui.painter().galley(question_rect.min, question, d.label);
    ui.painter().galley(message_rect.min, message, d.label_2);
    // 3. Nodes for the tests and the accessibility tree.
    let node = ui.interact(question_rect, ui.id().with(ids.0), Sense::hover());
    tag(ui.ctx(), &node, Some(ids.0));
    name(ui.ctx(), &node, question_text);
    let node = ui.interact(message_rect, ui.id().with(ids.1), Sense::hover());
    tag(ui.ctx(), &node, Some(ids.1));
    name(ui.ctx(), &node, message_text);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(escape: bool, enter: bool) -> Keys {
        Keys { escape, enter }
    }

    /// Spec (`App.tsx` `closeRepository`): closing a repository's tab asks `Close "<name>"?` with the message that nothing on disk
    /// changes, a red "Close Repo" button (a danger question, Cancel is the default), no setting turns it off, and a yes runs what the asker
    /// handed over (it closes the session).
    #[test]
    fn closing_a_repository_asks_a_danger_question_that_no_setting_turns_off() {
        let close = Intent::run("workspace.close", serde_json::Value::Null);
        let asked = close_repository_question("project", close.clone());
        assert_eq!(asked.question, "Close \"project\"?");
        assert_eq!(
            asked.message,
            "Its tab closes; nothing on disk changes, and you can reopen it from Recent Repositories."
        );
        assert_eq!(
            (asked.ok_label.as_str(), asked.cancel_label.as_str(), asked.danger),
            ("Close Repo", "Cancel", true)
        );
        assert_eq!(asked.asking, Asking::Always);
        assert_eq!(asked.on_ok, vec![close]);
    }

    /// `ConfirmDialog`: the OK button confirms, Cancel and Escape refuse; with nothing pressed the question stays open.
    #[test]
    fn ok_confirms_cancel_and_escape_refuse() {
        assert_eq!(
            decide(false, keys(false, false), Some("dialog-ok")),
            Some(Answer::Yes)
        );
        assert_eq!(
            decide(true, keys(false, false), Some("dialog-ok")),
            Some(Answer::Yes)
        );
        assert_eq!(
            decide(true, keys(false, false), Some("dialog-cancel")),
            Some(Answer::No)
        );
        assert_eq!(decide(false, keys(true, false), None), Some(Answer::No));
        assert_eq!(decide(true, keys(true, false), None), Some(Answer::No));
        assert_eq!(decide(false, keys(false, false), None), None);
    }

    /// `focusCancel={isDanger}`: Enter presses the focused button, so a destructive question never confirms on Enter, a plain one does.
    #[test]
    fn enter_confirms_a_plain_question_and_cancels_a_destructive_one() {
        assert_eq!(decide(false, keys(false, true), None), Some(Answer::Yes));
        assert_eq!(decide(true, keys(false, true), None), Some(Answer::No));
    }

    /// `mac.css` `.confirm-sheet`: the badge is 32 px; the body is as tall as the badge or, when taller, the question, 6 px and the
    /// message (a 19.5 px question and a two-line 36 px message: 61.5).
    #[test]
    fn the_body_is_as_tall_as_the_badge_or_the_text() {
        assert_eq!(body_height(19.5, 0.0), 32.0);
        assert_eq!(body_height(19.5, 18.0), 43.5);
        assert_eq!(body_height(19.5, 36.0), 61.5);
        assert_eq!(BODY_WIDTH - BADGE - GAP, 314.0);
    }

    /// `ConfirmSheetBody`: a destructive question has the red warning badge, a plain one the accent information badge.
    #[test]
    fn a_destructive_question_carries_the_red_warning() {
        assert_eq!(badge(true), ("warning", true));
        assert_eq!(badge(false), ("information", false));
    }

    /// `settings.confirmations.resetHard` turns the "Reset all changes" question off.
    #[test]
    fn a_setting_can_turn_a_question_off() {
        let mut confirmations = gx_settings_model::default_app_settings().confirmations;
        assert!(Asking::ResetHard.is_on(&confirmations));
        confirmations.reset_hard = false;
        assert!(!Asking::ResetHard.is_on(&confirmations));
    }

    /// `settings.confirmations.push` (off by default) and `.forcePush` (on by default) are the two switches of the Push dialog's
    /// questions, each its own.
    #[test]
    fn the_push_questions_follow_their_own_settings() {
        let mut confirmations = gx_settings_model::default_app_settings().confirmations;
        assert!(
            !Asking::Push.is_on(&confirmations),
            "a plain push is not asked by default"
        );
        assert!(
            Asking::ForcePush.is_on(&confirmations),
            "a force push is asked by default"
        );
        confirmations.push = true;
        confirmations.force_push = false;
        assert!(Asking::Push.is_on(&confirmations));
        assert!(!Asking::ForcePush.is_on(&confirmations));
    }
}
