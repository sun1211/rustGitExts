//! The credential prompt (spec: `credential-prompt-modal.tsx`, `dialogs/credential-prompt-title.ts`, `mac.css` `.credential-prompt-text`):
//! a sheet 360 px wide that git's askpass question opens while an operation waits for the person. Its title names the host from the
//! quoted URL in git's text ("Sign in to github.com"), it shows git's text, a box that hides what is typed when the question is about a
//! password or a passphrase, a "Remember" choice, Cancel and "Sign In". Sign In or Enter hands the text over; Cancel, Escape hand none.
//! The answer is the core's `remote.answerCredential`; the typed text goes to git and nowhere else (not to a node name, not to a log).
//!
//! No reference picture exists for it (the 42 captured states have none), so its geometry comes from the CSS and is tested against
//! those numbers, not against a photograph.
//!
//! Not built: the original's error line under the box ("Could not send the answer: …", `ErrorBox`) since the answer is a call inside the
//! process that cannot fail the way the original's IPC can; a prompt of the clone (`CloneState::awaiting`), whose dialog is P6-06; a
//! prompt of an operation of a repository that is not the one on screen.

use egui::{Context, FontId, Pos2, Rect, Sense, Ui, Vec2};
use gx_feature_operations::{Awaiting, OperationsState};
use gx_feature_remote::CloneState;
use gx_kernel::ReadView;
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice, secret_box, FIELD_HEIGHT};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};

use crate::confirm_dialog::{lay_out, Keys};
use crate::prompt_dialog::{decide, Ended};
use crate::Intent;

/// `<Dialog width={360}>`.
const WIDTH: f32 = 360.0;
/// The sheet's inner width: 360 less the two borders and the 20 px sides.
const BODY_WIDTH: f32 = WIDTH - 42.0;
/// `.credential-prompt-text`: 12 px, line height 1.5, and the paragraph's 4 px above and below (`p { margin: 4px 0 }`).
const TEXT_FONT: f32 = 12.0;
const TEXT_LINE: f32 = 18.0;
const TEXT_MARGIN: f32 = 4.0;
/// `.ui-dialog-sheet .ui-dialog-body { gap: 12px }` between the paragraph, the box and the checkbox.
const GAP: f32 = 12.0;
/// The "Remember" row: the 12 px label on the page's 1.35 line height.
const REMEMBER_ROW: f32 = 16.2;

/// What git waits for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credential {
    /// The repository whose operation waits; none for a clone, which has no repository yet.
    pub session: Option<u64>,
    /// The operation (`op-<n>`).
    pub operation: String,
    /// Git's own text, e.g. `Password for 'https://alice@example.com': `.
    pub prompt: String,
}

/// The title: "Sign in to <host>" when git's text quotes a URL, else "Authentication required" (`getCredentialDialogTitle`).
pub fn title_for(prompt: &str) -> String {
    const GENERIC: &str = "Authentication required";
    // 1. The first quoted text of git's question (`/'([^']+)'/`); none means the generic title.
    let Some(quoted) = first_quoted(prompt) else {
        return GENERIC.to_owned();
    };
    // 2. It must be a URL (`new URL(..)` throws for a path or a key file); its host keeps a port that is not the scheme's own.
    let Ok(url) = url::Url::parse(quoted) else {
        return GENERIC.to_owned();
    };
    let host = url.host_str().unwrap_or_default();
    match url.port() {
        Some(port) => format!("Sign in to {host}:{port}"),
        None => format!("Sign in to {host}"),
    }
}

/// The text of the first pair of single quotes that holds at least one character: what `/'([^']+)'/` captures.
fn first_quoted(text: &str) -> Option<&str> {
    let mut from = 0;
    // 1. Every quote may open the match; `''` has nothing inside, so the second quote is tried as an opener.
    while let Some(open) = text[from..].find('\'') {
        let start = from + open + 1;
        let close = text[start..].find('\'')?;
        if close > 0 {
            return Some(&text[start..start + close]);
        }
        from = start;
    }
    None
}

/// Whether what is typed is hidden: git's text names a password or a passphrase (`isPasswordPrompt`).
pub fn is_password_prompt(prompt: &str) -> bool {
    let lower = prompt.to_lowercase();
    lower.contains("password") || lower.contains("passphrase")
}

/// The credential an operation waits for, if it waits for one: a confirmation or another kind of wait is not this dialog's.
pub fn credential_from(session: u64, awaiting: Option<&Awaiting>) -> Option<Credential> {
    // 1. Only a credential wait; git's text is the wait's detail.
    let awaiting = awaiting.filter(|a| a.kind == "credential")?;
    Some(Credential {
        session: Some(session),
        operation: awaiting.operation.clone(),
        prompt: awaiting.detail.clone(),
    })
}

/// The question a clone waits for, if it waits for one (`CloneState::awaiting`): the clone has no repository and no operation id, the
/// core's answer command knows it by the name "clone".
pub fn credential_from_clone(awaiting: Option<&str>) -> Option<Credential> {
    Some(Credential {
        session: None,
        operation: "clone".to_owned(),
        prompt: awaiting?.to_owned(),
    })
}

/// The command that ends the wait: the text for git, or `null` when the person gave up, and whether to remember it.
pub fn answer(credential: &Credential, text: Option<&str>, remember: bool) -> Intent {
    Intent::Run {
        id: "remote.answerCredential".to_owned(),
        params: serde_json::json!({
            "session": credential.session,
            "operation": credential.operation,
            "value": text,
            "remember": remember,
        }),
        repo: None,
    }
}

/// UI-only state: what is typed, and which question it was typed for.
#[derive(Clone, Debug, Default)]
pub struct CredentialState {
    shown: Option<Credential>,
    value: String,
    remember: bool,
    /// The first frame of a question: the box takes the keyboard (`autoFocus`).
    opening: bool,
}

impl CredentialState {
    /// Follows the kernel: a different question (or none) starts from an empty box and an unchecked "Remember".
    fn follow(&mut self, pending: Option<&Credential>) {
        if self.shown.as_ref() == pending {
            return;
        }
        self.shown = pending.cloned();
        self.value.clear();
        self.remember = false;
        self.opening = pending.is_some();
    }
}

/// The question that waits for the person in the repository on screen.
pub fn pending(view: &ReadView<'_>) -> Option<Credential> {
    // 1. A clone that waits for a password is asked first, whichever screen shows (the Dashboard has no repository).
    if let Some(credential) = credential_from_clone(view.slice::<CloneState>().and_then(CloneState::awaiting))
    {
        return Some(credential);
    }
    // 2. Otherwise the repository on screen.
    let session = view.active_session()?;
    let operations = view.session::<OperationsState>(session)?;
    credential_from(session.0, operations.awaiting())
}

/// Takes Escape and Enter while a question is open, before anything else is drawn (the process sheet under it would close on the
/// Escape), and makes whatever had the keyboard let go of it once per question.
pub fn take_keys(ctx: &Context, view: &ReadView<'_>, state: &mut CredentialState) -> Keys {
    let pending = pending(view);
    let fresh = state.shown.as_ref() != pending.as_ref();
    state.follow(pending.as_ref());
    if pending.is_none() {
        return Keys::default();
    }
    if fresh {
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

/// Draws the sheet while a question waits, above the dialogs; an answer is pushed as an intent.
pub fn show(ctx: &Context, state: &mut CredentialState, keys: Keys, out: &mut Vec<Intent>) {
    let Some(credential) = state.shown.clone() else {
        return;
    };
    let title = title_for(&credential.prompt);
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Sign In",
            test_id: "dialog-ok",
            primary: true,
            enabled: true,
        },
    ];
    let spec = SheetSpec {
        test_id: "credential-prompt-dialog",
        title: &title,
        icon: "lock",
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
        draw_body(
            ui,
            &credential.prompt,
            &mut state.value,
            &mut state.remember,
            &mut state.opening,
        );
    });
    // The keys were taken before the screens below were drawn; the sheet's own read of them finds none.
    let keys = Keys {
        escape: keys.escape || outcome.escape,
        enter: keys.enter || outcome.enter,
    };
    let Some(ended) = decide(keys, outcome.pressed.as_deref(), outcome.close) else {
        return;
    };
    // The text is handed over once and not kept: the next question starts from an empty box.
    let text = (ended == Ended::Ok).then(|| std::mem::take(&mut state.value));
    out.push(answer(&credential, text.as_deref(), state.remember));
    state.value.clear();
    state.remember = false;
}

/// The paragraph, the box, and "Remember".
fn draw_body(ui: &mut Ui, prompt: &str, value: &mut String, remember: &mut bool, opening: &mut bool) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let galley = lay_out(
        ui,
        prompt,
        FontId::new(TEXT_FONT, weight_family(400)),
        d.label_2,
        0.0,
        TEXT_LINE,
        BODY_WIDTH,
    );
    let text_height = galley.size().y + 2.0 * TEXT_MARGIN;
    let height = body_height(text_height);
    let (area, _) = ui.allocate_exact_size(Vec2::new(BODY_WIDTH, height), Sense::hover());
    // 1. The git text, 4 px under the top.
    ui.painter()
        .galley(Pos2::new(area.min.x, area.min.y + TEXT_MARGIN), galley, d.label_2);
    let node = ui.interact(
        Rect::from_min_size(area.min, Vec2::new(BODY_WIDTH, text_height)),
        ui.id().with("credential-text"),
        Sense::hover(),
    );
    tag(ui.ctx(), &node, Some("credential-text"));
    name(ui.ctx(), &node, prompt);
    // 2. The box, 12 px under the paragraph; it takes the keyboard when the question opens.
    let field = Rect::from_min_size(
        Pos2::new(area.min.x, area.min.y + text_height + GAP),
        Vec2::new(BODY_WIDTH, FIELD_HEIGHT),
    );
    let edit = secret_box(
        ui,
        field,
        value,
        "credential-input",
        "Credential",
        is_password_prompt(prompt),
    );
    // The sheet's first frames may not show its body, so the box asks for the keyboard until it has it (`autoFocus`).
    if *opening {
        if edit.has_focus() {
            *opening = false;
        } else {
            edit.request_focus();
        }
    }
    // 3. "Remember", 12 px under the box.
    let row = Pos2::new(area.min.x, field.max.y + GAP);
    if choice(ui, row, "Remember", *remember, false, "credential-remember").clicked() {
        *remember = !*remember;
    }
}

/// The body's height: the paragraph, the box and the "Remember" row, 12 px apart.
pub fn body_height(text_height: f32) -> f32 {
    text_height + GAP + FIELD_HEIGHT + GAP + REMEMBER_ROW
}

#[cfg(test)]
mod tests {
    use super::*;

    fn waiting(kind: &str) -> Awaiting {
        Awaiting {
            operation: "op-3".to_owned(),
            kind: kind.to_owned(),
            detail: "Password for 'https://alice@example.com': ".to_owned(),
        }
    }

    /// Spec (`credential-prompt-title.test.ts`, 2 cases): the host from git's quoted URL, else the generic title.
    #[test]
    fn the_title_names_the_host_from_gits_quoted_url() {
        assert_eq!(
            title_for("Username for 'https://github.com/acme/demo-repo.git': "),
            "Sign in to github.com"
        );
        assert_eq!(
            title_for("Password for 'https://alice@example.com/repo.git': "),
            "Sign in to example.com"
        );
    }

    #[test]
    fn the_title_falls_back_when_there_is_no_quoted_url() {
        assert_eq!(
            title_for("Enter passphrase for key '/home/user/.ssh/id_ed25519': "),
            "Authentication required"
        );
        assert_eq!(title_for("Password: "), "Authentication required");
    }

    /// `new URL(..).host`: a port that is not the scheme's own stays, the scheme's own goes, the user name never shows.
    #[test]
    fn the_host_keeps_a_port_that_is_not_the_default() {
        assert_eq!(
            title_for("Username for 'http://127.0.0.1:41234': "),
            "Sign in to 127.0.0.1:41234"
        );
        assert_eq!(
            title_for("Username for 'https://example.com:443/r.git': "),
            "Sign in to example.com"
        );
        assert_eq!(
            title_for("Password for 'https://bob:secret@example.org:8443/r.git': "),
            "Sign in to example.org:8443"
        );
    }

    /// `/'([^']+)'/`: an empty pair of quotes captures nothing, so its second quote opens the next try.
    #[test]
    fn the_quoted_text_is_the_first_pair_with_something_in_it() {
        assert_eq!(first_quoted("a ''x' b"), Some("x"));
        assert_eq!(first_quoted("none here"), None);
        // `'' x'`: the first quote has nothing inside, the second opens the match; with no third quote nothing matches.
        assert_eq!(first_quoted("only '' x' y"), Some(" x"));
        assert_eq!(first_quoted("only '' empty"), None);
        assert_eq!(first_quoted("open ' never closed"), None);
    }

    /// Spec (`isPasswordPrompt`): a question about a password or a passphrase hides the typing; a user name does not.
    #[test]
    fn a_password_or_passphrase_question_hides_the_typing() {
        assert!(is_password_prompt("Password for 'https://alice@example.com': "));
        assert!(is_password_prompt("Enter passphrase for key '/home/u/.ssh/id': "));
        assert!(is_password_prompt("PASSWORD: "));
        assert!(!is_password_prompt("Username for 'https://example.com': "));
    }

    /// Only a credential question is this dialog's; a confirmation that waits is someone else's.
    #[test]
    fn only_a_credential_wait_opens_the_dialog() {
        let credential = credential_from(7, Some(&waiting("credential"))).expect("a credential wait");
        assert_eq!(credential.session, Some(7));
        assert_eq!(credential.operation, "op-3");
        assert_eq!(credential.prompt, "Password for 'https://alice@example.com': ");
        assert_eq!(credential_from(7, Some(&waiting("confirm"))), None);
        assert_eq!(credential_from(7, None), None);
    }

    /// Spec (`remote.answerCredential`: `session` absent means the clone): a clone's question has no session and is named "clone"; no
    /// question, no dialog; and the answer carries a null session.
    #[test]
    fn a_clone_s_question_has_no_session_and_answers_as_the_clone() {
        assert_eq!(credential_from_clone(None), None);
        let credential = credential_from_clone(Some("Username for 'http://h': ")).expect("a question");
        assert_eq!(credential.session, None);
        assert_eq!(credential.operation, "clone");
        assert_eq!(credential.prompt, "Username for 'http://h': ");
        let Intent::Run { params, .. } = answer(&credential, Some("alice"), false) else {
            panic!("a command");
        };
        assert_eq!(
            params,
            serde_json::json!({ "session": null, "operation": "clone", "value": "alice", "remember": false })
        );
    }

    /// The answer is the core's command with the text, or `null` for a cancel, and the choice to remember.
    #[test]
    fn the_answer_carries_the_text_or_a_cancel_and_the_remember_choice() {
        let credential = Credential {
            session: Some(7),
            operation: "op-3".to_owned(),
            prompt: "Password: ".to_owned(),
        };
        let Intent::Run { id, params, repo } = answer(&credential, Some("s3cret"), true) else {
            panic!("a command");
        };
        assert_eq!(id, "remote.answerCredential");
        assert_eq!(repo, None, "the command names the session in its parameters");
        assert_eq!(
            params,
            serde_json::json!({ "session": 7, "operation": "op-3", "value": "s3cret", "remember": true })
        );
        let Intent::Run { params, .. } = answer(&credential, None, false) else {
            panic!("a command");
        };
        assert_eq!(
            params,
            serde_json::json!({ "session": 7, "operation": "op-3", "value": null, "remember": false })
        );
    }

    /// A different question starts from an empty box and an unchecked "Remember"; the same one keeps what was typed.
    #[test]
    fn a_new_question_starts_empty() {
        let first = Credential {
            session: Some(1),
            operation: "op-1".to_owned(),
            prompt: "Username for 'https://example.com': ".to_owned(),
        };
        let second = Credential {
            prompt: "Password for 'https://alice@example.com': ".to_owned(),
            ..first.clone()
        };
        let mut state = CredentialState::default();
        state.follow(Some(&first));
        assert!(state.opening, "the box takes the keyboard when a question opens");
        state.opening = false;
        state.value = "alice".to_owned();
        state.remember = true;
        state.follow(Some(&first));
        assert_eq!(state.value, "alice", "the same question keeps the typing");
        assert!(!state.opening);
        state.follow(Some(&second));
        assert_eq!(state.value, "", "the next question starts empty");
        assert!(!state.remember);
        assert!(state.opening);
        state.value = "typed".to_owned();
        state.follow(None);
        assert_eq!(state.value, "", "nothing is kept once nothing is asked");
    }

    /// Geometry from the CSS: paragraph (4 + lines × 18 + 4), 12, the 24 px box, 12, the 16.2 px row.
    #[test]
    fn the_body_is_the_paragraph_the_box_and_the_remember_row() {
        let one_line = 4.0 + 18.0 + 4.0;
        assert!((body_height(one_line) - (26.0 + 12.0 + 24.0 + 12.0 + 16.2)).abs() < 0.01);
    }
}
