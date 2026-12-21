//! The Pull dialog (spec: `dialogs/remote-dialogs.tsx` `PullDialog`; `packages/ui-dom` `Dialog` (a 640 px dialog is a sheet), `GroupBox`,
//! `FormRow`, `RadioGroup`, `CheckBox`; `skins/mac.css` `.ui-dialog-sheet`): "Pull from" (Remote or URL, a remote select and "Manage
//! remotes"), "Branch" (the remote branch, with the remote's branches offered while typing), "Merge options" (merge, rebase, only fetch),
//! "Tag options", the two prune boxes and, in the footer, "Auto stash" beside Cancel and Pull (Fetch while only fetching). Pull closes the
//! dialog and runs `remote.pull` in the process sheet; its title says `Pull <target>` or `Fetch <target>`.
//!
//! Every position below is the original's own render: its markup under its CSS in headless Chromium (the same harness reproduces reference
//! dumps `019` and `039` to a pixel), measured from the body's content corner.
//!
//! Not built: the original's "Loading…" line while the overview loads.

use egui::{Context, Pos2, Rect, Ui, Vec2};
use gx_feature_refs::RefsState;
use gx_feature_settings::{ConfigView, SettingsState};
use gx_kernel::{ReadView, SessionId};
use gx_settings_model::PullAction;
use gx_ui_kit::widgets::form::{choice_enabled, select_box, text_box_hinted, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{button_auto_width, native_button_at, NativeButton, Tone, DIALOG_LABEL_DY};
use gx_ui_kit::widgets::popover_menu::{self, Entry, Lead, Row};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, Leading, SheetSpec, Tint};

use crate::checkout_dialog::matching;
use crate::operation_dialog::{
    caption, error_box, group_head, radio, BODY_GAP, CAPTION_GAP, CAPTION_LINE, CHOICE_ROW, GROUP_HEAD,
    GROUP_MARGIN_BOTTOM, RADIO_GAP_X, RADIO_GAP_Y,
};
use crate::process_sheet::{self, SheetState};
use crate::push_dialog::{default_remote, PushInputs, Target};
use crate::Intent;

/// `<Dialog width={640}>`; the body is the width less the borders and the 20 px sides.
const WIDTH: f32 = 640.0;
const BODY_WIDTH: f32 = WIDTH - 42.0;
/// The id of the dialog's node.
const DIALOG_ID: &str = "pull-dialog";
/// `.ui-form-field { gap: 6px }`: between the select and "Manage remotes".
const FIELD_GAP: f32 = 6.0;
/// The button next to the select is 32 px high; the select (24 px) is centred on it.
const ROW_HEIGHT: f32 = 32.0;

/// How the fetched commits are integrated: the three "Merge options".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Merge,
    Rebase,
    Fetch,
}

impl Mode {
    /// In the order the radios are drawn.
    pub const ALL: [Mode; 3] = [Mode::Merge, Mode::Rebase, Mode::Fetch];

    pub fn label(self) -> &'static str {
        match self {
            Mode::Merge => "Merge remote branch into current branch",
            Mode::Rebase => "Rebase current branch on top of remote branch",
            Mode::Fetch => "Do not merge, only fetch remote changes",
        }
    }

    pub fn test_id(self) -> &'static str {
        match self {
            Mode::Merge => "pull-mode-merge",
            Mode::Rebase => "pull-mode-rebase",
            Mode::Fetch => "pull-mode-fetch",
        }
    }

    /// The `strategy` core reads.
    fn strategy(self) -> &'static str {
        match self {
            Mode::Merge => "merge",
            Mode::Rebase => "rebase",
            Mode::Fetch => "fetch-only",
        }
    }
}

/// The three "Tag options".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tags {
    #[default]
    Default,
    None,
    All,
}

impl Tags {
    pub const ALL: [Tags; 3] = [Tags::Default, Tags::None, Tags::All];

    pub fn label(self) -> &'static str {
        match self {
            Tags::Default => "Follow tagopt (default)",
            Tags::None => "Fetch no tag",
            Tags::All => "Fetch all tags",
        }
    }

    pub fn test_id(self) -> &'static str {
        match self {
            Tags::Default => "pull-tags-default",
            Tags::None => "pull-tags-none",
            Tags::All => "pull-tags-all",
        }
    }

    /// The `tagOption` core reads.
    fn word(self) -> &'static str {
        match self {
            Tags::Default => "default",
            Tags::None => "none",
            Tags::All => "all",
        }
    }
}

/// What the form is filled from: the repository's remotes, the current branch's upstream and the remote branches.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PullInputs {
    pub remotes: Vec<String>,
    /// The current branch's upstream as git names it (`origin/main`).
    pub upstream: Option<String>,
    /// Every remote-tracking branch as `(remote, name)`: `("origin", "origin/main")`.
    pub remote_branches: Vec<(String, String)>,
}

impl PullInputs {
    /// Reads them from the repository's refs and overview.
    pub fn read(view: &ReadView<'_>, session: SessionId) -> Self {
        let Some(refs) = view.session::<RefsState>(session) else {
            return Self::default();
        };
        let remote_branches = refs
            .remote_branches()
            .iter()
            .map(|r| (r.remote.clone(), r.name.clone()))
            .collect();
        let Some(overview) = refs.overview() else {
            return Self {
                remote_branches,
                ..Self::default()
            };
        };
        let upstream = overview
            .tracking
            .iter()
            .find(|t| Some(&t.name) == overview.current_branch.as_ref())
            .and_then(|t| t.upstream.clone());
        Self {
            remotes: overview.remotes.iter().map(|r| r.name.clone()).collect(),
            upstream,
            remote_branches,
        }
    }

    /// The remote the upstream lives on: what comes before the first slash.
    fn upstream_remote(&self) -> Option<String> {
        self.upstream
            .as_deref()
            .and_then(|u| u.split('/').next())
            .map(str::to_owned)
    }
}

/// The branch the box starts with: the upstream's branch, what follows its first slash (the whole text when it has none, as
/// `upstream.slice(upstream.indexOf("/") + 1)` gives); empty without an upstream.
pub fn initial_branch(upstream: Option<&str>) -> String {
    match upstream {
        Some(u) => u.split_once('/').map_or(u, |(_, rest)| rest).to_owned(),
        None => String::new(),
    }
}

/// The branches of `remote` as the box's list offers them: their names without the `remote/` in front.
pub fn branches_of(remote: &str, remote_branches: &[(String, String)]) -> Vec<String> {
    remote_branches
        .iter()
        .filter(|(r, _)| r == remote)
        // `name.slice(remote.length + 1)`: past the end it is empty.
        .map(|(r, name)| name.get(r.len() + 1..).unwrap_or("").to_owned())
        .collect()
}

/// The mode the form starts with: an explicit one wins; otherwise the setting `git.defaultPullAction`, and a plain merge becomes a
/// rebase when git's own `pull.rebase` asks for one.
pub fn seed_mode(explicit: Option<Mode>, action: PullAction, pull_rebase: bool) -> Mode {
    // 1. A mode the dialog was opened with is the person's choice already.
    if let Some(mode) = explicit {
        return mode;
    }
    // 2. The setting, and `pull.rebase` turns a plain merge into a rebase (a chosen "only fetch" stays).
    let mode = match action {
        PullAction::Merge => Mode::Merge,
        PullAction::Rebase => Mode::Rebase,
        PullAction::Fetch => Mode::Fetch,
    };
    if mode == Mode::Merge && pull_rebase {
        Mode::Rebase
    } else {
        mode
    }
}

/// `pull.rebase` is true / merges / interactive (any value but `false`) in the last entry that sets it.
pub fn pull_rebase_configured(config: &ConfigView) -> bool {
    config
        .entries
        .iter()
        .rev()
        .find(|e| e.key == "pull.rebase")
        .is_some_and(|e| e.value != "false")
}

/// What the Pull button starts: the operation's label (the sheet's title follows it) and the command's parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct Submit {
    pub label: String,
    pub params: serde_json::Value,
}

/// The form's values.
#[derive(Clone, Debug, Default)]
pub struct PullForm {
    pub target: Target,
    pub remote: String,
    pub url: String,
    pub branch: String,
    pub mode: Mode,
    pub tags: Tags,
    pub prune: bool,
    pub prune_tags: bool,
    pub auto_stash: bool,
    pub error: Option<String>,
}

impl PullForm {
    /// The form as it opens: the default remote, the upstream's branch, the mode and prune the settings ask for.
    pub fn initial(inputs: &PullInputs, mode: Mode, prune: bool) -> Self {
        // `getDefaultRemote`: the upstream's remote when it is configured, else origin, else the first remote.
        let for_remote = PushInputs {
            remotes: inputs.remotes.clone(),
            upstream_remote: inputs.upstream_remote(),
            ..PushInputs::default()
        };
        Self {
            remote: default_remote(&for_remote),
            branch: initial_branch(inputs.upstream.as_deref()),
            mode,
            prune,
            ..Self::default()
        }
    }

    /// The remote name or URL the radios point at.
    fn destination(&self) -> &str {
        match self.target {
            Target::Remote => &self.remote,
            Target::Url => &self.url,
        }
    }

    /// The button's word: Fetch while only fetching.
    pub fn ok_label(&self) -> &'static str {
        if self.mode == Mode::Fetch {
            "Fetch"
        } else {
            "Pull"
        }
    }

    /// Checks the form and builds the command (`submit`), or says what is wrong.
    pub fn submit(&self) -> Result<Submit, String> {
        // 1. Without a target nothing is pulled.
        let target = self.destination().trim();
        if target.is_empty() {
            return Err("Specify a remote or URL to pull from.".to_owned());
        }
        // 2. Core refuses a name that starts with a dash or holds a line break, and the window ignores a refused command: say it here.
        let branch = self.branch.trim();
        if !is_plain(target) || !(branch.is_empty() || is_plain(branch)) {
            return Err("That input is not valid".to_owned());
        }
        // 3. The command: the branch only when it has text, `pruneTags` only with prune.
        let mut params = serde_json::json!({
            "remote": target,
            "strategy": self.mode.strategy(),
            "autoStash": self.auto_stash,
            "prune": self.prune,
            "pruneTags": self.prune && self.prune_tags,
            "tagOption": self.tags.word(),
        });
        if !branch.is_empty() {
            params["branch"] = serde_json::Value::String(branch.to_owned());
        }
        let verb = if self.mode == Mode::Fetch { "Fetch" } else { "Pull" };
        Ok(Submit {
            label: format!("{verb} {target}"),
            params,
        })
    }
}

/// A name core lets through (`check_name`): not starting with `-`, no line break or NUL.
fn is_plain(name: &str) -> bool {
    !name.starts_with('-') && !name.contains(['\n', '\r', '\0'])
}

/// Where everything sits, from the body's content corner (the original's render: 12 px between blocks, 4 px under a group box).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rows {
    /// The top of each group box's margin box: "Pull from", "Branch", "Merge options", "Tag options".
    pub groups: [f32; 4],
    /// The two prune boxes' lines.
    pub prune: f32,
    pub prune_tags: f32,
    /// The content's end (before an error box).
    pub end: f32,
}

/// The rows of the sheet.
pub fn rows() -> Rows {
    // 1. A form row: the caption, 4 px, then the box (24 px) or the row with a button (32 px).
    let boxed = CAPTION_LINE + CAPTION_GAP + FIELD_HEIGHT;
    let with_button = CAPTION_LINE + CAPTION_GAP + ROW_HEIGHT;
    // 2. A column of `n` radios: each a line, 4 px apart.
    let radios = |n: f32| n * CHOICE_ROW + (n - 1.0) * RADIO_GAP_Y;
    // 3. Each group box: its head, its content, 4 px under it and the dialog body's 12 px gap.
    let next = |top: f32, content: f32| top + GROUP_HEAD + content + GROUP_MARGIN_BOTTOM + BODY_GAP;
    let g0 = 0.0;
    let g1 = next(g0, CHOICE_ROW + with_button + boxed);
    let g2 = next(g1, boxed);
    let g3 = next(g2, radios(3.0));
    let prune = next(g3, radios(3.0));
    let prune_tags = prune + CHOICE_ROW + BODY_GAP;
    Rows {
        groups: [g0, g1, g2, g3],
        prune,
        prune_tags,
        end: prune_tags + CHOICE_ROW,
    }
}

/// A select whose list is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ListOf {
    Remote,
}

/// UI-only state of the dialog.
#[derive(Clone, Debug, Default)]
pub struct PullState {
    pub open: bool,
    /// "Manage remotes" was pressed: the toolbar opens the Remotes dialog over this one and clears it.
    pub manage_remotes: bool,
    pub form: PullForm,
    inputs: PullInputs,
    /// An explicit mode the dialog was opened with; it wins over the settings.
    explicit: Option<Mode>,
    /// `git.pruneOnFetch` and `git.defaultPullAction` as they were when the dialog opened.
    action: Option<PullAction>,
    /// True once a mode radio was pressed: the settings and `pull.rebase` no longer seed it.
    mode_touched: bool,
    /// The first frame: the first field takes the keyboard.
    opening: bool,
    list: Option<ListOf>,
    suggesting: bool,
    /// Where the select and the branch box sat last frame (their lists open under them).
    select_anchor: Option<Rect>,
    branch_anchor: Option<Rect>,
}

/// Opens the dialog with the repository's remotes and branches; it also asks for git's merged config (`pull.rebase`).
pub fn open(
    state: &mut PullState,
    view: &ReadView<'_>,
    session: SessionId,
    explicit: Option<Mode>,
    repo_path: Option<&str>,
    out: &mut Vec<Intent>,
) {
    // 1. What the form is filled from: the refs, and the settings (`git.defaultPullAction`, `git.pruneOnFetch`).
    let inputs = PullInputs::read(view, session);
    let git = view.slice::<SettingsState>().map(|s| s.settings().git.clone());
    let action = git.as_ref().map_or(PullAction::Merge, |g| g.default_pull_action);
    let prune = git.is_some_and(|g| g.prune_on_fetch);
    state.form = PullForm::initial(&inputs, seed_mode(explicit, action, false), prune);
    state.inputs = inputs;
    state.explicit = explicit;
    state.action = Some(action);
    state.mode_touched = false;
    state.open = true;
    state.opening = true;
    state.list = None;
    state.suggesting = false;
    // 2. git's merged config says whether a plain pull rebases (`pull.rebase`); the answer arrives later and the form follows it.
    let mut params = serde_json::json!({ "scope": "effective" });
    if let Some(path) = repo_path {
        params["repoPath"] = serde_json::json!(path);
    }
    out.push(Intent::run("settings.loadConfig", params));
}

/// Draws the dialog when it is open and applies what the user did: Pull runs the command and opens the process sheet, Cancel, the
/// close control and Escape close it, Enter pulls.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut PullState,
    sheet: &mut SheetState,
    out: &mut Vec<Intent>,
) {
    if !state.open {
        return;
    }
    // 1. Until the person picks a mode, it follows the settings and git's `pull.rebase` (the config arrives after the dialog opened).
    if !state.mode_touched {
        let rebase = view
            .slice::<SettingsState>()
            .map(SettingsState::config)
            .filter(|c| c.scope.as_deref() == Some("effective"))
            .is_some_and(pull_rebase_configured);
        state.form.mode = seed_mode(state.explicit, state.action.unwrap_or(PullAction::Merge), rebase);
    }
    // 2. The sheet: Pull waits for the overview (the original disables it while it loads).
    let ready = view
        .session::<RefsState>(session)
        .and_then(RefsState::overview)
        .is_some();
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: state.form.ok_label(),
            test_id: "dialog-ok",
            primary: true,
            enabled: ready,
        },
    ];
    let spec = SheetSpec {
        test_id: DIALOG_ID,
        title: "Pull",
        icon: "pull",
        tint: Tint::Accent,
        width: WIDTH,
        leading: Some(Leading {
            test_id: "pull-autostash",
            label: "Auto stash",
            open: false,
            check: Some(state.form.auto_stash),
        }),
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: false,
    };
    let opening = state.opening;
    let outcome = show_sheet(ctx, &spec, |ui| draw(ui, state, opening));
    state.opening = false;
    if outcome.leading {
        state.form.auto_stash = !state.form.auto_stash;
    }
    // 3. The lists of the select and of the branch box, above the sheet.
    show_remote_list(ctx, state);
    show_branch_list(ctx, state);
    // 4. Escape closes an open list first, then the dialog; Cancel and the close control close it.
    let pressed = outcome.pressed.as_deref();
    if outcome.escape && (state.list.is_some() || state.suggesting) {
        state.list = None;
        state.suggesting = false;
        return;
    }
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        state.open = false;
        return;
    }
    // 5. Pull (or Enter) checks the form; the dialog closes and the command runs in the process sheet.
    if (pressed == Some("dialog-ok") || outcome.enter) && ready {
        match state.form.submit() {
            Ok(go) => {
                state.open = false;
                process_sheet::begin(sheet, view, session, &go.label);
                out.push(Intent::Run {
                    id: "remote.pull".to_owned(),
                    params: go.params,
                    repo: Some(session.0),
                });
            }
            Err(message) => state.form.error = Some(message),
        }
    }
}

/// The list of the remote select: the remotes, the chosen one checked.
fn show_remote_list(ctx: &Context, st: &mut PullState) {
    if st.list != Some(ListOf::Remote) {
        return;
    }
    let Some(anchor) = st.select_anchor else {
        return;
    };
    let rows: Vec<Entry> = st
        .inputs
        .remotes
        .iter()
        .map(|name| {
            Entry::Row(Row {
                id: name.clone(),
                test_id: "pull-remote-option".to_owned(),
                label: name.clone(),
                lead: Lead::Check(*name == st.form.remote),
                shortcut: None,
                enabled: true,
                tooltip: None,
            })
        })
        .collect();
    let outcome = popover_menu::show_ordered(
        ctx,
        "pull-remote-list",
        anchor,
        anchor.width(),
        &rows,
        &mut [],
        false,
        egui::Order::Debug,
    );
    if let Some(chosen) = outcome.chosen {
        st.form.remote = chosen;
        st.list = None;
    } else if outcome.close || rows.is_empty() {
        st.list = None;
    }
}

/// The remote's branches that contain what was typed, under the box (the browser's `<datalist>`): a press on one fills the box.
fn show_branch_list(ctx: &Context, st: &mut PullState) {
    let (Some(anchor), true) = (st.branch_anchor, st.suggesting) else {
        return;
    };
    let names = branches_of(&st.form.remote, &st.inputs.remote_branches);
    let rows: Vec<Entry> = matching(&names, &st.form.branch)
        .into_iter()
        .map(|name| {
            Entry::Row(Row {
                id: name.clone(),
                test_id: "pull-branch-option".to_owned(),
                label: name,
                lead: Lead::Check(false),
                shortcut: None,
                enabled: true,
                tooltip: None,
            })
        })
        .collect();
    if rows.is_empty() {
        st.suggesting = false;
        return;
    }
    let outcome = popover_menu::show_ordered(
        ctx,
        "pull-branch-list",
        anchor,
        anchor.width(),
        &rows,
        &mut [],
        false,
        egui::Order::Debug,
    );
    if let Some(chosen) = outcome.chosen {
        st.form.branch = chosen;
        st.suggesting = false;
    } else if outcome.close {
        st.suggesting = false;
    }
}

/// The body: four group boxes, the two prune boxes and the red box.
fn draw(ui: &mut Ui, st: &mut PullState, opening: bool) {
    let origin = ui.cursor().min;
    let at = |y: f32| Pos2::new(origin.x, origin.y + y);
    let r = rows();
    let (remote_on, url_on) = crate::push_dialog::fields_enabled(st.form.target);
    // 1. "Pull from": the two radios, then "Remote" with its select and "Manage remotes", then "URL".
    let g0 = r.groups[0];
    group_head(ui, at(g0), BODY_WIDTH, "Pull from", "pull-group-from");
    let radios_y = g0 + GROUP_HEAD;
    let (remote_pressed, remote_width) = radio(
        ui,
        at(radios_y),
        "Remote",
        st.form.target == Target::Remote,
        "pull-target-remote",
    );
    if remote_pressed {
        st.form.target = Target::Remote;
    }
    let (url_pressed, _) = radio(
        ui,
        Pos2::new(origin.x + remote_width + RADIO_GAP_X, origin.y + radios_y),
        "URL",
        st.form.target == Target::Url,
        "pull-target-url",
    );
    if url_pressed {
        st.form.target = Target::Url;
    }
    let remote_caption = radios_y + CHOICE_ROW;
    caption(ui, at(remote_caption), BODY_WIDTH, "Remote");
    let row_top = remote_caption + CAPTION_LINE + CAPTION_GAP;
    let manage = NativeButton {
        label: Some("Manage remotes"),
        tone: Tone::Default,
        height: ROW_HEIGHT,
        font_size: 14.0,
        padding_x: 15.0,
        label_dy: DIALOG_LABEL_DY,
        test_id: Some("pull-manage-remotes"),
        ..NativeButton::default()
    };
    let manage_width = button_auto_width(ui, &manage);
    let select_rect = Rect::from_min_size(
        at(row_top + (ROW_HEIGHT - FIELD_HEIGHT) / 2.0),
        Vec2::new(BODY_WIDTH - FIELD_GAP - manage_width, FIELD_HEIGHT),
    );
    st.select_anchor = Some(select_rect);
    let select = select_box(ui, select_rect, &st.form.remote.clone(), remote_on, "pull-remote");
    // The first field of the form takes the keyboard (`focusFirstField`: the select comes before the text boxes).
    if opening {
        select.request_focus();
    }
    if select.clicked() {
        st.list = Some(ListOf::Remote);
    }
    let manage_rect = Rect::from_min_size(
        Pos2::new(select_rect.max.x + FIELD_GAP, at(row_top).y),
        Vec2::new(manage_width, ROW_HEIGHT),
    );
    if native_button_at(ui, manage_rect, &manage).clicked() {
        st.manage_remotes = true;
    }
    let url_caption = remote_caption + CAPTION_LINE + CAPTION_GAP + ROW_HEIGHT;
    caption(ui, at(url_caption), BODY_WIDTH, "URL");
    text_box_hinted(
        ui,
        Rect::from_min_size(
            at(url_caption + CAPTION_LINE + CAPTION_GAP),
            Vec2::new(BODY_WIDTH, FIELD_HEIGHT),
        ),
        &mut st.form.url,
        url_on,
        Some("pull-url"),
        "",
    );
    // 2. "Branch": the remote branch, offered the remote's branches while it is used.
    let g1 = r.groups[1];
    group_head(ui, at(g1), BODY_WIDTH, "Branch", "pull-group-branch");
    let branch_caption = g1 + GROUP_HEAD;
    caption(ui, at(branch_caption), BODY_WIDTH, "Remote branch");
    let branch_rect = Rect::from_min_size(
        at(branch_caption + CAPTION_LINE + CAPTION_GAP),
        Vec2::new(BODY_WIDTH, FIELD_HEIGHT),
    );
    st.branch_anchor = Some(branch_rect);
    let before = st.form.branch.clone();
    let branch = text_box_hinted(
        ui,
        branch_rect,
        &mut st.form.branch,
        true,
        Some("pull-branch"),
        "",
    );
    if branch.clicked() || st.form.branch != before {
        st.suggesting = true;
    }
    // 3. "Merge options" and "Tag options": three radios each, a line and 4 px apart.
    group_head(
        ui,
        at(r.groups[2]),
        BODY_WIDTH,
        "Merge options",
        "pull-group-merge",
    );
    for (i, mode) in Mode::ALL.into_iter().enumerate() {
        let y = r.groups[2] + GROUP_HEAD + i as f32 * (CHOICE_ROW + RADIO_GAP_Y);
        if radio(ui, at(y), mode.label(), st.form.mode == mode, mode.test_id()).0 {
            st.form.mode = mode;
            st.mode_touched = true;
        }
    }
    group_head(ui, at(r.groups[3]), BODY_WIDTH, "Tag options", "pull-group-tags");
    for (i, tags) in Tags::ALL.into_iter().enumerate() {
        let y = r.groups[3] + GROUP_HEAD + i as f32 * (CHOICE_ROW + RADIO_GAP_Y);
        if radio(ui, at(y), tags.label(), st.form.tags == tags, tags.test_id()).0 {
            st.form.tags = tags;
        }
    }
    // 4. The two prune boxes; the second only counts with the first.
    let box_dy = (CHOICE_ROW - gx_ui_kit::widgets::form::CHOICE_SIZE) / 2.0;
    let prune = choice_enabled(
        ui,
        at(r.prune + box_dy),
        "Prune remote branches",
        st.form.prune,
        "pull-prune",
        true,
    );
    if prune.clicked() {
        st.form.prune = !st.form.prune;
    }
    let prune_tags = choice_enabled(
        ui,
        at(r.prune_tags + box_dy),
        "Prune remote branches and tags",
        st.form.prune_tags,
        "pull-prune-tags",
        st.form.prune,
    );
    if prune_tags.clicked() && st.form.prune {
        st.form.prune_tags = !st.form.prune_tags;
    }
    // 5. The red box, 12 px under the last row.
    let error_height = error_box(ui, at(r.end + BODY_GAP), BODY_WIDTH, st.form.error.as_deref());
    let total = r.end
        + if error_height > 0.0 {
            BODY_GAP + error_height
        } else {
            0.0
        };
    ui.allocate_space(Vec2::new(BODY_WIDTH, total));
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_feature_settings::ConfigEntryView;
    use serde_json::json;

    fn inputs() -> PullInputs {
        PullInputs {
            remotes: vec!["backup".to_owned(), "origin".to_owned()],
            upstream: Some("origin/feature/login".to_owned()),
            remote_branches: vec![
                ("origin".to_owned(), "origin/main".to_owned()),
                ("origin".to_owned(), "origin/feature/login".to_owned()),
                ("backup".to_owned(), "backup/main".to_owned()),
            ],
        }
    }

    fn config(entries: &[(&str, &str)]) -> ConfigView {
        ConfigView {
            scope: Some("effective".to_owned()),
            entries: entries
                .iter()
                .map(|(k, v)| ConfigEntryView {
                    key: (*k).to_owned(),
                    value: (*v).to_owned(),
                    origin: None,
                })
                .collect(),
            ..ConfigView::default()
        }
    }

    /// Spec: `upstream.slice(upstream.indexOf("/") + 1)`: the branch is what follows the first slash; with no slash the whole text.
    #[test]
    fn the_box_starts_with_the_upstreams_branch() {
        assert_eq!(initial_branch(Some("origin/main")), "main");
        assert_eq!(initial_branch(Some("origin/feature/login")), "feature/login");
        assert_eq!(initial_branch(Some("main")), "main");
        assert_eq!(initial_branch(None), "");
    }

    /// Spec: the list offers the branches whose `remote` is the chosen one, without the `remote/` in front.
    #[test]
    fn the_list_offers_the_chosen_remotes_branches() {
        let i = inputs();
        assert_eq!(
            branches_of("origin", &i.remote_branches),
            ["main", "feature/login"]
        );
        assert_eq!(branches_of("backup", &i.remote_branches), ["main"]);
        assert!(branches_of("nowhere", &i.remote_branches).is_empty());
    }

    /// Spec: an explicit mode wins; otherwise the setting; a plain merge becomes a rebase when `pull.rebase` asks, a chosen "only fetch"
    /// does not.
    #[test]
    fn the_mode_comes_from_the_menu_then_the_setting_then_pull_rebase() {
        assert_eq!(
            seed_mode(Some(Mode::Fetch), PullAction::Rebase, true),
            Mode::Fetch
        );
        assert_eq!(seed_mode(None, PullAction::Merge, false), Mode::Merge);
        assert_eq!(seed_mode(None, PullAction::Rebase, false), Mode::Rebase);
        assert_eq!(seed_mode(None, PullAction::Fetch, false), Mode::Fetch);
        assert_eq!(seed_mode(None, PullAction::Merge, true), Mode::Rebase);
        assert_eq!(seed_mode(None, PullAction::Fetch, true), Mode::Fetch);
        assert_eq!(
            seed_mode(Some(Mode::Merge), PullAction::Merge, true),
            Mode::Merge,
            "an explicit merge is not turned into a rebase"
        );
    }

    /// Spec (`isPullRebaseConfigured`): the last entry for `pull.rebase` decides, and any value but `false` means rebase.
    #[test]
    fn pull_rebase_is_any_value_but_false_in_the_last_entry() {
        assert!(!pull_rebase_configured(&config(&[])));
        assert!(pull_rebase_configured(&config(&[("pull.rebase", "true")])));
        assert!(pull_rebase_configured(&config(&[("pull.rebase", "merges")])));
        assert!(pull_rebase_configured(&config(&[("pull.rebase", "interactive")])));
        assert!(!pull_rebase_configured(&config(&[("pull.rebase", "false")])));
        assert!(
            !pull_rebase_configured(&config(&[("pull.rebase", "true"), ("pull.rebase", "false")])),
            "a later entry overrides an earlier one"
        );
        assert!(pull_rebase_configured(&config(&[
            ("pull.rebase", "false"),
            ("user.name", "x"),
            ("pull.rebase", "true")
        ])));
    }

    /// Spec: the remote is the upstream's remote (else origin, else the first), the branch the upstream's, the mode and prune as given.
    #[test]
    fn the_form_starts_on_the_upstream() {
        let f = PullForm::initial(&inputs(), Mode::Rebase, true);
        assert_eq!(f.target, Target::Remote);
        assert_eq!(f.remote, "origin");
        assert_eq!(f.branch, "feature/login");
        assert_eq!(f.mode, Mode::Rebase);
        assert!(f.prune && !f.prune_tags && !f.auto_stash);
        assert_eq!(f.tags, Tags::Default);
        let mut no_upstream = inputs();
        no_upstream.upstream = None;
        let g = PullForm::initial(&no_upstream, Mode::Merge, false);
        assert_eq!(g.remote, "origin", "origin when it exists and nothing is tracked");
        assert_eq!(g.branch, "");
    }

    /// Spec: the OK button says Fetch while the mode is "only fetch", Pull otherwise.
    #[test]
    fn the_button_says_fetch_while_only_fetching() {
        let mut f = PullForm::initial(&inputs(), Mode::Merge, false);
        assert_eq!(f.ok_label(), "Pull");
        f.mode = Mode::Rebase;
        assert_eq!(f.ok_label(), "Pull");
        f.mode = Mode::Fetch;
        assert_eq!(f.ok_label(), "Fetch");
    }

    /// Spec (`submit`): the target is trimmed; the branch only when it has text; strategy, auto stash, prune, `pruneTags` only with
    /// prune, `tagOption`; the label is `Pull <target>`.
    #[test]
    fn pull_sends_what_the_form_says() {
        let mut f = PullForm::initial(&inputs(), Mode::Merge, false);
        let go = f.submit().unwrap();
        assert_eq!(go.label, "Pull origin");
        assert_eq!(
            go.params,
            json!({
                "remote": "origin", "branch": "feature/login", "strategy": "merge",
                "autoStash": false, "prune": false, "pruneTags": false, "tagOption": "default"
            })
        );
        f.mode = Mode::Rebase;
        f.auto_stash = true;
        f.prune = true;
        f.prune_tags = true;
        f.tags = Tags::All;
        f.branch = "  main  ".to_owned();
        let go = f.submit().unwrap();
        assert_eq!(
            go.params,
            json!({
                "remote": "origin", "branch": "main", "strategy": "rebase",
                "autoStash": true, "prune": true, "pruneTags": true, "tagOption": "all"
            })
        );
        // `pruneTags` is only sent with prune.
        f.prune = false;
        assert_eq!(f.submit().unwrap().params["pruneTags"], json!(false));
        // An empty branch is left out.
        f.branch = "   ".to_owned();
        assert!(f.submit().unwrap().params.get("branch").is_none());
    }

    /// Spec: only fetching is the `fetch-only` strategy and the label says Fetch; a URL is the target when the URL radio is on, trimmed.
    #[test]
    fn only_fetching_and_a_url_target() {
        let mut f = PullForm::initial(&inputs(), Mode::Fetch, false);
        f.tags = Tags::None;
        let go = f.submit().unwrap();
        assert_eq!(go.label, "Fetch origin");
        assert_eq!(go.params["strategy"], json!("fetch-only"));
        assert_eq!(go.params["tagOption"], json!("none"));
        f.target = Target::Url;
        f.url = "  https://example.com/r.git ".to_owned();
        let go = f.submit().unwrap();
        assert_eq!(go.label, "Fetch https://example.com/r.git");
        assert_eq!(go.params["remote"], json!("https://example.com/r.git"));
    }

    /// Spec: no target is "Specify a remote or URL to pull from."; core also refuses a name that starts with a dash (and the window
    /// ignores a refused command), so the sheet says so itself.
    #[test]
    fn what_cannot_be_pulled_is_said_in_the_red_box() {
        let mut f = PullForm::initial(&inputs(), Mode::Merge, false);
        f.target = Target::Url;
        f.url = "   ".to_owned();
        assert_eq!(f.submit().unwrap_err(), "Specify a remote or URL to pull from.");
        f.url = "--upload-pack=x".to_owned();
        assert_eq!(f.submit().unwrap_err(), "That input is not valid");
        f.url = "https://example.com/r.git".to_owned();
        f.branch = "-x".to_owned();
        assert_eq!(f.submit().unwrap_err(), "That input is not valid");
    }

    /// The original's render of the sheet (harness measurement, 640 px wide): groups start 0, 169.80, 271.20 and 390.40 px under the
    /// content corner, the prune boxes 509.60 and 539.15, the content ends at 556.70.
    #[test]
    fn the_rows_are_where_the_originals_render_puts_them() {
        let r = rows();
        let near = |a: f32, b: f32| (a - b).abs() < 0.06;
        assert!(near(r.groups[0], 0.0), "{r:?}");
        assert!(near(r.groups[1], 169.80), "{r:?}");
        assert!(near(r.groups[2], 271.20), "{r:?}");
        assert!(near(r.groups[3], 390.40), "{r:?}");
        assert!(near(r.prune, 509.60), "{r:?}");
        assert!(near(r.prune_tags, 539.15), "{r:?}");
        assert!(near(r.end, 556.70), "{r:?}");
    }
}
