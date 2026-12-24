//! The "Clone" dialog (`dialogs/remote-dialogs.tsx` `CloneDialog`): which repository, where to, and how. The drawing is the kit's sheet and
//! form controls; every position below is relative to the body's top-left corner and comes from the reference dump and picture `039`
//! (body origin = window 341,182).

use egui::{Align2, Context, FontId, Pos2, Rect, Stroke, Ui, Vec2};
use gx_kernel::ReadView;
use gx_repo_model::repository_target::{folder_name_of, join_folder_path};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice, text_box, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{native_button_at, NativeButton, Tone, DIALOG_LABEL_DY, TEXT_NUDGE_Y};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::{BrowseField, Intent};

/// The id of the dialog's node and the sheet's width (`width={640}`).
const DIALOG_ID: &str = "clone-dialog";
const WIDTH: f32 = 640.0;
/// The body's width inside the sheet's 20 px sides, and its height with an empty preview line (dump `039`: the box is 519.5 px high,
/// 132 of it the title bar, the paddings and the footer).
const CONTENT_WIDTH: f32 = 598.0;
const CONTENT_HEIGHT: f32 = 387.5;
/// The preview line's height once it has text (an empty paragraph is 0 px high in the dump).
const TARGET_LINE: f32 = 18.0;
/// Offsets from the body's top-left corner.
const CAPTION_LINE: f32 = 14.0;
const CAPTION_FROM_Y: f32 = 0.0;
const CAPTION_TO_Y: f32 = 63.0;
const CAPTION_SUBDIRECTORY_Y: f32 = 126.0;
const CAPTION_BRANCH_Y: f32 = 181.0;
const FROM_Y: f32 = 23.0;
const TO_Y: f32 = 85.0;
const SUBDIRECTORY_Y: f32 = 144.0;
const BRANCH_Y: f32 = 199.0;
const PICKED_W: f32 = 512.0;
const BROWSE_X: f32 = 518.0;
const BROWSE_W: f32 = 80.0;
const BROWSE_FROM_Y: f32 = 19.0;
const BROWSE_TO_Y: f32 = 81.0;
const BUTTON_H: f32 = 32.0;
const TYPE_RULE_Y: f32 = 245.0;
const LEGEND_Y: f32 = 262.0;
const RADIO_Y: f32 = 279.0;
const RADIO_STEP: f32 = 21.0;
const OPTIONS_RULE_Y: f32 = 337.0;
const CHECK_Y: f32 = 347.0;
const CHECK_SECOND_X: f32 = 176.0;
const TARGET_Y: f32 = 383.0;
/// A few texts sit one pixel off the standard placement because the browser rounds each text from its own fractional position (see
/// `init_dialog`). Measured on picture `039` (vertical centre of the ink, Rust minus Electron, before the shift): "Repository to clone"
/// -0.91, "Destination" -0.92, "Repository type" -1.09, the second "Browse" -1.05, "Cancel" -1.05 (all too high). The other captions,
/// the first "Browse", the radio and checkbox labels and the preview line were within 0.5.
const FROM_CAPTION_DY: f32 = 1.0;
const TO_CAPTION_DY: f32 = 1.0;
const LEGEND_DY: f32 = 1.0;
const BROWSE_TO_LABEL_DY: f32 = 1.0;
const FOOTER_LABEL_DY: f32 = 1.0;

/// The error line under the body: 8 px below it, 16 px high (as in the Push dialog).
const ERROR_GAP: f32 = 8.0;
const ERROR_LINE: f32 = 16.0;

/// What a refused submit says (`submit()` in the original).
const MISSING_TEXT: &str = "Specify the repository to clone and a destination folder.";

/// What the form holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloneForm {
    pub from: String,
    pub to: String,
    /// The folder to create inside the destination; suggested from the source until the user types one.
    pub subdirectory: String,
    pub subdirectory_edited: bool,
    pub branch: String,
    /// The "Public repository" radio (`--bare`).
    pub bare: bool,
    pub submodules: bool,
    pub full_history: bool,
    /// Why the last attempt was refused.
    pub error: Option<String>,
}

impl Default for CloneForm {
    /// Empty, with both options on (`useState(true)` in the original).
    fn default() -> Self {
        Self {
            from: String::new(),
            to: String::new(),
            subdirectory: String::new(),
            subdirectory_edited: false,
            branch: String::new(),
            bare: false,
            submodules: true,
            full_history: true,
            error: None,
        }
    }
}

/// The new folder's name suggested for a source: its last segment without a `.git` ending.
pub fn suggested_subdirectory(from: &str) -> String {
    let base = folder_name_of(from);
    base.strip_suffix(".git").map_or(base.clone(), str::to_owned)
}

impl CloneForm {
    /// The source box changed: the suggestion follows it until the user has typed a subdirectory of their own.
    pub fn set_from(&mut self, from: &str) {
        self.from = from.to_owned();
        if !self.subdirectory_edited {
            self.subdirectory = suggested_subdirectory(from);
        }
    }

    /// The subdirectory box changed by typing: the suggestion stops following the source.
    pub fn set_subdirectory(&mut self, subdirectory: &str) {
        self.subdirectory = subdirectory.to_owned();
        self.subdirectory_edited = true;
    }

    /// Where the clone goes: the destination and the subdirectory (`joinFolderPath`).
    pub fn target(&self) -> String {
        join_folder_path(&self.to, &self.subdirectory)
    }

    /// Clone is available once there is a source and a destination.
    pub fn clone_enabled(&self) -> bool {
        !self.from.trim().is_empty() && !self.to.trim().is_empty()
    }

    /// The `remote.clone` parameters, or why there are none (Enter submits from a text box even while Clone is disabled).
    pub fn submit(&self) -> Result<Value, String> {
        if !self.clone_enabled() {
            return Err(MISSING_TEXT.to_owned());
        }
        let mut params = json!({
            "from": self.from.trim(),
            "to": self.target(),
            "bare": self.bare,
            "initSubmodules": self.submodules,
            // The new repository is opened when the clone worked (`props.onCloned(target)`).
            "open": true,
        });
        // A branch only when one was typed; a shallow clone only without the full history.
        if !self.branch.trim().is_empty() {
            params["branch"] = json!(self.branch.trim());
        }
        if !self.full_history {
            params["depth"] = json!(1);
        }
        Ok(params)
    }
}

/// The operation's name as the original gives it (`Clone ${from.trim()}`): the sheet's title and icon come from it.
pub fn clone_label(from: &str) -> String {
    format!("Clone {}", from.trim())
}

/// A folder picked with a Browse button goes into its box; the source's own name is suggested again like after typing it.
pub fn set_browsed(state: &mut CloneState, field: BrowseField, path: &str) {
    match field {
        // 1. The source: like typing it, so the suggested folder name follows (unless the user typed their own).
        BrowseField::CloneFrom => state.form.set_from(path),
        // 2. The destination: the box only.
        BrowseField::CloneTo => state.form.to = path.to_owned(),
        // 3. "Locate…" belongs to the Dashboard and the worktree directory to a sheet of the repository window, not to this dialog:
        //    nothing to fill.
        BrowseField::OpenDirectory
        | BrowseField::InitDirectory
        | BrowseField::PatchOutput
        | BrowseField::PatchFile
        | BrowseField::PatchDirectory
        | BrowseField::WorktreeDirectory
        | BrowseField::SettingsFile => {}
    }
}

/// The dialog's state.
#[derive(Clone, Debug, Default)]
pub struct CloneState {
    pub open: bool,
    pub form: CloneForm,
    /// The sheet of the clone this dialog started (the dialog closes at once; the sheet stays until the person closes it).
    pub sheet: crate::process_sheet::SheetState,
    /// Until the body has been drawn once: the source box takes the keyboard then (`autoFocus`). The sheet draws no body on its first
    /// frame, so this is cleared where the body asks for the focus.
    opening: bool,
}

/// Opens the dialog empty, as the original does.
pub fn open(state: &mut CloneState) {
    state.open = true;
    state.form = CloneForm::default();
    state.opening = true;
}

/// The body's height: the form, the preview line once it has text, and the error line under it when there is one.
pub fn content_height(has_target: bool, has_error: bool) -> f32 {
    let mut height = CONTENT_HEIGHT;
    if has_target {
        height += TARGET_LINE;
    }
    if has_error {
        height += ERROR_GAP + ERROR_LINE;
    }
    height
}

/// Draws the dialog when it is open and applies what the user did: Clone closes it and runs `remote.clone`, Cancel and Escape close it,
/// Enter clones.
pub fn show(ctx: &Context, view: &ReadView<'_>, state: &mut CloneState, out: &mut Vec<Intent>) {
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
            label: "Clone",
            test_id: "dialog-ok",
            primary: true,
            enabled: state.form.clone_enabled(),
        },
    ];
    let spec = SheetSpec {
        test_id: DIALOG_ID,
        title: "Clone",
        icon: "clone",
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
    // 1. Cancel and Escape close.
    if outcome.escape || outcome.pressed.as_deref() == Some("dialog-cancel") {
        state.open = false;
        return;
    }
    // 2. Clone, by the button or by Enter: refused with a message while something is missing, else the dialog closes and the clone runs.
    if outcome.enter || outcome.pressed.as_deref() == Some("dialog-ok") {
        match state.form.submit() {
            Ok(params) => {
                state.open = false;
                // The sheet opens with the press: every clone that has ended by now is not this one's.
                crate::process_sheet::begin_clone(&mut state.sheet, view, &clone_label(&state.form.from));
                out.push(Intent::run("remote.clone", params));
            }
            Err(message) => state.form.error = Some(message),
        }
    }
}

/// Draws the sheet of the clone this dialog started, if one is open. It is the window's, not the dashboard's: a clone that worked
/// opens the new repository behind it, and the sheet stays until the person closes it (as the original's process window does).
pub fn show_progress(ctx: &Context, view: &ReadView<'_>, state: &mut CloneState, out: &mut Vec<Intent>) {
    crate::process_sheet::show_clone(ctx, view, &mut state.sheet, out);
}

/// The form: everything is placed at the dump's offsets from the body's corner.
fn draw_body(ui: &mut Ui, state: &mut CloneState, out: &mut Vec<Intent>) {
    let d = Design::of(ui.visuals().dark_mode);
    let opening = std::mem::take(&mut state.opening);
    let target_text = state.form.target();
    // 1. The body's box: its corner is where every offset starts, its size is what the sheet measures.
    let (area, _) = ui.allocate_exact_size(
        Vec2::new(
            CONTENT_WIDTH,
            content_height(!target_text.is_empty(), state.form.error.is_some()),
        ),
        egui::Sense::hover(),
    );
    let o = area.min;
    let at = |x: f32, y: f32| Pos2::new(o.x + x, o.y + y);
    let rect = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(at(x, y), Vec2::new(w, h));
    let caption = FontId::new(11.0, weight_family(400));
    let text = FontId::new(13.0, weight_family(400));
    for (label, y, dy) in [
        ("Repository to clone", CAPTION_FROM_Y, FROM_CAPTION_DY),
        ("Destination", CAPTION_TO_Y, TO_CAPTION_DY),
        ("Subdirectory to create", CAPTION_SUBDIRECTORY_Y, 0.0),
        ("Branch", CAPTION_BRANCH_Y, 0.0),
    ] {
        ui.painter().text(
            at(0.0, y + CAPTION_LINE / 2.0 + TEXT_NUDGE_Y + dy),
            Align2::LEFT_CENTER,
            label,
            caption.clone(),
            d.label_2,
        );
    }
    // 2. The source and destination boxes with their Browse buttons (each asks the app for a folder and gets it back into its box).
    let mut from = state.form.from.clone();
    let from_box = text_box(
        ui,
        rect(0.0, FROM_Y, PICKED_W, FIELD_HEIGHT),
        &mut from,
        true,
        Some("clone-from"),
    );
    if opening {
        from_box.request_focus();
    }
    if from != state.form.from {
        state.form.set_from(&from);
    }
    text_box(
        ui,
        rect(0.0, TO_Y, PICKED_W, FIELD_HEIGHT),
        &mut state.form.to,
        true,
        Some("clone-to"),
    );
    for (y, id, dy, field) in [
        (BROWSE_FROM_Y, "clone-from-browse", 0.0, BrowseField::CloneFrom),
        (
            BROWSE_TO_Y,
            "clone-to-browse",
            BROWSE_TO_LABEL_DY,
            BrowseField::CloneTo,
        ),
    ] {
        let browse = native_button_at(
            ui,
            rect(BROWSE_X, y, BROWSE_W, BUTTON_H),
            &NativeButton {
                label: Some("Browse"),
                tone: Tone::Default,
                height: BUTTON_H,
                font_size: 14.0,
                label_dy: DIALOG_LABEL_DY + dy,
                test_id: Some(id),
                ..NativeButton::default()
            },
        );
        if browse.clicked() {
            out.push(Intent::Browse { field });
        }
    }
    // 3. The subdirectory (a typed one stops following the source) and the branch.
    let mut subdirectory = state.form.subdirectory.clone();
    text_box(
        ui,
        rect(0.0, SUBDIRECTORY_Y, CONTENT_WIDTH, FIELD_HEIGHT),
        &mut subdirectory,
        true,
        Some("clone-subdirectory"),
    );
    if subdirectory != state.form.subdirectory {
        state.form.set_subdirectory(&subdirectory);
    }
    text_box(
        ui,
        rect(0.0, BRANCH_Y, CONTENT_WIDTH, FIELD_HEIGHT),
        &mut state.form.branch,
        true,
        Some("clone-branch"),
    );
    // 4. "Repository type": the rule above it, the bold legend, the two radios.
    ui.painter().hline(
        o.x..=o.x + CONTENT_WIDTH,
        o.y + TYPE_RULE_Y + 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    ui.painter().text(
        at(0.0, LEGEND_Y + TEXT_NUDGE_Y + LEGEND_DY),
        Align2::LEFT_CENTER,
        "Repository type",
        FontId::new(13.0, weight_family(600)),
        d.label,
    );
    let personal = choice(
        ui,
        at(0.0, RADIO_Y),
        "Personal repository",
        !state.form.bare,
        true,
        "clone-personal",
    );
    if personal.clicked() {
        state.form.bare = false;
    }
    let bare = choice(
        ui,
        at(0.0, RADIO_Y + RADIO_STEP),
        "Public repository, no working directory (--bare)",
        state.form.bare,
        true,
        "clone-bare",
    );
    if bare.clicked() {
        state.form.bare = true;
    }
    // 5. The rule over the two options and the options themselves.
    ui.painter().hline(
        o.x..=o.x + CONTENT_WIDTH,
        o.y + OPTIONS_RULE_Y + 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    let submodules = choice(
        ui,
        at(0.0, CHECK_Y),
        "Initialize all submodules",
        state.form.submodules,
        false,
        "clone-submodules",
    );
    if submodules.clicked() {
        state.form.submodules = !state.form.submodules;
    }
    let history = choice(
        ui,
        at(CHECK_SECOND_X, CHECK_Y),
        "Download full history",
        state.form.full_history,
        false,
        "clone-full-history",
    );
    if history.clicked() {
        state.form.full_history = !state.form.full_history;
    }
    // 6. The preview line: where the clone will go; a node of its own, absent while there is nothing to show.
    if !target_text.is_empty() {
        let line = rect(0.0, TARGET_Y, CONTENT_WIDTH, TARGET_LINE);
        let node = ui.interact(line, ui.id().with("clone-target"), egui::Sense::hover());
        tag(ui.ctx(), &node, Some("clone-target"));
        name(ui.ctx(), &node, &target_text);
        ui.painter().text(
            at(0.0, TARGET_Y + TARGET_LINE / 2.0 + TEXT_NUDGE_Y),
            Align2::LEFT_CENTER,
            &target_text,
            text,
            d.label_2,
        );
    }
    // 7. The error line under the body.
    if let Some(message) = &state.form.error {
        let top = CONTENT_HEIGHT + if target_text.is_empty() { 0.0 } else { TARGET_LINE } + ERROR_GAP;
        let line = rect(0.0, top, CONTENT_WIDTH, ERROR_LINE);
        let node = ui.interact(line, ui.id().with("clone-error"), egui::Sense::hover());
        tag(ui.ctx(), &node, Some("clone-error"));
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

    fn form(from: &str, to: &str) -> CloneForm {
        let mut f = CloneForm::default();
        f.set_from(from);
        f.to = to.to_owned();
        f
    }

    /// Spec `CloneDialog` (`basename(from).replace(/\.git$/, "")`): the source's own name is the suggested folder.
    #[test]
    fn the_source_suggests_the_folder_name() {
        assert_eq!(suggested_subdirectory("https://host/team/app.git"), "app");
        assert_eq!(suggested_subdirectory("/srv/repos/app/"), "app");
        assert_eq!(suggested_subdirectory("git@host:team/tool"), "tool");
        assert_eq!(suggested_subdirectory(""), "");
        // Only a final `.git` goes.
        assert_eq!(suggested_subdirectory("/x/my.github.io"), "my.github.io");
    }

    /// Spec (`browse(setFrom)` / `browse(setTo)`): a picked folder replaces what the box held; the source's pick suggests the folder name
    /// like typing it does, the destination's does not touch the subdirectory.
    #[test]
    fn a_picked_folder_goes_into_its_box() {
        let mut state = CloneState::default();
        set_browsed(&mut state, BrowseField::CloneFrom, "/srv/team/tool.git");
        assert_eq!(state.form.from, "/srv/team/tool.git");
        assert_eq!(state.form.subdirectory, "tool");
        set_browsed(&mut state, BrowseField::CloneTo, "/work");
        assert_eq!(state.form.to, "/work");
        assert_eq!(state.form.target(), "/work/tool");
        // A second pick replaces the first; a subdirectory the user typed stays.
        state.form.set_subdirectory("mine");
        set_browsed(&mut state, BrowseField::CloneFrom, "/srv/other");
        assert_eq!(state.form.from, "/srv/other");
        assert_eq!(state.form.subdirectory, "mine");
    }

    /// Spec (`ui.operations.run(`Clone ${from.trim()}`, ...)`): the operation is named after the trimmed source.
    #[test]
    fn the_operation_is_named_after_the_trimmed_source() {
        assert_eq!(clone_label("  /srv/a.git "), "Clone /srv/a.git");
        assert_eq!(clone_label("https://h/x.git"), "Clone https://h/x.git");
    }

    /// Spec: the suggestion follows the source until the user types a subdirectory of their own; then it stays.
    #[test]
    fn a_typed_subdirectory_stops_following_the_source() {
        let mut f = form("/srv/one.git", "/work");
        assert_eq!(f.subdirectory, "one");
        f.set_subdirectory("mine");
        f.set_from("/srv/two.git");
        assert_eq!(f.subdirectory, "mine");
        assert_eq!(f.target(), "/work/mine");
    }

    /// Spec: Clone needs a source and a destination (blank ones count as missing); Enter then says what is missing and runs nothing.
    #[test]
    fn clone_needs_a_source_and_a_destination() {
        assert!(!CloneForm::default().clone_enabled());
        assert!(!form("/srv/a.git", "  ").clone_enabled());
        assert!(!form("  ", "/work").clone_enabled());
        assert!(form("/srv/a.git", "/work").clone_enabled());
        assert_eq!(
            CloneForm::default().submit(),
            Err("Specify the repository to clone and a destination folder.".to_owned())
        );
    }

    /// Spec `submit()`: the parameters of `remote.clone`: trimmed source, the joined target, bare and submodules always, the branch only
    /// when typed, depth 1 only without the full history; the new repository is opened afterwards.
    #[test]
    fn the_parameters_follow_the_form() {
        let plain = form(" /srv/a.git ", "/work").submit().unwrap();
        assert_eq!(
            plain,
            json!({ "from": "/srv/a.git", "to": "/work/a", "bare": false, "initSubmodules": true, "open": true })
        );
        let mut f = form("/srv/a.git", "/work/");
        f.bare = true;
        f.submodules = false;
        f.full_history = false;
        f.branch = " dev ".to_owned();
        assert_eq!(
            f.submit().unwrap(),
            json!({ "from": "/srv/a.git", "to": "/work/a", "bare": true, "initSubmodules": false, "open": true, "branch": "dev", "depth": 1 })
        );
    }

    /// Both options start on, as in the original; the preview line and the error line make the body taller.
    #[test]
    fn the_options_start_on_and_the_lines_make_the_body_taller() {
        let f = CloneForm::default();
        assert!(f.submodules && f.full_history && !f.bare);
        assert_eq!(content_height(false, false), 387.5);
        assert_eq!(content_height(true, false), 387.5 + 18.0);
        assert_eq!(content_height(true, true), 387.5 + 18.0 + 8.0 + 16.0);
    }
}
