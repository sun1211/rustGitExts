//! The Submodules dialog and the Add submodule sheet (spec: `dialogs/repo-tools-dialogs.tsx` `SubmodulesDialog`, `AddSubmoduleDialog`; the
//! rules are `.two-pane`, `.submodule-status-dot`, `.inline-row` of `mac.css` and `styles.css`, `.ui-list`, `.ui-groupbox`, `.ui-form-row`
//! of `skins/mac.css`).
//!
//! The dialog is a 860 x 480 panel: on the left the submodules of the repository (a status dot, the name and the state in brackets) and
//! the "Add submodule" button; on the right the read-only details of the chosen one and, under a rule, the four buttons Synchronize,
//! Update, Pull and Remove. Each button runs git in the process window over the dialog and shows git's refusal in the red box under the
//! panes. Remove asks first.
//!
//! Every position below is relative to the body's content corner and comes from the original's own markup under its CSS, measured in
//! headless Chromium (860 x 480 panel, 834 x 359 content: the body has no scrollbar while the content fits): there is no reference
//! picture of this dialog. The panel is the kit's modal one, fixed in size (the original's is resizable): the deviation every panel of
//! this app has.
//!
//! Not built (recorded in `parity/STATUS.md`): the skeleton rows while the list loads (the list shows what the overview already has),
//! the dialog being a window the app stays usable under.

use egui::{Align2, Context, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};
use gx_feature_operations::OperationsState;
use gx_feature_refs::RefsState;
use gx_git_model::models::{Submodule, SubmoduleState};
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{text_box_hinted, text_box_readonly, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{native_button_at, NativeButton, Tone, DIALOG_LABEL_DY, TEXT_NUDGE_Y};
use gx_ui_kit::widgets::panel::{show_panel, PanelSpec};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::confirm_dialog::{Answer, Asking, ConfirmState, Confirmation};
use crate::operation_dialog::{
    caption, error_box, error_height, Ended, Run, BODY_GAP, CAPTION_GAP, CAPTION_LINE,
};
use crate::process_sheet::{self, SheetState};
use crate::Intent;

/// The panel (`width={860} height={480}`), the body's 12 px padding and the content in it.
const WIDTH: f32 = 860.0;
const HEIGHT: f32 = 480.0;
const PAD: f32 = 12.0;
const CONTENT_WIDTH: f32 = 834.0;
const CONTENT_HEIGHT: f32 = 359.0;
const DIALOG_ID: &str = "submodules-dialog";
/// The left column (`.two-pane-left { width: 300px }`): the list fills it down to the button, 4 px above the bottom button.
const LIST: (f32, f32, f32, f32) = (0.0, 0.0, 300.0, 323.0);
const ITEM_HEIGHT: f32 = 30.0;
const ADD: (f32, f32, f32, f32) = (0.0, 327.0, 300.0, 32.0);
/// The right column starts 10 px after the left (`.two-pane { gap: 10px }`) and takes the rest.
const RIGHT_X: f32 = 310.0;
const RIGHT_WIDTH: f32 = 524.0;
/// The details group: the rule 10 px down (`margin: 10px 0 4px`), the legend under it, then five rows 24 px high, 27 px apart.
const RULE_Y: f32 = 10.0;
const LEGEND_Y: f32 = 19.0;
const FIRST_ROW_Y: f32 = 42.55;
const ROW_STEP: f32 = 27.0;
/// The label column ends 167.67 px in (right-aligned) and the box starts 10 px after it.
const LABEL_RIGHT: f32 = 167.67;
const FIELD_X: f32 = 177.67;
const FIELD_WIDTH: f32 = 346.33;
/// The action row: a rule (`.inline-row { border-top }`), 8 px, then the buttons 8 px apart.
const ACTIONS_RULE_Y: f32 = 195.55;
const ACTIONS_Y: f32 = 204.55;
const ACTION_GAP: f32 = 8.0;
const BUTTON_HEIGHT: f32 = 32.0;
/// A list row's text: the dot 10 px in, the name after a gap as wide as a space.
const DOT_X: f32 = 10.0;
const DOT_SIZE: f32 = 7.0;
const DOT_GAP: f32 = 2.0;
const ITEM_FONT: f32 = 12.5;
/// The sheet (`width={560}`); the body is that less the borders and the 20 px sides.
const ADD_WIDTH: f32 = 560.0;
const ADD_BODY_WIDTH: f32 = ADD_WIDTH - 42.0;
const ADD_ID: &str = "add-submodule-dialog";
/// Names the question before Remove, to tell its answer from any other's.
const TOKEN: &str = "submodules-dialog";

/// `({entry.state})`: the state as its own word.
pub fn state_text(state: SubmoduleState) -> &'static str {
    match state {
        SubmoduleState::NotInitialized => "not-initialized",
        SubmoduleState::UpToDate => "up-to-date",
        SubmoduleState::DifferentCommit => "different-commit",
        SubmoduleState::MergeConflicts => "merge-conflicts",
    }
}

/// The selection after the list was read: the chosen submodule if it is still there, else the first one.
pub fn selection_after_reload(paths: &[&str], current: Option<&str>) -> Option<String> {
    // 1. A submodule that still exists keeps the selection.
    if let Some(current) = current.filter(|c| paths.contains(c)) {
        return Some(current.to_owned());
    }
    // 2. Otherwise the first one (nothing when there is none).
    paths.first().map(|p| (*p).to_owned())
}

/// `submoduleLocalPath`: the folder a submodule is added to: what the user typed, else the repository's own name.
pub fn local_path(local: &str, remote: &str) -> String {
    // 1. Typed text wins.
    let typed = local.trim();
    if !typed.is_empty() {
        return typed.to_owned();
    }
    // 2. `remote.replace(/\.git$/, "")` cuts a `.git` at the very end only; `basename` then cuts trailing slashes and keeps what follows
    //    the last `/` or `\`.
    let without = remote.strip_suffix(".git").unwrap_or(remote);
    let trimmed = without.trim_end_matches(['/', '\\']);
    trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed).to_owned()
}

/// The command of the Add sheet: `addSubmodule(remote.trim(), submoduleLocalPath(local, remote), emptyToUndefined(branch))`.
pub fn add_params(remote: &str, local: &str, branch: &str) -> Value {
    let mut params = json!({
        "action": "addSubmodule",
        "remotePath": remote.trim(),
        "localPath": local_path(local, remote),
    });
    // An empty branch is no branch.
    let branch = branch.trim();
    if !branch.is_empty() {
        params["branch"] = json!(branch);
    }
    params
}

/// `okDisabled={remote.trim().length === 0}`.
pub fn can_add(remote: &str) -> bool {
    !remote.trim().is_empty()
}

/// `syncSubmodules(name)`: `git submodule sync` for one submodule, or for every one when no name is given.
pub fn sync_params(name: Option<&str>) -> Value {
    let mut params = json!({ "action": "syncSubmodules" });
    if let Some(name) = name {
        params["name"] = json!(name);
    }
    params
}

/// `updateSubmodules(paths, { remote })`: `git submodule update --init` on those paths (all of them when none), with `--remote` for Pull.
pub fn update_params(paths: &[String], remote: bool) -> Value {
    let mut params = json!({ "action": "updateSubmodules", "paths": paths });
    if remote {
        params["remote"] = json!(true);
    }
    params
}

/// `removeSubmodule(path)`.
pub fn remove_params(path: &str) -> Value {
    json!({ "action": "removeSubmodule", "path": path })
}

/// The question before Remove (`confirm`); no setting turns it off.
pub fn remove_question(path: &str) -> Confirmation {
    Confirmation {
        question: format!("Remove submodule \"{path}\"?"),
        message: "Its working tree is deleted from disk. This cannot be undone.".to_owned(),
        ok_label: "Remove Submodule".to_owned(),
        cancel_label: "Cancel".to_owned(),
        danger: true,
        asking: Asking::Always,
        on_ok: Vec::new(),
        token: Some(TOKEN),
    }
}

/// The buttons under the details.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Synchronize,
    Update,
    Pull,
    Remove,
}

impl Button {
    /// The operation's title in the process window.
    pub fn title(self, path: &str) -> String {
        match self {
            Button::Synchronize => "Synchronize".to_owned(),
            Button::Update => "Update submodule".to_owned(),
            Button::Pull => "Pull submodule".to_owned(),
            Button::Remove => format!("Remove {path}"),
        }
    }
}

/// The command a button sends for `submodule`.
fn command_of(button: Button, submodule: &Submodule) -> Value {
    let path = submodule.path.as_str();
    match button {
        Button::Synchronize => sync_params(Some(&submodule.name)),
        Button::Update => update_params(&[path.to_owned()], false),
        Button::Pull => update_params(&[path.to_owned()], true),
        Button::Remove => remove_params(path),
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// the Submodules dialog
// ---------------------------------------------------------------------------------------------------------------------------------

/// What the dialog keeps between frames.
#[derive(Clone, Debug)]
pub struct SubmodulesState {
    /// The chosen submodule's path; read against the list every frame (`selection_after_reload`).
    selected: Option<String>,
    /// git's words, kept until the next button.
    error: Option<String>,
    /// The operation a button started.
    run: Run,
    /// The Remove question is open for this path.
    asking: Option<String>,
}

impl Default for SubmodulesState {
    fn default() -> Self {
        Self::new()
    }
}

impl SubmodulesState {
    /// A dialog just opened: nothing chosen yet, the list not read yet.
    pub fn new() -> Self {
        Self {
            selected: None,
            error: None,
            run: Run::default(),
            asking: None,
        }
    }

    /// Whether a button's operation is going (the buttons wait for it).
    fn busy(&self) -> bool {
        self.run.is_busy() || self.asking.is_some()
    }
}

/// A press in the dialog, applied once the panel was drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    Pick(String),
    Press(Button),
    Add,
}

/// Whether a git operation of the session is going (`useOperationsBusy().busy`): the buttons wait for it.
pub(crate) fn operations_busy(view: &ReadView<'_>, session: SessionId) -> bool {
    view.session::<OperationsState>(session)
        .is_some_and(|ops| !ops.running().is_empty())
}

/// The submodules the overview lists, in its order.
fn read_list(view: &ReadView<'_>, session: SessionId) -> Vec<Submodule> {
    view.session::<RefsState>(session)
        .and_then(RefsState::overview)
        .map(|o| o.submodules.clone())
        .unwrap_or_default()
}

/// Sends `button`'s command for `submodule` and shows git's output over the dialog (`act`).
#[allow(clippy::too_many_arguments)]
fn act(
    st: &mut SubmodulesState,
    button: Button,
    submodule: &Submodule,
    view: &ReadView<'_>,
    session: SessionId,
    sheet: &mut SheetState,
    out: &mut Vec<Intent>,
) {
    // 1. A second press while a git operation still runs does nothing.
    if operations_busy(view, session) {
        return;
    }
    // 2. The words of the last refusal go; the operation shows its output in the process window over this dialog.
    st.error = None;
    process_sheet::begin_above_dialogs(sheet, view, session, &button.title(submodule.path.as_str()));
    out.push(Intent::Run {
        id: "repoTools.git".to_owned(),
        params: command_of(button, submodule),
        repo: Some(session.0),
    });
    st.run.start(view, session);
}

/// Draws the dialog when it is open and applies what was done. Close, the close control, Escape and Enter close it (`onSubmit`).
/// Returns true when "Add submodule" was pressed: the host opens the sheet.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<SubmodulesState>,
    sheet: &mut SheetState,
    confirm: &mut ConfirmState,
    covered_by_add: bool,
    out: &mut Vec<Intent>,
) -> bool {
    let Some(mut st) = slot.take() else {
        return false;
    };
    // 0. An operation of this dialog ended: git's refusal shows. The list needs no read of its own: core reads the refs again when a
    //    command changed the repository (`RepoChanged`), which is where the original's `reload()` after `act` was needed.
    if let Some(Ended::Failed(words)) = st.run.settle(view, session) {
        st.error = Some(words.trim().to_owned());
    }
    let list = read_list(view, session);
    let paths: Vec<&str> = list.iter().map(|m| m.path.as_str()).collect();
    st.selected = selection_after_reload(&paths, st.selected.as_deref());
    // 1. The answer to the Remove question: yes removes the submodule that was asked about.
    match confirm.take_answer(TOKEN) {
        Some(Answer::Yes) => {
            if let Some(path) = st.asking.take() {
                if let Some(submodule) = list.iter().find(|m| m.path.as_str() == path) {
                    act(&mut st, Button::Remove, submodule, view, session, sheet, out);
                }
            }
        }
        Some(Answer::No) => st.asking = None,
        None => {}
    }
    let running = st.busy() || operations_busy(view, session);
    // A question or the process window opened from here, or the Add sheet, lies above the dialog: it has the keys.
    let covered = st.asking.is_some() || sheet.is_open() || covered_by_add;
    let buttons = [FooterButton {
        label: "Close",
        test_id: "dialog-ok",
        primary: true,
        enabled: true,
    }];
    let spec = PanelSpec {
        test_id: DIALOG_ID,
        title: "Submodules",
        icon: "folder-git-2",
        width: WIDTH,
        height: HEIGHT,
        buttons: &buttons,
        keys: !covered,
        plain_body: true,
        footer_strip: None,
        over_dialog: false,
        covered,
    };
    let mut actions = Vec::new();
    let selected = st.selected.clone();
    let error = st.error.clone();
    let outcome = show_panel(ctx, &spec, |ui| {
        draw_body(
            ui,
            &list,
            selected.as_deref(),
            running,
            error.as_deref(),
            &mut actions,
        )
    });
    if outcome.close || outcome.escape || outcome.enter || outcome.pressed.as_deref() == Some("dialog-ok") {
        return false;
    }
    // 2. The presses.
    let mut add = false;
    for action in actions {
        match action {
            Action::Pick(path) => st.selected = Some(path),
            Action::Add => add = true,
            Action::Press(Button::Remove) => {
                // `remove`: nothing chosen, or an operation still running, does nothing; otherwise it asks first.
                if let Some(path) = st.selected.clone().filter(|_| !running) {
                    st.asking = Some(path.clone());
                    confirm.ask(remove_question(&path));
                }
            }
            Action::Press(button) => {
                if let Some(submodule) = st
                    .selected
                    .as_deref()
                    .and_then(|path| list.iter().find(|m| m.path.as_str() == path))
                {
                    act(&mut st, button, submodule, view, session, sheet, out);
                }
            }
        }
    }
    *slot = Some(st);
    add
}

/// Text with its left edge and vertical middle at `at`.
pub(crate) fn text_left(ui: &Ui, at: Pos2, text: &str, size: f32, weight: u16, color: egui::Color32) {
    ui.painter().text(
        Pos2::new(at.x, at.y + TEXT_NUDGE_Y),
        Align2::LEFT_CENTER,
        text,
        FontId::new(size, weight_family(weight)),
        color,
    );
}

/// The content: the two panes, and git's words under them. The body scrolls when they make it taller than the panel (the original's
/// body does, with the panes at 100 % of its height).
fn draw_body(
    ui: &mut Ui,
    list: &[Submodule],
    selected: Option<&str>,
    running: bool,
    error: Option<&str>,
    actions: &mut Vec<Action>,
) {
    let used = 2.0 * PAD + CONTENT_HEIGHT + error_height(ui, CONTENT_WIDTH, error);
    egui::ScrollArea::vertical()
        .id_salt("submodules-scroll")
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            let o = ui.cursor().min + Vec2::splat(PAD);
            draw_left(ui, o, list, selected, running, actions);
            draw_right(ui, o, list, selected, running, actions);
            error_box(ui, Pos2::new(o.x, o.y + CONTENT_HEIGHT), CONTENT_WIDTH, error);
            ui.allocate_space(Vec2::new(WIDTH - 2.0, used));
        });
}

/// The left column: the list in a framed card, one row of 30 px per submodule, and the "Add submodule" button under it.
fn draw_left(
    ui: &mut Ui,
    o: Pos2,
    list: &[Submodule],
    selected: Option<&str>,
    running: bool,
    actions: &mut Vec<Action>,
) {
    let d = Design::of(ui.visuals().dark_mode);
    let rect = |(x, y, w, h): (f32, f32, f32, f32)| {
        Rect::from_min_size(Pos2::new(o.x + x, o.y + y), Vec2::new(w, h))
    };
    // 1. The card: the content colour, a 1 px rule, 8 px corners.
    let frame = rect(LIST);
    ui.painter().rect_filled(frame, CornerRadius::same(8), d.content);
    ui.painter().rect_stroke(
        frame,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, d.separator),
        StrokeKind::Inside,
    );
    let node = ui.interact(frame, ui.id().with("submodule-list"), egui::Sense::hover());
    tag(ui.ctx(), &node, Some("submodule-list"));
    name(ui.ctx(), &node, "Submodules");
    // 2. Nothing to list: the original's sentence (`.ui-list-empty`: 10 px padding, 12 px).
    if list.is_empty() {
        text_left(
            ui,
            Pos2::new(frame.min.x + 11.0, frame.min.y + 18.0),
            "No submodules.",
            12.0,
            400,
            d.label_2,
        );
    }
    // 3. The rows: a status dot, the name, the state in brackets.
    for (index, submodule) in list.iter().enumerate() {
        let item = Rect::from_min_size(
            Pos2::new(frame.min.x + 1.0, frame.min.y + 1.0 + ITEM_HEIGHT * index as f32),
            Vec2::new(frame.width() - 2.0, ITEM_HEIGHT),
        );
        let path = submodule.path.as_str();
        let response = ui.interact(item, ui.id().with(("submodule-item", path)), egui::Sense::click());
        gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::ListBoxOption);
        if selected == Some(path) {
            ui.painter()
                .rect_filled(item, CornerRadius::same(6), d.selection_tint);
        } else if response.hovered() {
            ui.painter()
                .rect_filled(item, CornerRadius::same(6), d.control_hover);
        }
        draw_item(ui, &d, item, submodule);
        tag(ui.ctx(), &response, Some(&format!("submodule-item:{path}")));
        name(
            ui.ctx(),
            &response,
            &format!("{} ({})", submodule.name, state_text(submodule.state)),
        );
        if response.clicked() {
            actions.push(Action::Pick(path.to_owned()));
        }
    }
    // 4. "Add submodule", the width of the column.
    if dialog_button(
        ui,
        rect(ADD),
        "Add submodule",
        None,
        Tone::Default,
        !running,
        "submodule-add",
    ) {
        actions.push(Action::Add);
    }
}

/// One row's content: the dot (the warning colour while the submodule's own tree has changes), a gap, the name, a space, the muted state.
fn draw_item(ui: &Ui, d: &Design, item: Rect, submodule: &Submodule) {
    let dot_colour = if submodule.is_dirty { d.warning } else { d.success };
    let centre = item.center().y;
    ui.painter().circle_filled(
        Pos2::new(item.min.x + DOT_X + DOT_SIZE / 2.0, centre + 0.06),
        DOT_SIZE / 2.0,
        dot_colour,
    );
    // The text follows the dot's margin and a space (`<dot/> {name} <span>(state)</span>`).
    let font = FontId::new(ITEM_FONT, weight_family(400));
    let width_of = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), d.label)
            .size()
            .x
    };
    let space = width_of(" ");
    let name_x = item.min.x + DOT_X + DOT_SIZE + DOT_GAP + space;
    text_left(
        ui,
        Pos2::new(name_x, centre),
        &submodule.name,
        ITEM_FONT,
        400,
        d.label,
    );
    let state_x = name_x + width_of(&submodule.name) + space;
    let state = format!("({})", state_text(submodule.state));
    text_left(ui, Pos2::new(state_x, centre), &state, ITEM_FONT, 400, d.label_2);
}

/// The right column: the "Details" group with five read-only rows, a rule, and the four buttons.
fn draw_right(
    ui: &mut Ui,
    o: Pos2,
    list: &[Submodule],
    selected: Option<&str>,
    running: bool,
    actions: &mut Vec<Action>,
) {
    let d = Design::of(ui.visuals().dark_mode);
    let x = o.x + RIGHT_X;
    let current = selected.and_then(|path| list.iter().find(|m| m.path.as_str() == path));
    // 1. The group: its rule, then the legend.
    ui.painter().hline(
        x..=x + RIGHT_WIDTH,
        o.y + RULE_Y + 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    text_left(
        ui,
        Pos2::new(x, o.y + LEGEND_Y + 8.4),
        "Details",
        13.0,
        600,
        d.label,
    );
    let legend = Rect::from_min_size(Pos2::new(x, o.y + LEGEND_Y), Vec2::new(RIGHT_WIDTH, 23.55));
    let node = ui.interact(legend, ui.id().with("submodule-group"), egui::Sense::hover());
    tag(ui.ctx(), &node, Some("submodule-group"));
    name(ui.ctx(), &node, "Details");
    // 2. The rows: a right-aligned caption (13 px) and a read-only box, 24 px high.
    let rows: [(&str, &str, String); 5] = [
        (
            "Name",
            "submodule-name",
            current.map(|m| m.name.clone()).unwrap_or_default(),
        ),
        (
            "Remote path",
            "submodule-url",
            current.and_then(|m| m.url.clone()).unwrap_or_default(),
        ),
        (
            "Local path",
            "submodule-path",
            current.map(|m| m.path.as_str().to_owned()).unwrap_or_default(),
        ),
        (
            "Commit",
            "submodule-commit",
            current
                .map(|m| m.commit_id.as_str().to_owned())
                .unwrap_or_default(),
        ),
        (
            "Status",
            "submodule-status",
            current
                .map(|m| state_text(m.state).to_owned())
                .unwrap_or_default(),
        ),
    ];
    for (index, (label, id, value)) in rows.iter().enumerate() {
        let top = o.y + FIRST_ROW_Y + ROW_STEP * index as f32;
        ui.painter().text(
            Pos2::new(x + LABEL_RIGHT, top + FIELD_HEIGHT / 2.0 + TEXT_NUDGE_Y),
            Align2::RIGHT_CENTER,
            *label,
            FontId::new(13.0, weight_family(400)),
            d.label,
        );
        let field = Rect::from_min_size(Pos2::new(x + FIELD_X, top), Vec2::new(FIELD_WIDTH, FIELD_HEIGHT));
        text_box_readonly(ui, field, value, Some(id));
    }
    // 3. The action row: a rule, then Synchronize, Update, Pull and Remove, 8 px apart, waiting for an operation that runs.
    ui.painter().hline(
        x..=x + RIGHT_WIDTH,
        o.y + ACTIONS_RULE_Y + 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    let enabled = current.is_some() && !running;
    let buttons: [(Button, &str, Option<&str>, Tone, &str); 4] = [
        (
            Button::Synchronize,
            "Synchronize",
            Some("refresh-cw"),
            Tone::Default,
            "submodule-sync",
        ),
        (
            Button::Update,
            "Update",
            Some("download"),
            Tone::Default,
            "submodule-update",
        ),
        (
            Button::Pull,
            "Pull",
            Some("pull"),
            Tone::Default,
            "submodule-pull",
        ),
        (Button::Remove, "Remove", None, Tone::Danger, "submodule-remove"),
    ];
    let mut left = x;
    for (button, label, icon, tone, id) in buttons {
        let spec = action_spec(label, icon, tone, enabled, id);
        let width = gx_ui_kit::widgets::native::button_auto_width(ui, &spec);
        let rect = Rect::from_min_size(Pos2::new(left, o.y + ACTIONS_Y), Vec2::new(width, BUTTON_HEIGHT));
        if native_button_at(
            ui,
            rect,
            &NativeButton {
                width: Some(width),
                ..spec
            },
        )
        .clicked()
        {
            actions.push(Action::Press(button));
        }
        left += width + ACTION_GAP;
    }
}

/// A 14 px / weight 500 dialog button that sizes to its content (`padding: 0 14px`, 6 px between the icon and the label).
pub(crate) fn action_spec<'a>(
    label: &'a str,
    icon: Option<&'a str>,
    tone: Tone,
    enabled: bool,
    id: &'a str,
) -> NativeButton<'a> {
    NativeButton {
        label: Some(label),
        icon,
        icon_size: 16.0,
        tone,
        height: BUTTON_HEIGHT,
        font_size: 14.0,
        padding_x: 14.0,
        gap: 6.0,
        label_dy: DIALOG_LABEL_DY,
        enabled,
        test_id: Some(id),
        ..NativeButton::default()
    }
}

/// A button of a given rectangle; true when pressed.
pub(crate) fn dialog_button(
    ui: &mut Ui,
    rect: Rect,
    label: &str,
    icon: Option<&str>,
    tone: Tone,
    enabled: bool,
    id: &str,
) -> bool {
    let spec = action_spec(label, icon, tone, enabled, id);
    native_button_at(
        ui,
        rect,
        &NativeButton {
            width: Some(rect.width()),
            ..spec
        },
    )
    .clicked()
}

// ---------------------------------------------------------------------------------------------------------------------------------
// the Add submodule sheet
// ---------------------------------------------------------------------------------------------------------------------------------

/// The sheet's fields and what is going on.
#[derive(Clone, Debug)]
pub struct AddState {
    remote: String,
    local: String,
    branch: String,
    run: Run,
    /// Git's words, in the red box.
    error: Option<String>,
    /// The first frames: the remote box asks for the keyboard until it has it (`autoFocus`).
    opening: bool,
}

impl Default for AddState {
    fn default() -> Self {
        Self::new()
    }
}

impl AddState {
    /// A sheet just opened: the boxes empty, the first one asking for the keyboard.
    pub fn new() -> Self {
        Self {
            remote: String::new(),
            local: String::new(),
            branch: String::new(),
            run: Run::default(),
            error: None,
            opening: true,
        }
    }
}

/// Draws the Add submodule sheet (if open) and sends what it was asked to do. The sheet closes by Cancel, Escape or a successful add.
pub fn show_add(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<AddState>,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    // 1. The operation it sent ended: success closes the sheet, git's refusal stays in the red box with the fields kept.
    match st.run.settle(view, session) {
        Some(Ended::Succeeded) => return,
        Some(Ended::Failed(words)) => st.error = Some(words),
        None => {}
    }
    let busy = st.run.is_busy();
    let can = can_add(&st.remote) && !busy;
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Add",
            test_id: "dialog-ok",
            primary: true,
            enabled: can,
        },
    ];
    let spec = SheetSpec {
        test_id: ADD_ID,
        title: "Add submodule",
        icon: "folder-plus",
        tint: Tint::Accent,
        width: ADD_WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: true,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw_add(ui, &mut st));
    // 2. Cancel, Escape and the close control close it; Add and Enter send it.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return;
    }
    if (pressed == Some("dialog-ok") || outcome.enter) && can {
        st.error = None;
        out.push(Intent::Run {
            id: "repoTools.git".to_owned(),
            params: add_params(&st.remote, &st.local, &st.branch),
            repo: Some(session.0),
        });
        st.run.start(view, session);
    }
    *slot = Some(st);
}

/// The three captioned boxes and git's words.
fn draw_add(ui: &mut Ui, st: &mut AddState) {
    let origin = ui.cursor().min;
    let at = |y: f32| Pos2::new(origin.x, origin.y + y);
    let mut y = 0.0;
    let fields: [(&str, &str, &str); 3] = [
        ("Path to submodule", "submodule-remote", "remote"),
        ("Local path", "submodule-local", "local"),
        ("Branch", "submodule-branch", "branch"),
    ];
    for (index, (label, id, which)) in fields.iter().enumerate() {
        // The rows stack 12 px apart (`.ui-dialog-sheet .ui-dialog-body { gap: 12px }`): the caption, 4 px, the box.
        if index > 0 {
            y += BODY_GAP;
        }
        caption(ui, at(y), ADD_BODY_WIDTH, label);
        let rect = Rect::from_min_size(
            at(y + CAPTION_LINE + CAPTION_GAP),
            Vec2::new(ADD_BODY_WIDTH, FIELD_HEIGHT),
        );
        let text = match *which {
            "remote" => &mut st.remote,
            "local" => &mut st.local,
            _ => &mut st.branch,
        };
        let response = text_box_hinted(ui, rect, text, true, Some(id), "");
        // The first box asks for the keyboard until it has it (`autoFocus`).
        if index == 0 && st.opening {
            if response.has_focus() {
                st.opening = false;
            } else {
                response.request_focus();
            }
        }
        y += CAPTION_LINE + CAPTION_GAP + FIELD_HEIGHT;
    }
    // The operation's words (`OperationDialog`'s `ErrorBox`).
    let height = error_box(ui, at(y + BODY_GAP), ADD_BODY_WIDTH, st.error.as_deref());
    if height > 0.0 {
        y += BODY_GAP + height;
    }
    ui.allocate_space(Vec2::new(ADD_BODY_WIDTH, y));
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_git_model::models::SubmoduleState;
    use serde_json::json;

    /// `({entry.state})`: the state is shown as its own word (`SubmoduleState` is a string union of these four).
    #[test]
    fn a_state_is_shown_as_its_own_word() {
        assert_eq!(state_text(SubmoduleState::NotInitialized), "not-initialized");
        assert_eq!(state_text(SubmoduleState::UpToDate), "up-to-date");
        assert_eq!(state_text(SubmoduleState::DifferentCommit), "different-commit");
        assert_eq!(state_text(SubmoduleState::MergeConflicts), "merge-conflicts");
    }

    /// `setSelected(list.some(entry => entry.path === current) ? current : list[0]?.path)`.
    #[test]
    fn a_reload_keeps_the_selection_that_still_exists_else_takes_the_first() {
        let paths = ["a", "b/c", "d"];
        assert_eq!(
            selection_after_reload(&paths, Some("b/c")),
            Some("b/c".to_owned())
        );
        assert_eq!(selection_after_reload(&paths, Some("gone")), Some("a".to_owned()));
        assert_eq!(selection_after_reload(&paths, None), Some("a".to_owned()));
        assert_eq!(selection_after_reload(&[], Some("a")), None);
    }

    /// `submoduleLocalPath`: what the user typed (trimmed), else the repository's own name: the last part of the remote without a
    /// trailing `.git` and without trailing slashes.
    #[test]
    fn the_local_path_is_what_was_typed_else_the_remotes_own_name() {
        assert_eq!(local_path("  vendor/sub  ", "/x/y.git"), "vendor/sub");
        assert_eq!(local_path("", "/srv/repos/lib.git"), "lib");
        assert_eq!(local_path("   ", "https://host/team/tool"), "tool");
        // `.git` is cut before the slashes are: a remote ending in `.git/` keeps its `.git`.
        assert_eq!(local_path("", "/srv/repos/lib.git/"), "lib.git");
        assert_eq!(local_path("", "C:\\work\\win.git"), "win");
        assert_eq!(local_path("", "lonely"), "lonely");
    }

    /// `addSubmodule(remote.trim(), submoduleLocalPath(local, remote), emptyToUndefined(branch))`.
    #[test]
    fn the_add_command_trims_the_remote_and_leaves_an_empty_branch_out() {
        assert_eq!(
            add_params("  /x/y.git", "", ""),
            json!({ "action": "addSubmodule", "remotePath": "/x/y.git", "localPath": "y" })
        );
        // Inherited: the folder name comes from the remote as typed, so a trailing blank keeps its `.git` (the original's
        // `submoduleLocalPath(local, remote)` is given the untrimmed text).
        assert_eq!(add_params("/x/y.git ", "", "")["localPath"], json!("y.git "));
        assert_eq!(
            add_params("/x/y.git", "vendor/y", "  main "),
            json!({ "action": "addSubmodule", "remotePath": "/x/y.git", "localPath": "vendor/y", "branch": "main" })
        );
    }

    /// `okDisabled={remote.trim().length === 0}`.
    #[test]
    fn add_waits_for_a_remote() {
        assert!(!can_add(""));
        assert!(!can_add("   "));
        assert!(can_add(" x "));
    }

    /// The four commands of the buttons: `syncSubmodules(name)`, `updateSubmodules(paths)` and with `{ remote: true }` (Pull),
    /// `removeSubmodule(path)`.
    #[test]
    fn each_button_sends_its_command() {
        assert_eq!(
            sync_params(Some("sub1")),
            json!({ "action": "syncSubmodules", "name": "sub1" })
        );
        assert_eq!(sync_params(None), json!({ "action": "syncSubmodules" }));
        assert_eq!(
            update_params(&["a".to_owned()], false),
            json!({ "action": "updateSubmodules", "paths": ["a"] })
        );
        // No paths: every submodule (the header's "Update all submodules").
        assert_eq!(
            update_params(&[], false),
            json!({ "action": "updateSubmodules", "paths": [] })
        );
        assert_eq!(
            update_params(&["a".to_owned()], true),
            json!({ "action": "updateSubmodules", "paths": ["a"], "remote": true })
        );
        assert_eq!(
            remove_params("a/b"),
            json!({ "action": "removeSubmodule", "path": "a/b" })
        );
    }

    /// The question before Remove: the original's words, a danger button, no setting turns it off.
    #[test]
    fn remove_asks_first_in_the_originals_words() {
        let q = remove_question("vendor/sub");
        assert_eq!(q.question, "Remove submodule \"vendor/sub\"?");
        assert_eq!(
            q.message,
            "Its working tree is deleted from disk. This cannot be undone."
        );
        assert_eq!(q.ok_label, "Remove Submodule");
        assert!(q.danger);
    }

    /// The operation's title in the process window (`act(title, …)`).
    #[test]
    fn the_process_window_is_titled_for_the_button() {
        assert_eq!(Button::Synchronize.title("x"), "Synchronize");
        assert_eq!(Button::Update.title("x"), "Update submodule");
        assert_eq!(Button::Pull.title("x"), "Pull submodule");
        assert_eq!(Button::Remove.title("vendor/sub"), "Remove vendor/sub");
    }
}
