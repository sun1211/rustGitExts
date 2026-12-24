//! The "Create new repository" dialog (`dialogs/repo-tools-dialogs.tsx` `InitRepositoryDialog`): where the repository goes, what it
//! is called, and whether it is a personal or a central (bare) one. The drawing is the kit's sheet and form controls; every position
//! below is relative to the body's top-left corner and comes from the reference dump and picture `037` (body origin = window 371,228).

use egui::{Align2, Context, FontId, Pos2, Rect, Stroke, Ui, Vec2};
use gx_feature_workspace::WorkspaceState;
use gx_kernel::ReadView;
use gx_repo_model::repository_target::{
    resolve_repository_target, RepositoryTarget, RepositoryTargetProblem,
};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice, choice_shifted, text_box_hinted, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{native_button_at, NativeButton, Tone, DIALOG_LABEL_DY, TEXT_NUDGE_Y};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::Intent;

/// The id of the dialog's node and the sheet's width (`width={580}`).
const DIALOG_ID: &str = "init-dialog";
const WIDTH: f32 = 580.0;
/// The body's width inside the sheet's 20 px sides, and its height (dump `037`: the box is 427.5 px high, 132 of it the title bar,
/// the paddings and the footer).
const CONTENT_WIDTH: f32 = 538.0;
const CONTENT_HEIGHT: f32 = 295.5;
/// Offsets from the body's top-left corner.
const CAPTION_LOCATION_Y: f32 = 0.0;
const CAPTION_NAME_Y: f32 = 63.0;
const CAPTION_LINE: f32 = 14.0;
const LOCATION_Y: f32 = 22.0;
const LOCATION_W: f32 = 452.0;
const BROWSE_X: f32 = 458.0;
const BROWSE_Y: f32 = 18.0;
const BROWSE_W: f32 = 80.0;
const BUTTON_H: f32 = 32.0;
const NAME_Y: f32 = 81.0;
const HINT_Y: f32 = 121.0;
const TEXT_LINE: f32 = 18.0;
const TARGET_Y: f32 = 176.0;
const GROUP_RULE_Y: f32 = 220.0;
const LEGEND_Y: f32 = 237.0;
const RADIO_Y: f32 = 254.0;
const RADIO_STEP: f32 = 21.0;
/// Where the browser rounds a text to a whole pixel depends on its own fractional position in a layout that is not on whole pixels
/// (this box is 427.5 px high, centred at 172.75), so a few texts sit one pixel off the standard placement. Each shift below is what
/// picture `037` measured (vertical centre of the ink, Rust minus Electron, before the shift): "Location" -0.93, "Repository type"
/// -1.09, "Browse" -1.05, "Cancel" -1.05 (all too high), the first radio's label +0.89 (too low); "Name", the paragraph, the preview
/// line, the placeholder and the second radio's label were within 0.15 and have none.
const LOCATION_CAPTION_DY: f32 = 1.0;
const LEGEND_DY: f32 = 1.0;
const BROWSE_LABEL_DY: f32 = 1.0;
const FOOTER_LABEL_DY: f32 = 1.0;
const FIRST_RADIO_LABEL_DY: f32 = -1.0;

/// The error line under the body: 8 px below it, 16 px high (as in the Push dialog).
const ERROR_GAP: f32 = 8.0;
const ERROR_LINE: f32 = 16.0;

/// The paragraph under the name box, as the original words it.
const HINT: &str = "Leave the name as detected to create the repository in the location itself, or type a name to create a new folder inside it.";

/// What the preview line says while the new repository cannot be created yet (`TARGET_PROBLEM_TEXT`).
const NO_LOCATION_TEXT: &str = "Choose where to create the repository.";
const NO_NAME_TEXT: &str = "Enter a name for the repository.";
const INVALID_NAME_TEXT: &str = "A name can not contain / \\ : * ? \" < > | or end with a dot.";

/// What the form holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InitForm {
    pub location: String,
    /// `None` until the user types a name: the location is then the repository's folder itself and the name is detected from it.
    /// Once typed, the location is the parent folder.
    pub typed_name: Option<String>,
    /// The "Central repository" radio (`--bare --shared=all`).
    pub central: bool,
    /// Why the last attempt failed.
    pub error: Option<String>,
}

/// What the Create button asks the core to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Create {
    pub path: String,
    pub bare: bool,
}

impl Create {
    /// The `workspace.init` parameters.
    pub fn params(&self) -> Value {
        json!({ "path": self.path, "bare": self.bare })
    }
}

impl InitForm {
    /// Where the repository goes and what is missing (`resolveRepositoryTarget`), recomputed on every keystroke.
    pub fn target(&self) -> RepositoryTarget {
        resolve_repository_target(&self.location, self.typed_name.as_deref())
    }

    /// What the name box shows: what was typed, else the name detected from the location.
    pub fn shown_name(&self) -> String {
        self.typed_name.clone().unwrap_or_else(|| self.target().name)
    }

    /// The name box changed to `shown`. Only a change counts as typing: a name that is still the detected one keeps the location as
    /// the repository's folder.
    pub fn set_shown_name(&mut self, shown: &str) {
        if shown != self.shown_name() {
            self.typed_name = Some(shown.to_owned());
        }
    }

    /// The line under the hint: the folder that will be created, or what is still missing.
    pub fn target_text(&self) -> String {
        let target = self.target();
        match target.problem {
            None => target.path,
            Some(RepositoryTargetProblem::NoLocation) => NO_LOCATION_TEXT.to_owned(),
            Some(RepositoryTargetProblem::NoName) => NO_NAME_TEXT.to_owned(),
            Some(RepositoryTargetProblem::InvalidName) => INVALID_NAME_TEXT.to_owned(),
        }
    }

    /// Create is available once there is a place to create the repository.
    pub fn create_enabled(&self) -> bool {
        self.target().problem.is_none()
    }

    /// What Create does, or `None` while there is nothing to create (Enter submits from a text box even then; it does nothing).
    pub fn submit(&self) -> Option<Create> {
        let target = self.target();
        if target.problem.is_some() {
            return None;
        }
        Some(Create {
            path: target.path,
            bare: self.central,
        })
    }
}

/// The dialog's state: open or not, its form, and the create it waits for.
#[derive(Clone, Debug, Default)]
pub struct InitState {
    pub open: bool,
    pub form: InitForm,
    /// The create whose answer has not come yet. It outlives the dialog: closing the dialog does not undo a `git init` that started
    /// (the original opens the new repository when the init succeeds, whether or not the dialog is still up).
    waiting: Option<Create>,
    /// Until the body has been drawn once: the location box takes the keyboard then (`autoFocus`). The sheet draws no body on its
    /// first frame (it does not know the body's height yet), so this is cleared where the body asks for the focus.
    opening: bool,
}

/// Opens the dialog empty, as the original does.
pub fn open(state: &mut InitState) {
    state.open = true;
    state.form = InitForm::default();
    state.opening = true;
}

/// What the workspace answered to the init this state waits for.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// Nothing yet.
    Pending,
    /// It worked: what to run next (open the repository), and whether the dialog is done.
    Done(Vec<Intent>),
    /// It failed with this reason; the dialog stays up and shows it.
    Failed(String),
}

/// Reads the workspace's answer for `create`. `answer` is the last init result (`None` while the job runs: a new init clears it).
pub fn read_answer(create: &Create, answer: Option<(&str, Option<&str>)>) -> Answer {
    let Some((path, error)) = answer else {
        return Answer::Pending;
    };
    // 1. Another folder's answer is not this one's.
    if path != create.path {
        return Answer::Pending;
    }
    // 2. A failure shows its reason.
    if let Some(reason) = error {
        return Answer::Failed(reason.to_owned());
    }
    // 3. A personal repository is opened; a central one has no working directory to open.
    if create.bare {
        return Answer::Done(Vec::new());
    }
    Answer::Done(vec![Intent::run(
        "workspace.open",
        json!({ "path": create.path }),
    )])
}

/// Draws the dialog when it is open and applies what the user did: Create runs `workspace.init` and waits for its answer, Cancel and
/// Escape close it, Enter creates.
pub fn show(ctx: &Context, view: &ReadView<'_>, state: &mut InitState, out: &mut Vec<Intent>) {
    // 1. The answer of the init that was started, whether or not the dialog is still up.
    apply_answer(view, state, out);
    if !state.open {
        return;
    }
    let creating = state.waiting.is_some();
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Create",
            test_id: "dialog-ok",
            primary: true,
            enabled: state.form.create_enabled() && !creating,
        },
    ];
    let spec = SheetSpec {
        test_id: DIALOG_ID,
        title: "Create new repository",
        icon: "folder-plus",
        tint: Tint::Accent,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: FOOTER_LABEL_DY,
        titleless: false,
        danger_ok: false,
        above_dialogs: false,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw_body(ui, state, out));
    // 2. Cancel and Escape close; nothing already started is undone.
    if outcome.escape || outcome.pressed.as_deref() == Some("dialog-cancel") {
        state.open = false;
        return;
    }
    // 3. Create, by the button or by Enter, while there is something to create and no init is running.
    let create = outcome.enter || outcome.pressed.as_deref() == Some("dialog-ok");
    if !create || creating {
        return;
    }
    if let Some(go) = state.form.submit() {
        state.form.error = None;
        out.push(Intent::run("workspace.init", go.params()));
        state.waiting = Some(go);
    }
}

/// Applies the workspace's answer to the init in flight: a failure is shown, a success closes the dialog and opens the repository.
fn apply_answer(view: &ReadView<'_>, state: &mut InitState, out: &mut Vec<Intent>) {
    let Some(create) = state.waiting.clone() else {
        return;
    };
    let last = view
        .slice::<WorkspaceState>()
        .and_then(WorkspaceState::init)
        .map(|init| (init.path.as_str(), init.error.as_deref()));
    match read_answer(&create, last) {
        Answer::Pending => {}
        Answer::Failed(reason) => {
            state.form.error = Some(reason);
            state.waiting = None;
        }
        Answer::Done(next) => {
            out.extend(next);
            state.open = false;
            state.waiting = None;
        }
    }
}

/// The body's height: the form, and the error line under it when there is one.
pub fn content_height(has_error: bool) -> f32 {
    if has_error {
        return CONTENT_HEIGHT + ERROR_GAP + ERROR_LINE;
    }
    CONTENT_HEIGHT
}

/// The form: everything is placed at the dump's offsets from the body's corner.
fn draw_body(ui: &mut Ui, state: &mut InitState, out: &mut Vec<Intent>) {
    let d = Design::of(ui.visuals().dark_mode);
    let opening = std::mem::take(&mut state.opening);
    // 1. The body's box: its corner is where every offset starts, its size is what the sheet measures.
    let (area, _) = ui.allocate_exact_size(
        Vec2::new(CONTENT_WIDTH, content_height(state.form.error.is_some())),
        egui::Sense::hover(),
    );
    let o = area.min;
    let at = |x: f32, y: f32| Pos2::new(o.x + x, o.y + y);
    let rect = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(at(x, y), Vec2::new(w, h));
    let caption = FontId::new(11.0, weight_family(400));
    let text = FontId::new(13.0, weight_family(400));
    // 2. Location: the caption, the box (it takes the keyboard when the dialog opens), the Browse button.
    ui.painter().text(
        at(
            0.0,
            CAPTION_LOCATION_Y + CAPTION_LINE / 2.0 + TEXT_NUDGE_Y + LOCATION_CAPTION_DY,
        ),
        Align2::LEFT_CENTER,
        "Location",
        caption.clone(),
        d.label_2,
    );
    let location = text_box_hinted(
        ui,
        rect(0.0, LOCATION_Y, LOCATION_W, FIELD_HEIGHT),
        &mut state.form.location,
        true,
        Some("init-directory"),
        "",
    );
    if opening {
        location.request_focus();
    }
    let browse = native_button_at(
        ui,
        rect(BROWSE_X, BROWSE_Y, BROWSE_W, BUTTON_H),
        &NativeButton {
            label: Some("Browse"),
            tone: Tone::Default,
            height: BUTTON_H,
            font_size: 14.0,
            label_dy: DIALOG_LABEL_DY + BROWSE_LABEL_DY,
            test_id: Some("init-browse"),
            ..NativeButton::default()
        },
    );
    if browse.clicked() {
        out.push(Intent::Browse {
            field: crate::BrowseField::InitDirectory,
        });
    }
    // 3. Name: the caption and the box; it shows the detected name until the user types one.
    ui.painter().text(
        at(0.0, CAPTION_NAME_Y + CAPTION_LINE / 2.0 + TEXT_NUDGE_Y),
        Align2::LEFT_CENTER,
        "Name",
        caption,
        d.label_2,
    );
    let mut shown = state.form.shown_name();
    text_box_hinted(
        ui,
        rect(0.0, NAME_Y, CONTENT_WIDTH, FIELD_HEIGHT),
        &mut shown,
        true,
        Some("init-name"),
        "Detected from the location",
    );
    state.form.set_shown_name(&shown);
    // 4. The paragraph, wrapped at the body's width, and the preview line (a node of its own).
    // Both lines are 18 px apart (the paragraph's line height); egui's own row height for 13 px text is 16.
    let mut job = egui::text::LayoutJob::simple(HINT.to_owned(), text.clone(), d.label_2, CONTENT_WIDTH);
    job.sections[0].format.line_height = Some(TEXT_LINE);
    let galley = ui.painter().layout_job(job);
    // No `TEXT_NUDGE_Y`: with the 18 px line height the text already sits where the reference has it (measured -1.1 with it).
    ui.painter().galley(at(0.0, HINT_Y), galley, d.label_2);
    let target_line = rect(0.0, TARGET_Y, CONTENT_WIDTH, TEXT_LINE);
    let target_text = state.form.target_text();
    let node = ui.interact(target_line, ui.id().with("init-target"), egui::Sense::hover());
    tag(ui.ctx(), &node, Some("init-target"));
    name(ui.ctx(), &node, &target_text);
    ui.painter().text(
        at(0.0, TARGET_Y + TEXT_LINE / 2.0 + TEXT_NUDGE_Y),
        Align2::LEFT_CENTER,
        target_text,
        text.clone(),
        d.label_2,
    );
    // 5. "Repository type": the rule above it, the bold legend, the two radios.
    ui.painter().hline(
        o.x..=o.x + CONTENT_WIDTH,
        o.y + GROUP_RULE_Y + 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    ui.painter().text(
        at(0.0, LEGEND_Y + TEXT_NUDGE_Y + LEGEND_DY),
        Align2::LEFT_CENTER,
        "Repository type",
        FontId::new(13.0, weight_family(600)),
        d.label,
    );
    let personal = choice_shifted(
        ui,
        at(0.0, RADIO_Y),
        "Personal repository",
        !state.form.central,
        true,
        "init-personal",
        FIRST_RADIO_LABEL_DY,
    );
    if personal.clicked() {
        state.form.central = false;
    }
    let central = choice(
        ui,
        at(0.0, RADIO_Y + RADIO_STEP),
        "Central repository, no working directory (--bare --shared=all)",
        state.form.central,
        true,
        "init-central",
    );
    if central.clicked() {
        state.form.central = true;
    }
    // 6. The error line under the body; it is a node of its own so tests and screen readers can read the message.
    if let Some(message) = &state.form.error {
        let line = rect(0.0, CONTENT_HEIGHT + ERROR_GAP, CONTENT_WIDTH, ERROR_LINE);
        let node = ui.interact(line, ui.id().with("init-error"), egui::Sense::hover());
        tag(ui.ctx(), &node, Some("init-error"));
        name(ui.ctx(), &node, message);
        ui.painter().text(
            line.left_top(),
            Align2::LEFT_TOP,
            message,
            FontId::new(12.0, weight_family(400)),
            d.danger,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(location: &str, typed: Option<&str>, central: bool) -> InitForm {
        InitForm {
            location: location.to_owned(),
            typed_name: typed.map(str::to_owned),
            central,
            error: None,
        }
    }

    /// Spec `InitRepositoryDialog` and `TARGET_PROBLEM_TEXT`: the preview line says what is missing until there is a place, then the
    /// folder that will be created (picture `037`: "Choose where to create the repository." with nothing typed).
    #[test]
    fn the_preview_line_says_what_is_missing_then_the_folder() {
        assert_eq!(
            form("", None, false).target_text(),
            "Choose where to create the repository."
        );
        assert_eq!(
            form("   ", None, false).target_text(),
            "Choose where to create the repository."
        );
        assert_eq!(form("/work/app", None, false).target_text(), "/work/app");
        // A typed name makes the location its parent.
        assert_eq!(form("/work", Some("app"), false).target_text(), "/work/app");
        assert_eq!(
            form("/work", Some(""), false).target_text(),
            "Enter a name for the repository."
        );
        assert_eq!(
            form("/work", Some("a:b"), false).target_text(),
            "A name can not contain / \\ : * ? \" < > | or end with a dot."
        );
    }

    /// Spec: the name box shows the name detected from the location until one is typed; typing the detected name again is not typing.
    #[test]
    fn the_name_box_shows_the_detected_name_until_one_is_typed() {
        let mut f = form("/work/app", None, false);
        assert_eq!(f.shown_name(), "app");
        // The box reports the text it holds after every frame; an unchanged text keeps the location as the folder itself.
        f.set_shown_name("app");
        assert_eq!(f.typed_name, None);
        // A change is typing: the location becomes the parent.
        f.set_shown_name("app2");
        assert_eq!(f.typed_name.as_deref(), Some("app2"));
        assert_eq!(f.target().path, "/work/app/app2");
    }

    /// Spec: Create is disabled while the target has a problem; Enter then does nothing; otherwise it creates at the target's path,
    /// bare for the central radio.
    #[test]
    fn create_needs_a_place_and_is_bare_for_a_central_repository() {
        assert!(!form("", None, false).create_enabled());
        assert_eq!(form("", None, false).submit(), None);
        assert_eq!(form("/work", Some("a/b"), false).submit(), None);
        assert!(form("/work/app", None, false).create_enabled());
        let personal = form("/work/app", None, false).submit().unwrap();
        assert_eq!(
            personal,
            Create {
                path: "/work/app".to_owned(),
                bare: false
            }
        );
        assert_eq!(personal.params(), json!({ "path": "/work/app", "bare": false }));
        let central = form("/work", Some("server.git"), true).submit().unwrap();
        assert_eq!(
            central.params(),
            json!({ "path": "/work/server.git", "bare": true })
        );
    }

    /// Spec `createRepository`: a personal repository is opened after `git init`, a central (bare) one is not; a failure keeps the
    /// dialog and shows the reason; the answer of another folder is not this one's; no answer yet is no answer.
    #[test]
    fn the_answer_decides_what_follows() {
        let personal = Create {
            path: "/work/app".to_owned(),
            bare: false,
        };
        let central = Create {
            path: "/work/srv.git".to_owned(),
            bare: true,
        };
        assert_eq!(read_answer(&personal, None), Answer::Pending);
        assert_eq!(
            read_answer(&personal, Some(("/work/other", None))),
            Answer::Pending
        );
        assert_eq!(
            read_answer(&personal, Some(("/work/app", None))),
            Answer::Done(vec![Intent::run(
                "workspace.open",
                json!({ "path": "/work/app" })
            )])
        );
        assert_eq!(
            read_answer(&central, Some(("/work/srv.git", None))),
            Answer::Done(Vec::new())
        );
        assert_eq!(
            read_answer(&personal, Some(("/work/app", Some("not a directory")))),
            Answer::Failed("not a directory".to_owned())
        );
    }

    /// The error line adds its gap and height to the body.
    #[test]
    fn the_error_line_makes_the_body_taller() {
        assert_eq!(content_height(false), 295.5);
        assert_eq!(content_height(true), 295.5 + 8.0 + 16.0);
    }
}
