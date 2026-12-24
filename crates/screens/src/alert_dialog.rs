//! The Alert dialog (spec: `dialogs/basic-dialogs.tsx` `AlertDialog`, `mac.css` `.ui-dialog-sheet`, `.dialog-message`): a titled sheet
//! 440 px wide with the warning icon, a message that keeps its line breaks, and one OK button. OK, Enter, Escape and the close control
//! all close it. The original uses it to tell the person that a repository could not be opened (`App.tsx`: `alert("Open repository",
//! message)`); the message is the one the original's `assertGitRepository` throws.
//!
//! No reference picture exists for it (the 42 captured states have none), so its geometry comes from the CSS and is tested against
//! those numbers, not against a photograph.

use egui::{Context, FontId, Pos2, Sense, Ui, Vec2};
use gx_feature_operations::{Finished, OperationsState, Outcome};
use gx_feature_workspace::WorkspaceState;
use gx_kernel::ReadView;
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};

use crate::confirm_dialog::{lay_out, Keys};

/// `<Dialog width={440}>`.
const WIDTH: f32 = 440.0;
/// The sheet's inner width: 440 less the two borders and the 20 px sides.
const BODY_WIDTH: f32 = WIDTH - 42.0;
/// `.ui-dialog` 13 px text on the page's 1.35 line height; `.dialog-message` has 4 px above and below.
const MESSAGE_FONT: f32 = 13.0;
const MESSAGE_LINE: f32 = 17.55;
const MESSAGE_MARGIN: f32 = 4.0;

/// What the alert says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alert {
    pub title: String,
    pub message: String,
}

/// The alert for a refused `workspace.open` (`App.tsx` `openRepository`, `service-map.ts` `assertGitRepository`): `key` is the core's
/// catalogue key and `path` the folder that was asked for.
pub fn for_open_failure(key: &str, path: &str) -> Alert {
    let message = match key {
        "workspace.folderMissing" => format!("The folder \"{path}\" does not exist."),
        "workspace.notARepository" => format!("\"{path}\" is not a git repository."),
        // A refusal this screen has no words for is shown as its key.
        other => other.to_owned(),
    };
    Alert {
        title: "Open repository".to_owned(),
        message,
    }
}

/// The alert a new refusal asks for: `seen` refusals were told already, the workspace counts `refused`, and `last` is the folder and
/// the reason of the latest one. Nothing is told twice, and nothing is told for a refusal the workspace has no reason for.
pub fn refusal_to_tell(seen: u64, refused: u64, last: Option<(&str, &str)>) -> Option<Alert> {
    // 1. Nothing new was refused since the last frame.
    if refused <= seen {
        return None;
    }
    // 2. The newest refusal is told; the workspace keeps no reason for it when it has none.
    let (path, key) = last?;
    Some(for_open_failure(key, path))
}

/// Whether the alert closes: OK, Enter (the dialog's submit), Escape or the close control; nothing else does.
pub fn decide(keys: Keys, pressed: Option<&str>, closed: bool) -> bool {
    pressed == Some("dialog-ok") || keys.escape || keys.enter || closed
}

/// UI-only state: the alert that is open, if any.
#[derive(Clone, Debug, Default)]
pub struct AlertState {
    asked: Option<Asked>,
    /// How many refused opens were told already.
    seen: u64,
    /// The operations a script stopped that were told already (session, operation id).
    told: std::collections::BTreeSet<(u64, String)>,
}

#[derive(Clone, Debug)]
struct Asked {
    alert: Alert,
    /// The box under the sheet gave up the keyboard (once per alert).
    released: bool,
}

impl AlertState {
    /// Opens `alert` (a second one replaces the first: the person has seen one at a time).
    pub fn ask(&mut self, alert: Alert) {
        self.asked = Some(Asked {
            alert,
            released: false,
        });
    }

    /// The alert that is open.
    pub fn asking(&self) -> Option<&Alert> {
        self.asked.as_ref().map(|a| &a.alert)
    }
}

/// Asks the alert for the latest refused open of the workspace, once per refusal. Called every frame, before anything is drawn.
pub fn watch(view: &ReadView<'_>, state: &mut AlertState) {
    watch_with(view, state, |_, _| false);
}

/// [`watch`] where a new refusal may be taken over: `taken(folder, key)` answers true when something else deals with it (the search of a
/// folder that holds repositories), and then no alert is asked for.
pub fn watch_with(view: &ReadView<'_>, state: &mut AlertState, mut taken: impl FnMut(&str, &str) -> bool) {
    watch_scripts(view, state);
    let Some(workspace) = view.slice::<WorkspaceState>() else {
        return;
    };
    let refused = workspace.open_failures();
    let last = workspace
        .last_error()
        .map(|failure| (failure.path.as_str(), failure.key.as_str()));
    // A new refusal is told, unless it is taken over.
    if let (Some(alert), Some((path, key))) = (refusal_to_tell(state.seen, refused, last), last) {
        if !taken(path, key) {
            state.ask(alert);
        }
    }
    state.seen = refused;
}

/// The alert for an operation a `Before*` script stopped; `None` for every other end. The job's words start with "The script '".
pub fn for_stopped_script(finished: &Finished) -> Option<Alert> {
    (finished.outcome == Outcome::Blocked && finished.stderr.starts_with("The script '")).then(|| Alert {
        title: "Script".to_owned(),
        message: finished.stderr.clone(),
    })
}

/// Tells once that a script stopped an operation, wherever it was started from: without it a checkout from a row would just do
/// nothing.
fn watch_scripts(view: &ReadView<'_>, state: &mut AlertState) {
    let Some(session) = view.active_session() else {
        return;
    };
    let Some(operations) = view.session::<OperationsState>(session) else {
        return;
    };
    for finished in operations.finished() {
        if let Some(alert) = for_stopped_script(finished) {
            if state.told.insert((session.0, finished.id.clone())) {
                state.ask(alert);
            }
        }
    }
}

/// Takes Escape and Enter while an alert is open, before anything else is drawn, and makes whatever had the keyboard let go of it (once).
pub fn take_keys(ctx: &Context, state: &mut AlertState) -> Keys {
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

/// Draws the sheet when an alert is open, above everything else.
pub fn show(ctx: &Context, state: &mut AlertState, keys: Keys) {
    let Some(asked) = state.asked.as_ref() else {
        return;
    };
    let (title, message) = (asked.alert.title.clone(), asked.alert.message.clone());
    let buttons = [FooterButton {
        label: "OK",
        test_id: "dialog-ok",
        primary: true,
        enabled: true,
    }];
    let spec = SheetSpec {
        test_id: "alert-dialog",
        title: &title,
        icon: "warning",
        tint: Tint::Warning,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: true,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw_body(ui, &message));
    // The keys were taken before the dialogs below were drawn; the sheet's own read of them finds none.
    let keys = Keys {
        escape: keys.escape || outcome.escape,
        enter: keys.enter || outcome.enter,
    };
    if decide(keys, outcome.pressed.as_deref(), outcome.close) {
        state.asked = None;
    }
}

/// The message, wrapped at the body's width, with its line breaks kept (`.dialog-message-pre`).
fn draw_body(ui: &mut Ui, message: &str) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let galley = lay_out(
        ui,
        message,
        FontId::new(MESSAGE_FONT, weight_family(400)),
        d.label,
        0.0,
        MESSAGE_LINE,
        BODY_WIDTH,
    );
    let height = galley.size().y + 2.0 * MESSAGE_MARGIN;
    let (area, _) = ui.allocate_exact_size(Vec2::new(BODY_WIDTH, height), Sense::hover());
    ui.painter().galley(
        Pos2::new(area.min.x, area.min.y + MESSAGE_MARGIN),
        galley,
        d.label,
    );
    let node = ui.interact(area, ui.id().with("alert-message"), Sense::hover());
    tag(ui.ctx(), &node, Some("alert-message"));
    name(ui.ctx(), &node, message);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec (`assertGitRepository`): the two refusals are worded as the original words them.
    #[test]
    fn a_refused_open_is_told_in_the_originals_words() {
        let missing = for_open_failure("workspace.folderMissing", "/work/gone");
        assert_eq!(missing.title, "Open repository");
        assert_eq!(missing.message, "The folder \"/work/gone\" does not exist.");
        let not_repo = for_open_failure("workspace.notARepository", "/work/plain");
        assert_eq!(not_repo.title, "Open repository");
        assert_eq!(not_repo.message, "\"/work/plain\" is not a git repository.");
    }

    /// A key the screen does not know is shown as it is, never replaced by words nobody wrote.
    #[test]
    fn an_unknown_refusal_shows_its_key() {
        assert_eq!(
            for_open_failure("workspace.other", "/x").message,
            "workspace.other"
        );
    }

    /// Spec (`<Dialog onClose onSubmit={onClose}>`, `hideCancel`): every way out closes it, and nothing else does.
    #[test]
    fn every_way_out_closes_the_alert() {
        let none = Keys::default();
        assert!(!decide(none, None, false));
        assert!(decide(none, Some("dialog-ok"), false));
        assert!(decide(
            Keys {
                escape: true,
                enter: false
            },
            None,
            false
        ));
        assert!(
            decide(
                Keys {
                    escape: false,
                    enter: true
                },
                None,
                false
            ),
            "Enter submits, and submit closes"
        );
        assert!(decide(none, None, true), "the close control");
        assert!(!decide(none, Some("something-else"), false));
    }

    /// A refusal is told once: not before it happens, not again on the next frame, and each new one (the same folder again too) is told.
    #[test]
    fn each_refusal_is_told_once() {
        let last = Some(("/work/gone", "workspace.folderMissing"));
        assert_eq!(refusal_to_tell(0, 0, None), None, "nothing refused yet");
        let first = refusal_to_tell(0, 1, last).expect("the first refusal is told");
        assert_eq!(first.message, "The folder \"/work/gone\" does not exist.");
        assert_eq!(
            refusal_to_tell(1, 1, last),
            None,
            "the same refusal is not told again"
        );
        assert!(
            refusal_to_tell(1, 2, last).is_some(),
            "the same folder refused again is told again"
        );
        assert_eq!(refusal_to_tell(0, 1, None), None, "no reason, nothing to say");
    }

    /// A second alert replaces the first.
    #[test]
    fn a_second_alert_replaces_the_first() {
        let mut state = AlertState::default();
        assert_eq!(state.asking(), None);
        state.ask(for_open_failure("workspace.folderMissing", "/a"));
        state.ask(for_open_failure("workspace.notARepository", "/b"));
        assert_eq!(state.asking().unwrap().message, "\"/b\" is not a git repository.");
    }
}
