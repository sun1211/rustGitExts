//! "Do you want to execute 'X'?" before a script bound to an operation runs ("ask for confirmation", P7-10c). The operation waits for
//! the answer (`operations.awaitUser`, kind `script`), so this sheet sits above the dialogs and the process sheet, like the question
//! for a password. Yes runs it; No, Escape or a click outside refuses it.

use egui::Context;
use gx_feature_operations::OperationsState;
use gx_kernel::ReadView;
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};

use crate::confirm_dialog::{decide, draw_question, Answer, Keys};
use crate::credential_dialog::{answer, Credential};
use crate::Intent;

/// The sheet of the other questions: 400 px wide.
const WIDTH: f32 = 400.0;
const BODY_WIDTH: f32 = WIDTH - 42.0;

/// The script question the repository on screen waits with, if it waits with one.
pub fn pending(view: &ReadView<'_>) -> Option<Credential> {
    let session = view.active_session()?;
    let awaiting = view.session::<OperationsState>(session)?.awaiting()?;
    (awaiting.kind == "script").then(|| Credential {
        session: Some(session.0),
        operation: awaiting.operation.clone(),
        prompt: awaiting.detail.clone(),
    })
}

/// Takes Escape and Enter while the question is open, before anything under it can read them.
pub fn take_keys(ctx: &Context, view: &ReadView<'_>) -> Keys {
    if pending(view).is_none() {
        return Keys::default();
    }
    Keys {
        escape: ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)),
        // Enter on a button presses that button.
        enter: !gx_ui_kit::widgets::a11y::button_has_keyboard(ctx)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)),
    }
}

/// Draws the question and sends the answer to the waiting operation.
pub fn show(ctx: &Context, view: &ReadView<'_>, keys: Keys, out: &mut Vec<Intent>) {
    let Some(question) = pending(view) else {
        return;
    };
    let buttons = [
        FooterButton {
            label: "No",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Yes",
            test_id: "dialog-ok",
            primary: true,
            enabled: true,
        },
    ];
    let spec = SheetSpec {
        test_id: "script-question-dialog",
        title: "",
        icon: "",
        tint: Tint::Accent,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: true,
        danger_ok: false,
        above_dialogs: true,
    };
    let outcome = show_sheet(ctx, &spec, |ui| {
        draw_question(
            ui,
            BODY_WIDTH,
            &question.prompt,
            "",
            false,
            ("script-question", "script-question-message"),
        )
    });
    let keys = Keys {
        escape: keys.escape || outcome.escape,
        enter: keys.enter || outcome.enter,
    };
    let Some(said) = decide(false, keys, outcome.pressed.as_deref()) else {
        return;
    };
    out.push(answer(&question, (said == Answer::Yes).then_some("yes"), false));
}
