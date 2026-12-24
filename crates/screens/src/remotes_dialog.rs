//! The Remotes dialog (`dialogs/remote-dialogs.tsx` `RemotesDialog` and `DefaultPullBehavior`): the remotes of the repository with
//! their URLs and colours on one tab, and what a plain `git pull` follows for each branch on the other. "Manage remotes" in the Push
//! and Pull dialogs opens it.
//!
//! Every position below is relative to the body's content corner and comes from the original's own markup under its CSS, measured in
//! Chromium (820 x 480 panel, 782 x 359 content): there is no reference picture of this dialog.
//!
//! Not built (recorded in `parity/STATUS.md`): the toast "Remote saved" / "Default pull behavior saved" (the app has no toast; the form
//! shows the saved remote selected), the spinner on a busy button (the button is disabled), the native colour panel of
//! `<input type="color">` (egui's picker opens under the swatch), the skeleton rows while the overview loads.

use std::collections::VecDeque;

use egui::{Align2, Context, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};
use gx_feature_refs::RefsState;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice, text_box, text_box_hinted, underline_tabs, TabSpec, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{native_button_at, NativeButton, Tone, DIALOG_LABEL_DY, TEXT_NUDGE_Y};
use gx_ui_kit::widgets::panel::{show_panel, PanelSpec};
use gx_ui_kit::widgets::sheet::FooterButton;
use serde_json::{json, Value};

use crate::confirm_dialog::{Answer, Asking, ConfirmState, Confirmation};
use crate::operation_dialog::{error_box, Ended, Run};
use crate::process_sheet::{self, SheetState};
use crate::push_dialog::Tracked;
use crate::Intent;

/// The panel (`width={820} height={480}`) and the content in it (the body's 12 px padding, 24 px on the right for the scrollbar's lane).
const WIDTH: f32 = 820.0;
const HEIGHT: f32 = 480.0;
const CONTENT_WIDTH: f32 = 782.0;
const CONTENT_HEIGHT: f32 = 359.0;
const DIALOG_ID: &str = "remotes-dialog";
/// The tab strip (33 px high) and what is under it: the page starts at 33.
const TABS_HEIGHT: f32 = 33.0;
const LIST: (f32, f32, f32, f32) = (8.0, 41.0, 140.0, 310.0);
const ITEM_HEIGHT: f32 = 30.0;
/// The add and delete buttons (32 px squares, 4 px apart) right of the list.
const SIDE_X: f32 = 156.0;
const SIDE_Y: f32 = 41.0;
const SIDE_STEP: f32 = 36.0;
/// The detail group: its rule at y 51, the legend under it, then the rows.
const DETAIL_X: f32 = 200.0;
const DETAIL_WIDTH: f32 = 574.0;
const RULE_Y: f32 = 51.0;
const LEGEND_Y: f32 = 60.0;
/// The label column ends at x 383.67 and the field starts 10 px after it.
const LABEL_RIGHT: f32 = 383.67;
const FIELD_X: f32 = 393.67;
const FIELD_WIDTH: f32 = 380.33;
const URL_Y: f32 = 85.88;
const NAME_Y: f32 = 115.88;
const SEPARATE_Y: f32 = 147.14;
const PUSH_Y: f32 = 169.42;
/// The colour row (a rule, 8 px, then the swatch and Reset side by side) and the save row (a rule, 8 px, the two buttons).
const COLOR_RULE_Y: f32 = 203.42;
const COLOR_RULE_WIDTH: f32 = 115.48;
const SWATCH: (f32, f32, f32, f32) = (393.67, 217.42, 40.0, 22.0);
const RESET: (f32, f32, f32, f32) = (441.67, 212.42, 67.48, 32.0);
const SAVE_RULE_Y: f32 = 255.42;
const SAVE: (f32, f32, f32, f32) = (200.0, 264.42, 143.42, 32.0);
const PRUNE: (f32, f32, f32, f32) = (351.42, 264.42, 68.8, 32.0);
/// The default-pull table: 766 px wide, a 23.84 px header band and rows of 25.88 px.
const TABLE: (f32, f32, f32) = (8.0, 45.0, 766.0);
const TABLE_EDGE: f32 = 0.5;
const HEADER_HEIGHT: f32 = 23.84;
const ROW_HEIGHT: f32 = 25.88;
const CELL_PAD_X: f32 = 8.0;
/// The three columns' widths for what the original's table gives the demo repository.
const COLUMNS: [(&str, f32); 3] = [
    ("Local branch name", 256.16),
    ("Remote repository", 250.03),
    ("Default merge with", 258.81),
];
/// The row of two boxes and the button under the table: 8 px below it, a rule, 8 px.
const PULL_ROW_GAP: f32 = 8.0;
const PULL_BOX_WIDTH: f32 = 164.0;
const PULL_BOX_GAP: f32 = 8.0;
const PULL_SAVE_WIDTH: f32 = 143.42;
/// The original's message for a save without a name or a URL.
pub const NEEDS_NAME_AND_URL: &str = "A remote needs a name and a URL.";
/// The delete question's token: the dialog is told how it ended.
const TOKEN: &str = "remotes-dialog";

/// A remote as the overview lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteInfo {
    pub name: String,
    pub fetch_url: String,
    pub push_url: Option<String>,
    pub color: Option<String>,
}

/// What the right-hand fields hold (`select`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteForm {
    pub name: String,
    pub fetch_url: String,
    pub separate_push: bool,
    pub push_url: String,
    /// `#rrggbb`; `None` shows the theme's colour and leaves git without one.
    pub color: Option<String>,
}

impl RemoteForm {
    /// The fields of `remote`, or empty ones for a new remote.
    pub fn of(remote: Option<&RemoteInfo>) -> Self {
        // 1. A new remote: empty fields, the box unticked, no colour.
        let Some(remote) = remote else {
            return Self::default();
        };
        // 2. A remote: its fields; the push URL box is ticked when it has a push URL of its own.
        Self {
            name: remote.name.clone(),
            fetch_url: remote.fetch_url.clone(),
            separate_push: remote.push_url.is_some(),
            push_url: remote.push_url.clone().unwrap_or_default(),
            color: remote.color.clone(),
        }
    }
}

/// One command of a save, run in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub command: &'static str,
    pub params: Value,
}

/// The commands "Save changes" runs (`save`): a new remote is added, a renamed one renamed, the URL set, the push URL when the box is
/// ticked and filled, the colour only when it changed. `selected` is the remote being edited (`None` = new), `saved_color` the colour
/// git has for it.
pub fn save_steps(
    selected: Option<&str>,
    saved_color: Option<&str>,
    form: &RemoteForm,
) -> Result<Vec<Step>, String> {
    // 1. A name and a URL are the minimum (`name.trim().length === 0 || fetchUrl.trim().length === 0`).
    let effective = form.name.trim();
    let url = form.fetch_url.trim();
    if effective.is_empty() || url.is_empty() {
        return Err(NEEDS_NAME_AND_URL.to_owned());
    }
    let step = |command: &'static str, params: Value| Step { command, params };
    let mut steps = Vec::new();
    match selected {
        // 2. A new remote is added; an edited one is renamed when its name changed, then its URL is set.
        None => steps.push(step("remote.add", json!({ "name": effective, "url": url }))),
        Some(old) => {
            if old != effective {
                steps.push(step(
                    "remote.rename",
                    json!({ "name": old, "newName": effective }),
                ));
            }
            steps.push(step("remote.setUrl", json!({ "name": effective, "url": url })));
        }
    }
    // 3. The push URL only when its box is ticked and not blank (an unticked box leaves a push URL git has as it is).
    let push = form.push_url.trim();
    if form.separate_push && !push.is_empty() {
        steps.push(step(
            "remote.setUrl",
            json!({ "name": effective, "url": push, "push": true }),
        ));
    }
    // 4. The colour only when it differs from git's (clearing one that was never set would fail); no colour clears it.
    if form.color.as_deref() != saved_color {
        steps.push(step(
            "remote.setColor",
            json!({ "name": effective, "color": form.color }),
        ));
    }
    Ok(steps)
}

/// The group's title: the remote's name, or "Create New Remote".
pub fn group_title(selected: Option<&str>) -> String {
    selected.map_or_else(|| "Create New Remote".to_owned(), str::to_owned)
}

/// The question before a remote is deleted (`remove`); no setting turns it off.
pub fn delete_question(remote: &str) -> Confirmation {
    Confirmation {
        question: format!("Delete remote \"{remote}\"?"),
        message: "Only GitExt's link to it is removed; the repository on the server is not touched."
            .to_owned(),
        ok_label: "Delete Remote".to_owned(),
        cancel_label: "Cancel".to_owned(),
        danger: true,
        asking: Asking::Always,
        on_ok: Vec::new(),
        token: Some(TOKEN),
    }
}

/// One row of the default-pull table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullRow {
    pub local: String,
    pub remote: String,
    pub merge: String,
}

/// The rows of "Default pull behavior": a branch's upstream `origin/main` is shown as the remote before the first slash and the branch
/// after it; a branch without one shows empty cells.
pub fn pull_rows(tracking: &[Tracked]) -> Vec<PullRow> {
    tracking
        .iter()
        .map(|branch| {
            // 1. `origin/feature/x`: the remote is what comes before the first slash, the branch what comes after it.
            let (remote, merge) = branch
                .upstream
                .as_deref()
                .and_then(|upstream| upstream.split_once('/'))
                .unwrap_or_default();
            PullRow {
                local: branch.name.clone(),
                remote: remote.to_owned(),
                merge: merge.to_owned(),
            }
        })
        .collect()
}

/// The command "Save changes" of the default-pull tab runs.
pub fn pull_default_step(branch: &str, remote: &str, merge_with: &str) -> Step {
    Step {
        command: "remote.setPullDefault",
        params: json!({ "branch": branch, "remote": remote, "mergeWith": merge_with }),
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// state
// ---------------------------------------------------------------------------------------------------------------------------------

/// Which tab is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Remotes,
    Pull,
}

/// What the operation that is running is for (the original keeps one remote edit at a time: saving, deleting and pruning disable each
/// other).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Work {
    #[default]
    Idle,
    Saving,
    Deleting,
    Defaults,
}

/// A press in the dialog, applied once the panel was drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    Pick(String),
    New,
    Delete,
    Save,
    Prune,
    PickBranch(String),
    SaveDefaults,
}

/// What the dialog keeps between frames.
#[derive(Clone, Debug, Default)]
pub struct RemotesState {
    pub open: bool,
    tab: Tab,
    /// The remote being edited; `None` is the form for a new one.
    selected: Option<String>,
    form: RemoteForm,
    /// The words under the tabs (`operation.error`).
    error: Option<String>,
    work: Work,
    run: Run,
    /// The steps of a save that did not run yet.
    queue: VecDeque<Step>,
    /// The name the remote has once the running save is through (the trimmed name box).
    saving_as: String,
    /// The delete question is open.
    asking: bool,
    /// The colour picker is open under the swatch, which sat at `swatch` last frame.
    picking: bool,
    swatch: Option<Rect>,
    /// The default-pull tab: the chosen branch and the two boxes.
    branch: Option<String>,
    pull_remote: String,
    pull_merge: String,
}

impl RemotesState {
    /// One remote edit at a time, and none while a question is open.
    fn busy(&self) -> bool {
        self.run.is_busy() || self.asking
    }

    /// `select`: the fields show `name`'s remote, or are empty for a new one.
    fn select(&mut self, name: Option<&str>, remotes: &[RemoteInfo]) {
        self.selected = name.map(str::to_owned);
        self.form = RemoteForm::of(name.and_then(|n| remotes.iter().find(|r| r.name == n)));
        self.picking = false;
    }

    /// `choose`: a row of the default-pull table fills the two boxes with its remote and branch.
    fn choose_branch(&mut self, name: &str, rows: &[PullRow]) {
        self.branch = Some(name.to_owned());
        let row = rows.iter().find(|r| r.local == name);
        self.pull_remote = row.map(|r| r.remote.clone()).unwrap_or_default();
        self.pull_merge = row.map(|r| r.merge.clone()).unwrap_or_default();
    }
}

/// What the overview says, read each frame.
#[derive(Clone, Debug, Default)]
struct Facts {
    remotes: Vec<RemoteInfo>,
    rows: Vec<PullRow>,
}

fn read_facts(view: &ReadView<'_>, session: SessionId) -> Facts {
    let Some(overview) = view
        .session::<RefsState>(session)
        .and_then(|refs| refs.overview())
    else {
        return Facts::default();
    };
    let tracking: Vec<Tracked> = overview
        .tracking
        .iter()
        .map(|t| Tracked {
            name: t.name.clone(),
            upstream: t.upstream.clone(),
            ahead: t.ahead,
            behind: t.behind,
        })
        .collect();
    Facts {
        remotes: overview
            .remotes
            .iter()
            .map(|r| RemoteInfo {
                name: r.name.clone(),
                fetch_url: r.fetch_url.clone(),
                push_url: r.push_url.clone(),
                color: r.color.clone(),
            })
            .collect(),
        rows: pull_rows(&tracking),
    }
}

/// Reads the refs and the overview again (`reload`).
fn reload(session: SessionId) -> Intent {
    Intent::Run {
        id: "refs.load".to_owned(),
        // Why: `refs.load` takes `()`, which serde reads only from null.
        params: Value::Null,
        repo: Some(session.0),
    }
}

/// Opens the dialog on the first tab with nothing selected; the original reads the overview afresh when it opens.
pub fn open(state: &mut RemotesState, session: SessionId, out: &mut Vec<Intent>) {
    *state = RemotesState {
        open: true,
        ..RemotesState::default()
    };
    out.push(reload(session));
}

/// Sends the next command of an edit and remembers what it is for.
fn send(
    state: &mut RemotesState,
    step: Step,
    work: Work,
    view: &ReadView<'_>,
    session: SessionId,
    out: &mut Vec<Intent>,
) {
    state.run.start(view, session);
    state.work = work;
    out.push(Intent::Run {
        id: step.command.to_owned(),
        params: step.params,
        repo: Some(session.0),
    });
}

/// The operation ended: the next step of a save runs, the last one selects the saved remote, a refusal shows git's words and stops.
fn finish(
    state: &mut RemotesState,
    ended: Ended,
    view: &ReadView<'_>,
    session: SessionId,
    out: &mut Vec<Intent>,
) {
    let work = std::mem::take(&mut state.work);
    match (work, ended) {
        (Work::Saving, Ended::Succeeded) => {
            // 1. More steps: the next one.
            if let Some(next) = state.queue.pop_front() {
                send(state, next, Work::Saving, view, session, out);
                return;
            }
            // 2. Done: the remote is selected under its saved name, with the fields as they were saved, and the list is read again.
            let saved = state.saving_as.clone();
            state.selected = Some(saved.clone());
            state.form.name = saved;
            state.form.fetch_url = state.form.fetch_url.trim().to_owned();
            state.form.push_url = state.form.push_url.trim().to_owned();
            out.push(reload(session));
        }
        (Work::Saving, Ended::Failed(words)) => {
            state.queue.clear();
            state.error = Some(words);
        }
        (Work::Deleting, Ended::Succeeded) => {
            state.select(None, &[]);
            out.push(reload(session));
        }
        (Work::Deleting, Ended::Failed(words)) => state.error = Some(words),
        (Work::Defaults, Ended::Succeeded) => out.push(reload(session)),
        (Work::Defaults, Ended::Failed(words)) => {
            state.error = Some(format!("Could not save the default pull behavior: {words}"));
        }
        (Work::Idle, _) => {}
    }
}

/// Applies one press.
#[allow(clippy::too_many_arguments)]
fn apply(
    action: Action,
    state: &mut RemotesState,
    facts: &Facts,
    view: &ReadView<'_>,
    session: SessionId,
    sheet: &mut SheetState,
    confirm: &mut ConfirmState,
    out: &mut Vec<Intent>,
) {
    match action {
        Action::Pick(name) => state.select(Some(&name), &facts.remotes),
        Action::New => state.select(None, &facts.remotes),
        Action::Delete => {
            // `remove`: nothing selected, or another edit still running, does nothing.
            let Some(name) = state.selected.clone().filter(|_| !state.busy()) else {
                return;
            };
            state.asking = true;
            confirm.ask(delete_question(&name));
        }
        Action::Save => {
            // The colour git has for the remote being edited decides whether the colour is sent.
            let saved_color = state
                .selected
                .as_deref()
                .and_then(|n| facts.remotes.iter().find(|r| r.name == n))
                .and_then(|r| r.color.as_deref());
            match save_steps(state.selected.as_deref(), saved_color, &state.form) {
                Err(words) => state.error = Some(words),
                Ok(steps) => {
                    state.error = None;
                    state.saving_as = state.form.name.trim().to_owned();
                    state.queue = steps.into();
                    if let Some(first) = state.queue.pop_front() {
                        send(state, first, Work::Saving, view, session, out);
                    }
                }
            }
        }
        Action::Prune => {
            // The operation sheet shows git's output over this dialog (`showOutput: true`).
            let Some(name) = state.selected.clone() else {
                return;
            };
            process_sheet::begin_above_dialogs(sheet, view, session, &format!("Prune {name}"));
            out.push(Intent::Run {
                id: "remote.prune".to_owned(),
                params: json!({ "name": name }),
                repo: Some(session.0),
            });
        }
        Action::PickBranch(name) => state.choose_branch(&name, &facts.rows),
        Action::SaveDefaults => {
            let Some(branch) = state.branch.clone() else {
                return;
            };
            state.error = None;
            let step = pull_default_step(&branch, &state.pull_remote, &state.pull_merge);
            send(state, step, Work::Defaults, view, session, out);
        }
    }
}

/// Draws the dialog when it is open and applies what was done: Close, the close control, Escape and Enter close it (`onSubmit`).
#[allow(clippy::too_many_arguments)]
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut RemotesState,
    sheet: &mut SheetState,
    confirm: &mut ConfirmState,
    out: &mut Vec<Intent>,
) {
    if !state.open {
        return;
    }
    // 0. An operation of this dialog ended; the question about a delete was answered.
    if let Some(ended) = state.run.settle(view, session) {
        finish(state, ended, view, session, out);
    }
    match confirm.take_answer(TOKEN) {
        Some(Answer::Yes) => {
            state.asking = false;
            if let Some(name) = state.selected.clone() {
                state.error = None;
                let step = Step {
                    command: "remote.remove",
                    params: json!({ "name": name }),
                };
                send(state, step, Work::Deleting, view, session, out);
            }
        }
        Some(Answer::No) => state.asking = false,
        None => {}
    }
    let facts = read_facts(view, session);
    // A question or the process sheet opened from here lies above the dialog: it has the keys and the top of the layer.
    let covered = state.asking || sheet.is_open();
    let buttons = [FooterButton {
        label: "Close",
        test_id: "dialog-ok",
        primary: true,
        enabled: true,
    }];
    let spec = PanelSpec {
        test_id: DIALOG_ID,
        title: "Remote repositories",
        icon: "remotes",
        width: WIDTH,
        height: HEIGHT,
        buttons: &buttons,
        keys: !covered && !state.picking,
        plain_body: false,
        footer_strip: None,
        over_dialog: true,
        covered,
    };
    let mut actions = Vec::new();
    let outcome = show_panel(ctx, &spec, |ui| draw_body(ui, state, &facts, &mut actions));
    // 1. The colour picker, over the dialog.
    if state.picking {
        show_picker(ctx, state);
    }
    if outcome.close || outcome.escape || outcome.enter || outcome.pressed.as_deref() == Some("dialog-ok") {
        state.open = false;
        return;
    }
    for action in actions {
        apply(action, state, &facts, view, session, sheet, confirm, out);
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// drawing
// ---------------------------------------------------------------------------------------------------------------------------------

/// Text with its left edge and vertical middle at `at`.
fn text_left(ui: &Ui, at: Pos2, text: &str, size: f32, weight: u16, color: egui::Color32) {
    ui.painter().text(
        Pos2::new(at.x, at.y + TEXT_NUDGE_Y),
        Align2::LEFT_CENTER,
        text,
        FontId::new(size, weight_family(weight)),
        color,
    );
}

/// A 14 px dialog button of a given size; true when pressed.
fn button(
    ui: &mut Ui,
    rect: Rect,
    label: Option<&str>,
    icon: Option<(&str, f32)>,
    enabled: bool,
    id: &str,
) -> bool {
    let response = native_button_at(
        ui,
        rect,
        &NativeButton {
            label,
            icon: icon.map(|(name, _)| name),
            icon_size: icon.map_or(16.0, |(_, size)| size),
            tone: Tone::Default,
            width: Some(rect.width()),
            height: rect.height(),
            font_size: 14.0,
            padding_x: 15.0,
            label_dy: DIALOG_LABEL_DY,
            enabled,
            test_id: Some(id),
            ..NativeButton::default()
        },
    );
    response.clicked()
}

fn draw_body(ui: &mut Ui, state: &mut RemotesState, facts: &Facts, actions: &mut Vec<Action>) {
    let d = Design::of(ui.visuals().dark_mode);
    // 1. The content's box: every offset below starts at its corner.
    let (area, _) = ui.allocate_exact_size(Vec2::new(CONTENT_WIDTH, CONTENT_HEIGHT), egui::Sense::hover());
    let o = area.min;
    // 2. The two tabs.
    let tabs = [
        TabSpec {
            label: "Remote repositories",
            test_id: "tab-remotes",
        },
        TabSpec {
            label: "Default pull behavior (fetch & merge)",
            test_id: "tab-pull-behavior",
        },
    ];
    let selected = usize::from(state.tab == Tab::Pull);
    let strip = Rect::from_min_size(o, Vec2::new(CONTENT_WIDTH, TABS_HEIGHT));
    if let Some(index) = underline_tabs(ui, strip, &tabs, selected) {
        state.tab = if index == 0 { Tab::Remotes } else { Tab::Pull };
    }
    match state.tab {
        Tab::Remotes => draw_remotes_tab(ui, &d, o, state, facts, actions),
        Tab::Pull => draw_pull_tab(ui, &d, o, state, facts, actions),
    }
    // 3. The error box under the tabs (`ErrorBox`); the body scrolls when it makes the content taller.
    let extra = error_box(ui, area.left_bottom(), CONTENT_WIDTH, state.error.as_deref());
    if extra > 0.0 {
        ui.allocate_space(Vec2::new(CONTENT_WIDTH, extra));
    }
}

/// "Remote repositories": the list with its two buttons, and the selected remote's fields.
fn draw_remotes_tab(
    ui: &mut Ui,
    d: &Design,
    o: Pos2,
    state: &mut RemotesState,
    facts: &Facts,
    actions: &mut Vec<Action>,
) {
    let at = |x: f32, y: f32| Pos2::new(o.x + x, o.y + y);
    let rect = |(x, y, w, h): (f32, f32, f32, f32)| Rect::from_min_size(at(x, y), Vec2::new(w, h));
    let busy = state.busy();
    let new = state.selected.is_none();
    // 1. The list: a framed card, a row of 30 px per remote, the selected one tinted.
    let list = rect(LIST);
    ui.painter().rect_filled(list, CornerRadius::same(8), d.content);
    ui.painter().rect_stroke(
        list,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, d.separator),
        StrokeKind::Inside,
    );
    let node = ui.interact(list, ui.id().with("remotes-list"), egui::Sense::hover());
    tag(ui.ctx(), &node, Some("remotes-list"));
    name(ui.ctx(), &node, "Remotes");
    if facts.remotes.is_empty() {
        text_left(
            ui,
            Pos2::new(list.min.x + 11.0, list.min.y + 18.0),
            "No remotes configured.",
            12.0,
            400,
            d.label_2,
        );
    }
    for (index, remote) in facts.remotes.iter().enumerate() {
        let item = Rect::from_min_size(
            Pos2::new(list.min.x + 1.0, list.min.y + 1.0 + ITEM_HEIGHT * index as f32),
            Vec2::new(list.width() - 2.0, ITEM_HEIGHT),
        );
        let response = ui.interact(
            item,
            ui.id().with(("remote-item", &remote.name)),
            egui::Sense::click(),
        );
        if state.selected.as_deref() == Some(remote.name.as_str()) {
            ui.painter()
                .rect_filled(item, CornerRadius::same(6), d.selection_tint);
        } else if response.hovered() {
            ui.painter()
                .rect_filled(item, CornerRadius::same(6), d.control_hover);
        }
        text_left(
            ui,
            Pos2::new(item.min.x + 10.0, item.center().y),
            &remote.name,
            12.5,
            400,
            d.label,
        );
        tag(ui.ctx(), &response, Some(&format!("remote-item:{}", remote.name)));
        name(ui.ctx(), &response, &remote.name);
        if response.clicked() && !busy {
            actions.push(Action::Pick(remote.name.clone()));
        }
    }
    // 2. The two buttons right of the list.
    let side = |step: f32| (SIDE_X, SIDE_Y + SIDE_STEP * step, 32.0, 32.0);
    if button(
        ui,
        rect(side(0.0)),
        None,
        Some(("remote-add", 15.0)),
        !busy,
        "remote-new",
    ) {
        actions.push(Action::New);
    }
    if button(
        ui,
        rect(side(1.0)),
        None,
        Some(("remote-delete", 15.0)),
        !new && !busy,
        "remote-delete",
    ) {
        actions.push(Action::Delete);
    }
    // 3. The group: its rule, the legend (the remote's name or "Create New Remote").
    ui.painter().hline(
        o.x + DETAIL_X..=o.x + DETAIL_X + DETAIL_WIDTH,
        o.y + RULE_Y + 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    let title = group_title(state.selected.as_deref());
    text_left(ui, at(DETAIL_X, LEGEND_Y + 8.44), &title, 12.5, 600, d.label);
    let legend = rect((DETAIL_X, LEGEND_Y, DETAIL_WIDTH, 22.88));
    let node = ui.interact(legend, ui.id().with("remotes-group"), egui::Sense::hover());
    tag(ui.ctx(), &node, Some("remotes-group"));
    name(ui.ctx(), &node, &title);
    // 4. The rows: a right-aligned caption and a 24 px box.
    let caption = |ui: &Ui, row_y: f32, text: &str| {
        ui.painter().text(
            Pos2::new(o.x + LABEL_RIGHT, o.y + row_y + 12.0 + TEXT_NUDGE_Y),
            Align2::RIGHT_CENTER,
            text,
            FontId::new(12.0, weight_family(400)),
            d.label_2,
        );
    };
    caption(ui, URL_Y, "Url");
    text_box(
        ui,
        rect((FIELD_X, URL_Y, FIELD_WIDTH, FIELD_HEIGHT)),
        &mut state.form.fetch_url,
        true,
        Some("remote-url"),
    );
    caption(ui, NAME_Y, "Name");
    text_box(
        ui,
        rect((FIELD_X, NAME_Y, FIELD_WIDTH, FIELD_HEIGHT)),
        &mut state.form.name,
        true,
        Some("remote-name"),
    );
    if choice(
        ui,
        at(DETAIL_X, SEPARATE_Y),
        "Separate Push Url",
        state.form.separate_push,
        false,
        "remote-separate-push",
    )
    .clicked()
    {
        state.form.separate_push = !state.form.separate_push;
    }
    caption(ui, PUSH_Y, "Push Url");
    text_box(
        ui,
        rect((FIELD_X, PUSH_Y, FIELD_WIDTH, FIELD_HEIGHT)),
        &mut state.form.push_url,
        state.form.separate_push,
        Some("remote-push-url"),
    );
    // 5. The colour: the swatch and Reset, side by side under a rule of their own (`.inline-row { border-top }`).
    ui.painter().text(
        Pos2::new(o.x + LABEL_RIGHT, o.y + 223.93 + TEXT_NUDGE_Y),
        Align2::RIGHT_CENTER,
        "Color",
        FontId::new(12.0, weight_family(400)),
        d.label_2,
    );
    ui.painter().hline(
        o.x + FIELD_X..=o.x + FIELD_X + COLOR_RULE_WIDTH,
        o.y + COLOR_RULE_Y + 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    draw_swatch(ui, d, rect(SWATCH), state);
    if button(
        ui,
        rect(RESET),
        Some("Reset"),
        None,
        state.form.color.is_some(),
        "remote-color-reset",
    ) {
        state.form.color = None;
        state.picking = false;
    }
    // 6. The save row: a rule across the group, Save changes and Prune.
    ui.painter().hline(
        o.x + DETAIL_X..=o.x + DETAIL_X + DETAIL_WIDTH,
        o.y + SAVE_RULE_Y + 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    if button(
        ui,
        rect(SAVE),
        Some("Save changes"),
        Some(("save", 16.0)),
        !busy,
        "remote-save",
    ) {
        actions.push(Action::Save);
    }
    if button(
        ui,
        rect(PRUNE),
        Some("Prune"),
        None,
        !new && !busy,
        "remote-prune",
    ) {
        actions.push(Action::Prune);
    }
}

/// The colour of the form, or the theme's colour of remote branches while none is set (`pickColorValue`).
fn shown_color(d: &Design, state: &RemotesState) -> egui::Color32 {
    state.form.color.as_deref().map_or(d.branch_remote, parse_color)
}

/// The colour well (`<input type="color">`, 40 x 22): the colour in an inset swatch; a press opens the picker.
fn draw_swatch(ui: &mut Ui, d: &Design, rect: Rect, state: &mut RemotesState) {
    let colour = shown_color(d, state);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, d.separator_strong),
        StrokeKind::Inside,
    );
    // Chromium's well: 1 px border, 2 px and 4 px of padding, a swatch with its own grey line.
    let swatch = rect.shrink2(Vec2::new(3.0, 5.0));
    ui.painter().rect_filled(swatch, 0.0, colour);
    ui.painter().rect_stroke(
        swatch,
        0.0,
        Stroke::new(1.0_f32, egui::Color32::from_gray(0x77)),
        StrokeKind::Inside,
    );
    let response = ui.interact(rect, ui.id().with("remote-color"), egui::Sense::click());
    tag(ui.ctx(), &response, Some("remote-color"));
    name(ui.ctx(), &response, "Color of this remote's branch labels");
    state.swatch = Some(rect);
    if response.clicked() {
        state.picking = !state.picking;
    }
}

/// `#rrggbb` as a colour (the default one when it is not).
fn parse_color(text: &str) -> egui::Color32 {
    let digits = text.strip_prefix('#').unwrap_or(text);
    let channel = |at: usize| {
        digits
            .get(at..at + 2)
            .and_then(|h| u8::from_str_radix(h, 16).ok())
    };
    match (digits.len(), channel(0), channel(2), channel(4)) {
        (6, Some(r), Some(g), Some(b)) => egui::Color32::from_rgb(r, g, b),
        _ => egui::Color32::from_rgb(0x8b, 0x00, 0x09),
    }
}

/// A colour as `#rrggbb`.
fn hex_of(colour: egui::Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", colour.r(), colour.g(), colour.b())
}

/// The picker under the swatch: egui's colour picker (the original's is the operating system's panel). A press elsewhere or Escape
/// closes it.
fn show_picker(ctx: &Context, state: &mut RemotesState) {
    let Some(swatch) = state.swatch else {
        state.picking = false;
        return;
    };
    // 1. Escape closes the picker only (consumed, so the dialog stays).
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        state.picking = false;
        return;
    }
    let mut colour = shown_color(&Design::of(ctx.style().visuals.dark_mode), state);
    let shown = egui::Area::new(egui::Id::new("remotes-colour-picker"))
        .order(egui::Order::Debug)
        .fixed_pos(Pos2::new(swatch.min.x, swatch.max.y + 4.0))
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style())
                .show(ui, |ui| {
                    egui::color_picker::color_picker_color32(
                        ui,
                        &mut colour,
                        egui::color_picker::Alpha::Opaque,
                    )
                })
                .inner
        });
    // 2. A change of the colour is the form's colour.
    if shown.inner {
        state.form.color = Some(hex_of(colour));
    }
    let node = shown.response;
    tag(ctx, &node, Some("remote-color-picker"));
    // 3. A press outside the picker and the swatch closes it.
    let pressed = ctx.input(|i| i.pointer.any_pressed());
    let pointer = ctx.input(|i| i.pointer.interact_pos());
    if pressed && pointer.is_some_and(|p| !node.rect.contains(p) && !swatch.contains(p)) {
        state.picking = false;
    }
}

/// "Default pull behavior": the table of branches and the two boxes under it, in a page that scrolls.
fn draw_pull_tab(
    ui: &mut Ui,
    d: &Design,
    o: Pos2,
    state: &mut RemotesState,
    facts: &Facts,
    actions: &mut Vec<Action>,
) {
    let page = Rect::from_min_size(
        Pos2::new(o.x, o.y + TABS_HEIGHT),
        Vec2::new(CONTENT_WIDTH, CONTENT_HEIGHT - TABS_HEIGHT),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(page), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("remotes-pull-scroll")
            .max_height(page.height())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let origin = ui.cursor().min;
                let height = pull_content_height(facts.rows.len()).max(page.height());
                ui.allocate_space(Vec2::new(CONTENT_WIDTH, height));
                draw_table(ui, d, origin, state, facts, actions);
                draw_pull_row(ui, d, origin, state, facts, actions);
            });
    });
}

/// The table's height: its half borders, the header and a row each.
fn table_height(rows: usize) -> f32 {
    2.0 * TABLE_EDGE + HEADER_HEIGHT + ROW_HEIGHT * rows as f32
}

/// Where the table starts inside the page (the page's 8 px padding and the table's 4 px margin).
const TABLE_TOP: f32 = TABLE.1 - TABS_HEIGHT;

/// What the page holds: the table, the 8 px, the rule and padding, the 32 px of the row, the page's 8 px padding below.
fn pull_content_height(rows: usize) -> f32 {
    TABLE_TOP + table_height(rows) + PULL_ROW_GAP + 1.0 + 8.0 + 32.0 + 8.0
}

/// The table: the header band, a row per local branch with its remote and branch; a press chooses a row.
fn draw_table(
    ui: &mut Ui,
    d: &Design,
    origin: Pos2,
    state: &mut RemotesState,
    facts: &Facts,
    actions: &mut Vec<Action>,
) {
    let (left, _, width) = TABLE;
    let table = Rect::from_min_size(
        Pos2::new(origin.x + left, origin.y + TABLE_TOP),
        Vec2::new(width, table_height(facts.rows.len())),
    );
    let node = ui.interact(table, ui.id().with("pull-behavior-grid"), egui::Sense::hover());
    tag(ui.ctx(), &node, Some("pull-behavior-grid"));
    // 1. The header: a tinted band, its top corners rounded, the names in small capitals.
    let inner_left = table.min.x + TABLE_EDGE;
    let inner_width = width - 2.0 * TABLE_EDGE;
    let header = Rect::from_min_size(
        Pos2::new(inner_left, table.min.y + TABLE_EDGE),
        Vec2::new(inner_width, HEADER_HEIGHT),
    );
    ui.painter().rect_filled(
        header,
        CornerRadius {
            nw: 8,
            ne: 8,
            sw: 0,
            se: 0,
        },
        d.label_4,
    );
    let mut x = inner_left;
    for (title, column) in COLUMNS {
        let mut job = egui::text::LayoutJob::single_section(
            title.to_uppercase(),
            egui::TextFormat {
                font_id: FontId::new(11.0, weight_family(600)),
                color: d.label_2,
                extra_letter_spacing: 0.3,
                ..egui::TextFormat::default()
            },
        );
        job.wrap.max_width = column - 2.0 * CELL_PAD_X;
        let galley = ui.painter().layout_job(job);
        let top = header.min.y + (HEADER_HEIGHT - galley.size().y) / 2.0;
        ui.painter()
            .galley(Pos2::new(x + CELL_PAD_X, top), galley, d.label_2);
        x += column;
    }
    ui.painter().hline(
        inner_left..=inner_left + inner_width,
        header.max.y - 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    // 2. The rows: hover tint, the chosen one in the selection colour, a line under each but the last.
    let last = facts.rows.len().saturating_sub(1);
    let mut y = header.max.y;
    for (index, row) in facts.rows.iter().enumerate() {
        let band = Rect::from_min_size(Pos2::new(inner_left, y), Vec2::new(inner_width, ROW_HEIGHT));
        let response = ui.interact(band, ui.id().with(("pull-row", &row.local)), egui::Sense::click());
        gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::ListBoxOption);
        let chosen = state.branch.as_deref() == Some(row.local.as_str());
        let ink = if chosen { d.on_accent } else { d.label };
        if chosen {
            ui.painter().rect_filled(band, 0.0, d.selection);
        } else if response.hovered() {
            ui.painter().rect_filled(band, 0.0, d.control_hover);
        }
        let mut cell_x = band.min.x;
        for (column, text) in [&row.local, &row.remote, &row.merge].into_iter().enumerate() {
            let cell = COLUMNS[column].1;
            let clip = ui.painter().with_clip_rect(Rect::from_min_size(
                Pos2::new(cell_x + CELL_PAD_X, band.min.y),
                Vec2::new(cell - 2.0 * CELL_PAD_X, ROW_HEIGHT),
            ));
            clip.text(
                Pos2::new(cell_x + CELL_PAD_X, band.min.y + (ROW_HEIGHT - 1.0) / 2.0),
                Align2::LEFT_CENTER,
                text,
                FontId::new(12.5, weight_family(400)),
                ink,
            );
            cell_x += cell;
        }
        if index != last {
            ui.painter().hline(
                band.min.x..=band.max.x,
                band.max.y - 0.5,
                Stroke::new(1.0_f32, d.separator),
            );
        }
        tag(ui.ctx(), &response, Some(&format!("pull-row:{}", row.local)));
        // The row is named by its three cells, so a screen reader (and a test) can read what it holds.
        name(
            ui.ctx(),
            &response,
            &format!("{}, {}, {}", row.local, row.remote, row.merge),
        );
        if response.clicked() {
            actions.push(Action::PickBranch(row.local.clone()));
        }
        y = band.max.y;
    }
}

/// Under the table: a rule, the two boxes and Save changes, all disabled until a branch is chosen.
fn draw_pull_row(
    ui: &mut Ui,
    d: &Design,
    origin: Pos2,
    state: &mut RemotesState,
    facts: &Facts,
    actions: &mut Vec<Action>,
) {
    let (left, _, width) = TABLE;
    let rule = origin.y + TABLE_TOP + table_height(facts.rows.len()) + PULL_ROW_GAP;
    ui.painter().hline(
        origin.x + left..=origin.x + left + width,
        rule + 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    // 1. The row's content starts 9 px under the rule; the boxes are 24 px high in a 32 px row.
    let top = rule + 1.0 + 8.0;
    let chosen = state.branch.is_some();
    let first = Rect::from_min_size(
        Pos2::new(origin.x + left, top + 4.0),
        Vec2::new(PULL_BOX_WIDTH, FIELD_HEIGHT),
    );
    let second = first.translate(Vec2::new(PULL_BOX_WIDTH + PULL_BOX_GAP, 0.0));
    text_box_hinted(
        ui,
        first,
        &mut state.pull_remote,
        chosen,
        Some("pull-remote-box"),
        "Remote repository",
    );
    text_box_hinted(
        ui,
        second,
        &mut state.pull_merge,
        chosen,
        Some("pull-merge-box"),
        "Default merge with",
    );
    let save = Rect::from_min_size(
        Pos2::new(second.max.x + PULL_BOX_GAP, top),
        Vec2::new(PULL_SAVE_WIDTH, 32.0),
    );
    if button(
        ui,
        save,
        Some("Save changes"),
        Some(("save", 16.0)),
        chosen && !state.busy(),
        "pull-save",
    ) {
        actions.push(Action::SaveDefaults);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(name: &str, url: &str) -> RemoteForm {
        RemoteForm {
            name: name.to_owned(),
            fetch_url: url.to_owned(),
            ..RemoteForm::default()
        }
    }

    fn commands(steps: &[Step]) -> Vec<&'static str> {
        steps.iter().map(|s| s.command).collect()
    }

    /// `select`: the fields show the remote; "separate push URL" is ticked when it has one; no remote = empty fields.
    #[test]
    fn selecting_a_remote_fills_the_fields_and_none_empties_them() {
        let remote = RemoteInfo {
            name: "origin".to_owned(),
            fetch_url: "https://example.com/a.git".to_owned(),
            push_url: Some("ssh://example.com/a.git".to_owned()),
            color: Some("#aa00ff".to_owned()),
        };
        assert_eq!(
            RemoteForm::of(Some(&remote)),
            RemoteForm {
                name: "origin".to_owned(),
                fetch_url: "https://example.com/a.git".to_owned(),
                separate_push: true,
                push_url: "ssh://example.com/a.git".to_owned(),
                color: Some("#aa00ff".to_owned()),
            }
        );
        let plain = RemoteInfo {
            push_url: None,
            color: None,
            ..remote
        };
        let shown = RemoteForm::of(Some(&plain));
        assert!(!shown.separate_push && shown.push_url.is_empty() && shown.color.is_none());
        assert_eq!(RemoteForm::of(None), RemoteForm::default());
    }

    /// A save needs a name and a URL; blanks count as nothing, and nothing runs.
    #[test]
    fn a_save_needs_a_name_and_a_url() {
        for (name, url) in [("", "u"), ("n", ""), ("  ", "u"), ("n", " \t")] {
            assert_eq!(
                save_steps(None, None, &form(name, url)).unwrap_err(),
                NEEDS_NAME_AND_URL,
                "{name:?} {url:?}"
            );
        }
    }

    /// A new remote is added with the trimmed name and URL; the push URL only when the box is ticked and filled; the colour when set.
    #[test]
    fn a_new_remote_is_added_then_its_push_url_and_colour_are_set() {
        let plain = save_steps(None, None, &form(" up ", " https://x/y.git ")).unwrap();
        assert_eq!(commands(&plain), ["remote.add"]);
        assert_eq!(plain[0].params, json!({ "name": "up", "url": "https://x/y.git" }));
        // The push URL box holds text but is not ticked: it is not sent.
        let mut typed = form("up", "u");
        typed.push_url = "p".to_owned();
        assert_eq!(commands(&save_steps(None, None, &typed).unwrap()), ["remote.add"]);
        // Ticked but blank: not sent either.
        typed.separate_push = true;
        typed.push_url = "  ".to_owned();
        assert_eq!(commands(&save_steps(None, None, &typed).unwrap()), ["remote.add"]);
        // Ticked and filled: one more step, for the push URL.
        typed.push_url = " ssh://p ".to_owned();
        typed.color = Some("#112233".to_owned());
        let all = save_steps(None, None, &typed).unwrap();
        assert_eq!(commands(&all), ["remote.add", "remote.setUrl", "remote.setColor"]);
        assert_eq!(
            all[1].params,
            json!({ "name": "up", "url": "ssh://p", "push": true })
        );
        assert_eq!(all[2].params, json!({ "name": "up", "color": "#112233" }));
    }

    /// An edited remote keeps its name when it was not changed (only the URL is set), is renamed first when it was, and the colour is
    /// touched only when it differs from what git has (clearing one git does not have would fail).
    #[test]
    fn an_edited_remote_is_renamed_first_and_its_colour_is_set_only_when_it_changed() {
        let same = save_steps(Some("origin"), None, &form("origin", "u2")).unwrap();
        assert_eq!(commands(&same), ["remote.setUrl"]);
        assert_eq!(same[0].params, json!({ "name": "origin", "url": "u2" }));
        let renamed = save_steps(Some("origin"), None, &form(" upstream ", "u2")).unwrap();
        assert_eq!(commands(&renamed), ["remote.rename", "remote.setUrl"]);
        assert_eq!(
            renamed[0].params,
            json!({ "name": "origin", "newName": "upstream" })
        );
        assert_eq!(renamed[1].params, json!({ "name": "upstream", "url": "u2" }));
        // Unchanged colour: no step; changed: a step; cleared when git had one: a step without a colour.
        let mut coloured = form("origin", "u");
        coloured.color = Some("#abcdef".to_owned());
        assert_eq!(
            commands(&save_steps(Some("origin"), Some("#abcdef"), &coloured).unwrap()),
            ["remote.setUrl"]
        );
        assert_eq!(
            commands(&save_steps(Some("origin"), Some("#000000"), &coloured).unwrap()),
            ["remote.setUrl", "remote.setColor"]
        );
        let cleared = save_steps(Some("origin"), Some("#abcdef"), &form("origin", "u")).unwrap();
        assert_eq!(cleared[1].params, json!({ "name": "origin", "color": null }));
    }

    /// The group shows the remote's name, or "Create New Remote".
    #[test]
    fn the_group_is_titled_by_the_remote_or_by_new() {
        assert_eq!(group_title(None), "Create New Remote");
        assert_eq!(group_title(Some("origin")), "origin");
    }

    /// `remove` asks in the original's words, as a danger question that no setting turns off, and is told how it ended.
    #[test]
    fn deleting_asks_in_the_originals_words() {
        let q = delete_question("origin");
        assert_eq!(q.question, "Delete remote \"origin\"?");
        assert_eq!(
            q.message,
            "Only GitExt's link to it is removed; the repository on the server is not touched."
        );
        assert_eq!(q.ok_label, "Delete Remote");
        assert!(q.danger);
        assert_eq!(q.asking, Asking::Always);
        assert!(q.on_ok.is_empty());
        assert_eq!(q.token, Some(TOKEN));
    }

    /// The upstream `origin/feature/x` is the remote `origin` and the branch `feature/x`; no upstream = empty cells.
    #[test]
    fn the_upstream_splits_at_its_first_slash() {
        let tracking = [
            Tracked {
                name: "main".to_owned(),
                upstream: Some("origin/main".to_owned()),
                ahead: 0,
                behind: 0,
            },
            Tracked {
                name: "wip".to_owned(),
                upstream: Some("backup/feature/x".to_owned()),
                ahead: 1,
                behind: 2,
            },
            Tracked {
                name: "local".to_owned(),
                upstream: None,
                ahead: 0,
                behind: 0,
            },
        ];
        let rows = pull_rows(&tracking);
        let cells: Vec<_> = rows
            .iter()
            .map(|r| (r.local.as_str(), r.remote.as_str(), r.merge.as_str()))
            .collect();
        assert_eq!(
            cells,
            [
                ("main", "origin", "main"),
                ("wip", "backup", "feature/x"),
                ("local", "", "")
            ]
        );
    }

    /// The save of the default-pull tab sends the branch, the remote and the branch to merge with as typed.
    #[test]
    fn the_default_pull_save_sends_what_was_typed() {
        let step = pull_default_step("main", "origin", "release/1.0");
        assert_eq!(step.command, "remote.setPullDefault");
        assert_eq!(
            step.params,
            json!({ "branch": "main", "remote": "origin", "mergeWith": "release/1.0" })
        );
    }
}
