//! The Push dialog (`dialogs/remote-dialogs.tsx` `PushDialog`): where to push, which branch, and the command the Push button runs.
//! The drawing is the kit's panel and form controls; every position below is relative to the content's top-left corner and comes from
//! the reference dump and picture `019` (content origin = window 323,203).

use egui::{Align2, Context, FontId, Pos2, Rect, Stroke, Ui, Vec2};
use gx_feature_refs::RefsState;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice, select_box, text_box, underline_tabs, TabSpec, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{native_button_at, NativeButton, Tone, DIALOG_LABEL_DY, TEXT_NUDGE_Y};
use gx_ui_kit::widgets::panel::{show_panel, PanelSpec};
use gx_ui_kit::widgets::popover_menu::{self, Entry, Lead, Row};
use gx_ui_kit::widgets::sheet::FooterButton;

use crate::confirm_dialog::{is_asked, Answer, Asking, ConfirmState, Confirmation};
use crate::process_sheet::{self, SheetState};
use crate::Intent;

/// The dialog's size (`width={660} height={470}`).
const WIDTH: f32 = 660.0;
const HEIGHT: f32 = 470.0;
/// The content's width and the height of everything down to the tab block's end (`.push-tabs { height: 250px }` from y 131).
const CONTENT_WIDTH: f32 = 622.0;
const CONTENT_HEIGHT: f32 = 381.0;
/// Offsets from the content's top-left corner.
const GROUP_RULE_Y: f32 = 10.0;
const LEGEND_Y: f32 = 27.0;
const RADIO_Y: f32 = 43.0;
const RADIO_URL_X: f32 = 83.0;
const LABEL_RIGHT_X: f32 = 199.0;
const FIELD_X: f32 = 209.0;
const REMOTE_ROW_Y: f32 = 63.0;
const URL_ROW_Y: f32 = 98.0;
const REMOTE_SELECT_W: f32 = 265.0;
const URL_W: f32 = 413.0;
const MANAGE_X: f32 = 480.0;
const MANAGE_W: f32 = 142.0;
const TABS_Y: f32 = 131.0;
const BRANCH_ROW_Y: f32 = 175.0;
const BRANCH_LABEL_RIGHT_X: f32 = 202.0;
const BRANCH_SELECT_X: f32 = 212.0;
const BRANCH_SELECT_W: f32 = 158.0;
const TO_X: f32 = 376.0;
const TARGET_X: f32 = 394.0;
const TARGET_W: f32 = 220.0;
const OPTIONS_X: f32 = 8.0;
const OPTIONS_Y: f32 = 206.0;
const OPTIONS_W: f32 = 606.0;
/// The checkboxes of the options: 6 px under the button, 4 px in, 21 px apart.
const CHECK_X: f32 = 12.0;
const CHECK_Y: f32 = 244.0;
const CHECK_STEP: f32 = 21.0;

/// "Push tags": the select takes what the branch row leaves of the page (x 212 to 614); "Force push" sits 6 px under the row.
const TAG_SELECT_W: f32 = 402.0;
const TAG_FORCE_X: f32 = 8.0;
const TAG_FORCE_Y: f32 = 207.36;

/// "Push multiple branches": the page (strip 33 px under the tabs' top) holds the table and the three buttons and scrolls when they
/// are taller than its 217 px. Offsets below are from the page's top-left corner.
const PAGE_Y: f32 = 164.09;
const PAGE_HEIGHT: f32 = 217.0;
const TABLE_X: f32 = 8.0;
const TABLE_Y: f32 = 8.0;
const TABLE_WIDTH: f32 = 606.0;
/// `border-collapse: collapse` gives each side half of the 1 px border to the cells.
const TABLE_EDGE: f32 = 0.5;
const HEADER_HEIGHT: f32 = 38.69;
const ROW_HEIGHT: f32 = 33.0;
/// `padding: 4px 8px` of a cell.
const CELL_PAD_X: f32 = 8.0;
/// The text box of a row is 164 px wide (an input's own width) and 24 high, 4.5 px under the row's top; a checkbox is 6.56 px under it.
const ROW_BOX_WIDTH: f32 = 164.0;
const ROW_BOX_Y: f32 = 4.5;
const ROW_CHECK_Y: f32 = 6.56;
/// The columns' widths (the table sizes itself from its content; these are the widths the original gives it for the demo repository,
/// whose longest branch name is `feature/login`).
const COLUMNS: [(&str, f32); 6] = [
    ("Local Branch", 99.38),
    ("Remote Branch", 180.0),
    ("Ahead/Behind", 105.22),
    ("Push", 48.77),
    ("Force", 55.2),
    ("Delete Remote Branch", 116.44),
];
/// The buttons under the table: 17 px below it (4 px gap, 4 px margin, 9 px of the row), 32 px high; their x and width.
const BUTTONS_BELOW: f32 = 17.0;
const BUTTONS: [(&str, &str, f32, f32); 3] = [
    ("Select all", "push-select-all", 8.0, 90.22),
    ("Select tracked", "push-select-tracked", 106.22, 125.36),
    ("Unselect all", "push-unselect-all", 239.58, 107.16),
];

/// The error line under the tab block: 8 px below it, 16 px high.
const ERROR_GAP: f32 = 8.0;
const ERROR_LINE: f32 = 16.0;

/// The id of the dialog's node.
const DIALOG_ID: &str = "push-dialog";

/// Where a push goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Target {
    #[default]
    Remote,
    Url,
}

/// The dialog's tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PushTab {
    #[default]
    Branch,
    Tags,
    Multiple,
}

/// What the form is filled from: the repository's remotes and branches.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PushInputs {
    pub remotes: Vec<String>,
    pub current_branch: Option<String>,
    /// The remote the current branch's upstream lives on.
    pub upstream_remote: Option<String>,
    pub local_branches: Vec<String>,
    /// The repository's tags (the "Push tags" select offers them after "All tags").
    pub tags: Vec<String>,
    /// One entry per local branch with its upstream and its distance from it (the rows of "Push multiple branches").
    pub tracking: Vec<Tracked>,
}

/// A local branch, its upstream (`origin/main`) and how far apart they are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tracked {
    pub name: String,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
}

impl PushInputs {
    /// Reads them from the repository's refs and overview.
    pub fn read(view: &ReadView<'_>, session: SessionId) -> Self {
        let Some(refs) = view.session::<RefsState>(session) else {
            return Self::default();
        };
        let local_branches = refs.branches().iter().map(|r| r.name.clone()).collect();
        let tags = refs.tags().iter().map(|r| r.name.clone()).collect();
        let Some(overview) = refs.overview() else {
            return Self {
                local_branches,
                tags,
                ..Self::default()
            };
        };
        // The upstream is `origin/main`: the remote is what comes before the first slash.
        let upstream_remote = overview
            .tracking
            .iter()
            .find(|t| Some(&t.name) == overview.current_branch.as_ref())
            .and_then(|t| t.upstream.as_deref())
            .and_then(|u| u.split('/').next())
            .map(str::to_owned);
        Self {
            remotes: overview.remotes.iter().map(|r| r.name.clone()).collect(),
            current_branch: overview.current_branch.clone(),
            upstream_remote,
            local_branches,
            tags,
            tracking: overview
                .tracking
                .iter()
                .map(|t| Tracked {
                    name: t.name.clone(),
                    upstream: t.upstream.clone(),
                    ahead: t.ahead,
                    behind: t.behind,
                })
                .collect(),
        }
    }
}

/// One row of "Push multiple branches" (`MultiRow`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiRow {
    pub local: String,
    pub remote_branch: String,
    pub push: bool,
    pub force: bool,
    pub delete: bool,
    /// `ahead / behind`, as the table shows it.
    pub ahead_behind: String,
}

/// The rows the table opens with: a row per local branch aiming at its upstream's name (its own name without an upstream); only the
/// current branch is ticked.
pub fn multi_rows(inputs: &PushInputs) -> Vec<MultiRow> {
    inputs
        .tracking
        .iter()
        .map(|entry| MultiRow {
            local: entry.name.clone(),
            // 1. The upstream is `remote/branch`: the branch is what follows the first slash (it may hold slashes itself).
            remote_branch: match &entry.upstream {
                Some(upstream) => upstream
                    .split_once('/')
                    .map_or(upstream.as_str(), |(_, branch)| branch)
                    .to_owned(),
                None => entry.name.clone(),
            },
            // 2. Only the branch that is checked out starts ticked.
            push: inputs.current_branch.as_deref() == Some(entry.name.as_str()),
            force: false,
            delete: false,
            ahead_behind: format!("{} / {}", entry.ahead, entry.behind),
        })
        .collect()
}

/// `getDefaultRemote`: the current branch's upstream remote when it is a configured one, else `origin`, else the first remote.
pub fn default_remote(inputs: &PushInputs) -> String {
    // 1. The upstream's remote, when the repository still has it.
    if let Some(tracked) = &inputs.upstream_remote {
        if inputs.remotes.contains(tracked) {
            return tracked.clone();
        }
    }
    // 2. `origin`, if it exists.
    if inputs.remotes.iter().any(|r| r == "origin") {
        return "origin".to_owned();
    }
    // 3. The first remote, or the word `origin` when there is none.
    inputs
        .remotes
        .first()
        .cloned()
        .unwrap_or_else(|| "origin".to_owned())
}

/// Which of the two fields the radios enable: `(remote select, URL box)`.
pub fn fields_enabled(target: Target) -> (bool, bool) {
    (target == Target::Remote, target == Target::Url)
}

/// The strip's index of a tab.
pub fn tab_index(tab: PushTab) -> usize {
    match tab {
        PushTab::Branch => 0,
        PushTab::Tags => 1,
        PushTab::Multiple => 2,
    }
}

/// The tab at a strip index; an index past the strip keeps the first tab.
pub fn tab_at(index: usize) -> PushTab {
    match index {
        1 => PushTab::Tags,
        2 => PushTab::Multiple,
        _ => PushTab::Branch,
    }
}

/// What the options button offers: it hides the options when they are shown.
pub fn options_label(shown: bool) -> &'static str {
    if shown {
        "Hide options"
    } else {
        "Show options"
    }
}

/// The checkboxes under "Show options".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PushOption {
    /// `-u`: the branch starts tracking what it pushed.
    Track,
    ForceLease,
    Force,
}

impl PushOption {
    /// In the order they are drawn, top to bottom.
    pub const ALL: [PushOption; 3] = [PushOption::Track, PushOption::ForceLease, PushOption::Force];

    pub fn label(self) -> &'static str {
        match self {
            PushOption::Track => "Replace tracking reference",
            PushOption::ForceLease => "Force with lease",
            PushOption::Force => "Force push",
        }
    }

    pub fn test_id(self) -> &'static str {
        match self {
            PushOption::Track => "push-track",
            PushOption::ForceLease => "push-force-lease",
            PushOption::Force => "push-force",
        }
    }
}

/// What the Push button starts: the operation's label (the sheet's title follows it) and the command's parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct Submit {
    pub label: String,
    /// The core command: `remote.push`, `remote.pushTags` or `remote.pushRefs`.
    pub command: &'static str,
    pub params: serde_json::Value,
    /// Whether the question is the force one (`isForcing`).
    pub forcing: bool,
    /// The remote name or URL, trimmed (the question names it).
    pub destination: String,
    /// The branches this push removes from the remote (rows with Delete ticked).
    pub deletes: Vec<String>,
}

impl Submit {
    /// The question to ask before this push. A push that deletes asks its own: red, and no setting turns it off, because a deleted
    /// branch cannot be taken back from here. One question covers the whole push, so a forced row is warned about in it.
    pub fn question(&self) -> Confirmation {
        let plain = question(self.forcing, &self.destination);
        // 1. Nothing is deleted: the force or the plain question, as the settings decide.
        if self.deletes.is_empty() {
            return plain;
        }
        // 2. Name what goes; one branch is named in the title too.
        let what = match self.deletes.as_slice() {
            [one] => format!("\"{one}\""),
            many => format!("{} branches", many.len()),
        };
        let mut message = format!(
            "This removes {} from the remote. Commits that are only there could be lost.",
            self.deletes.join(", ")
        );
        if self.forcing {
            message = format!("{message} {}", plain.message);
        }
        Confirmation {
            question: format!("Delete {what} on \"{}\"?", self.destination),
            message,
            ok_label: "Delete and Push".to_owned(),
            danger: true,
            asking: Asking::Always,
            ..plain
        }
    }

    /// The parameters once the person has agreed (or turned the question off): a plain force push also carries `confirmed`, which
    /// core demands before it runs one. A push that deletes a remote branch needs it too: the person answered that question.
    pub fn consented(&self) -> serde_json::Value {
        let mut params = self.params.clone();
        if self.forcing || !self.deletes.is_empty() {
            params["confirmed"] = serde_json::Value::Bool(true);
        }
        params
    }
}

/// The question asked before a push (`confirmAndPush`): the force one while `confirmations.forcePush` is on, the plain one while
/// `confirmations.push` is on. `on_ok` is empty: the dialog starts the push itself when the answer is yes.
pub fn question(forcing: bool, destination: &str) -> Confirmation {
    // 1. The force question names what is at stake; the plain one is short.
    let (question, message, ok_label, asking) = if forcing {
        (
            format!("Force-push to \"{destination}\"?"),
            "This can overwrite commits on the remote that aren't in your local history. Anyone else's work not yet fetched could be lost.",
            "Force Push",
            Asking::ForcePush,
        )
    } else {
        (
            format!("Push to \"{destination}\"?"),
            "This uploads your local commits to the remote.",
            "Push",
            Asking::Push,
        )
    };
    Confirmation {
        question,
        message: message.to_owned(),
        ok_label: ok_label.to_owned(),
        cancel_label: "Cancel".to_owned(),
        danger: forcing,
        asking,
        on_ok: Vec::new(),
        token: Some(TOKEN),
    }
}

/// The question's token: the dialog is told how it ended and starts the push itself.
const TOKEN: &str = "push-dialog";

/// The form's values.
#[derive(Clone, Debug, Default)]
pub struct PushForm {
    pub target: Target,
    pub remote: String,
    pub url: String,
    pub local_branch: String,
    pub remote_branch: String,
    pub tab: PushTab,
    pub show_options: bool,
    /// "Replace tracking reference": `-u`.
    pub track: bool,
    pub force_lease: bool,
    pub force: bool,
    /// "Tag to push": a tag's name, or empty for "All tags".
    pub tag: String,
    /// The tags tab's "Force push".
    pub force_tag: bool,
    /// The rows of "Push multiple branches".
    pub rows: Vec<MultiRow>,
    pub error: Option<String>,
}

impl PushForm {
    /// The form as it opens: the default remote and the current branch (the target text follows it).
    pub fn initial(inputs: &PushInputs) -> Self {
        let branch = inputs.current_branch.clone().unwrap_or_default();
        Self {
            remote: default_remote(inputs),
            local_branch: branch.clone(),
            remote_branch: branch,
            rows: multi_rows(inputs),
            ..Self::default()
        }
    }

    /// "Select all": every row is pushed.
    pub fn select_all(&mut self) {
        self.rows.iter_mut().for_each(|row| row.push = true);
    }

    /// "Select tracked": the rows that are not `0 / 0` away from their upstream.
    pub fn select_tracked(&mut self) {
        // The original compares the text of the column with "0 / 0".
        self.rows
            .iter_mut()
            .for_each(|row| row.push = row.ahead_behind != "0 / 0");
    }

    /// "Unselect all": no row is pushed (their Force and Delete ticks stay).
    pub fn unselect_all(&mut self) {
        self.rows.iter_mut().for_each(|row| row.push = false);
    }

    /// `isForcing`: whether the push of the shown tab overwrites what the remote has (or may), which is what the question is asked about.
    pub fn forcing(&self) -> bool {
        match self.tab {
            PushTab::Tags => self.force_tag,
            // Only a row that is pushed counts; a Force tick on any other row is ignored.
            PushTab::Multiple => self.rows.iter().any(|row| row.push && row.force),
            // The lease is a force for the question, though not for core.
            PushTab::Branch => self.force || self.force_lease,
        }
    }

    /// Whether an option is ticked.
    pub fn option(&self, option: PushOption) -> bool {
        match option {
            PushOption::Track => self.track,
            PushOption::ForceLease => self.force_lease,
            PushOption::Force => self.force,
        }
    }

    /// Ticks an option that is clear and clears one that is ticked.
    pub fn toggle(&mut self, option: PushOption) {
        let on = self.option(option);
        match option {
            PushOption::Track => self.track = !on,
            PushOption::ForceLease => self.force_lease = !on,
            PushOption::Force => self.force = !on,
        }
    }

    /// Choosing a branch in the select also sets the target text (`setLocalBranch(value); setRemoteBranch(value)`).
    pub fn choose_branch(&mut self, branch: &str) {
        self.local_branch = branch.to_owned();
        self.remote_branch = branch.to_owned();
    }

    /// The remote name or URL the radios point at, trimmed.
    fn destination(&self) -> &str {
        match self.target {
            Target::Remote => self.remote.trim(),
            Target::Url => self.url.trim(),
        }
    }

    /// Checks the form and builds the command (`submit`, `runPush`), or says what is wrong.
    pub fn submit(&self) -> Result<Submit, String> {
        // 1. Without a destination nothing is pushed.
        let to = self.destination();
        if to.is_empty() {
            return Err("Specify a remote or URL to push to.".to_owned());
        }
        // 2. The shown tab decides the command and its parameters.
        let (command, params) = match self.tab {
            PushTab::Branch => ("remote.push", self.branch_params(to)),
            PushTab::Tags => ("remote.pushTags", self.tag_params(to)),
            PushTab::Multiple => ("remote.pushRefs", self.refs_params(to)?),
        };
        // 3. Only the multiple tab can delete.
        let deletes = match self.tab {
            PushTab::Multiple => self
                .rows
                .iter()
                .filter(|row| row.delete)
                .map(|row| row.remote_branch.clone())
                .collect(),
            PushTab::Branch | PushTab::Tags => Vec::new(),
        };
        Ok(Submit {
            label: format!("Push {to}"),
            command,
            params,
            forcing: self.forcing(),
            destination: to.to_owned(),
            deletes,
        })
    }

    /// "Push branches": one branch, optionally under another name, with the option boxes (`force` wins over the lease).
    fn branch_params(&self, to: &str) -> serde_json::Value {
        let force = if self.force {
            "force"
        } else if self.force_lease {
            "force-with-lease"
        } else {
            "none"
        };
        let mut params = serde_json::json!({
            "remote": to,
            "fromBranch": self.local_branch,
            "force": force,
            "track": self.track,
        });
        // `toBranch` only when it names something else than the source.
        if !self.remote_branch.is_empty() && self.remote_branch != self.local_branch {
            params["toBranch"] = serde_json::Value::String(self.remote_branch.clone());
        }
        params
    }

    /// "Push tags": every tag, or the one chosen; Force push is a plain force.
    fn tag_params(&self, to: &str) -> serde_json::Value {
        let force = if self.force_tag { "force" } else { "none" };
        if self.tag.is_empty() {
            serde_json::json!({ "remote": to, "all": true, "force": force })
        } else {
            serde_json::json!({ "remote": to, "tag": self.tag, "force": force })
        }
    }

    /// "Push multiple branches": the rows that are pushed or deleted.
    fn refs_params(&self, to: &str) -> Result<serde_json::Value, String> {
        let refs: Vec<serde_json::Value> = self
            .rows
            .iter()
            .filter(|row| row.push || row.delete)
            .map(|row| {
                // A deleting ref (`git push <remote> :<branch>`) has no force, and core would ask for a consent it does not need.
                let force = row.force && !row.delete;
                serde_json::json!({
                    "localBranch": row.local,
                    "remoteBranch": row.remote_branch,
                    "force": if force { "force" } else { "none" },
                    "delete": row.delete,
                })
            })
            .collect();
        // The original would run `git push` with no refs; core refuses that, so the person is told what to do.
        if refs.is_empty() {
            return Err("Select at least one branch to push.".to_owned());
        }
        Ok(serde_json::json!({ "remote": to, "refs": refs }))
    }
}

/// A select whose list is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ListOf {
    Remote,
    Branch,
    Tag,
}

/// The id of the "All tags" row in the tag list (a git ref cannot hold `*`, so no tag has this name).
const ALL_TAGS: &str = "*";

/// UI-only state of the dialog.
#[derive(Clone, Debug, Default)]
pub struct PushState {
    pub open: bool,
    /// "Manage remotes" was pressed: the toolbar opens the Remotes dialog over this one and clears it.
    pub manage_remotes: bool,
    pub form: PushForm,
    inputs: PushInputs,
    /// The first frame: the first field takes the keyboard.
    opening: bool,
    list: Option<ListOf>,
    /// Where each select sat last frame (the list opens under it): remote, branch, tag.
    anchors: [Option<Rect>; 3],
    /// The push the person asked for while the question about it is open; the answer starts it or drops it.
    pending: Option<Submit>,
}

/// Opens the dialog with the repository's remotes and branches.
pub fn open(state: &mut PushState, view: &ReadView<'_>, session: SessionId) {
    let inputs = PushInputs::read(view, session);
    state.form = PushForm::initial(&inputs);
    state.inputs = inputs;
    state.open = true;
    state.opening = true;
    state.list = None;
    state.pending = None;
}

/// Draws the dialog when it is open and applies what the user did: Push runs the command and opens the process sheet, Cancel, the
/// close control and Escape close it, Enter pushes.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut PushState,
    sheet: &mut SheetState,
    confirm: &mut ConfirmState,
    out: &mut Vec<Intent>,
) {
    if !state.open {
        return;
    }
    // 0. The question about a push is answered: yes starts the push (which closes the dialog), no leaves the dialog as it was.
    if let Some(go) = state.pending.clone() {
        match confirm.take_answer(TOKEN) {
            Some(Answer::Yes) => {
                state.pending = None;
                start(state, &go, view, session, sheet, out);
                return;
            }
            Some(Answer::No) => state.pending = None,
            None => {}
        }
    }
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Push",
            test_id: "dialog-ok",
            primary: true,
            enabled: true,
        },
    ];
    let spec = PanelSpec {
        test_id: DIALOG_ID,
        title: "Push",
        icon: "push",
        width: WIDTH,
        height: HEIGHT,
        buttons: &buttons,
        keys: state.list.is_none() && state.pending.is_none(),
        plain_body: false,
        footer_strip: None,
        over_dialog: false,
        covered: false,
    };
    let opening = state.opening;
    let outcome = show_panel(ctx, &spec, |ui| draw_body(ui, state, opening));
    state.opening = false;
    // The list of an open select, above the dialog.
    if let Some(list) = state.list {
        show_list(ctx, state, list);
    }
    if outcome.close || outcome.escape || outcome.pressed.as_deref() == Some("dialog-cancel") {
        state.open = false;
        return;
    }
    // 1. Push (the button or Enter), unless a question about the last press is still open.
    if state.pending.is_none() && (outcome.enter || outcome.pressed.as_deref() == Some("dialog-ok")) {
        match state.form.submit() {
            Ok(go) => {
                state.form.error = None;
                let asked = go.question();
                // 2. The settings decide whether the person is asked; when not, the push starts at once.
                if is_asked(view, asked.asking) {
                    confirm.ask(asked);
                    state.pending = Some(go);
                } else {
                    start(state, &go, view, session, sheet, out);
                }
            }
            Err(message) => state.form.error = Some(message),
        }
    }
}

/// Starts the push: the dialog closes, the process sheet waits for the operation and the command runs with the person's consent.
fn start(
    state: &mut PushState,
    go: &Submit,
    view: &ReadView<'_>,
    session: SessionId,
    sheet: &mut SheetState,
    out: &mut Vec<Intent>,
) {
    state.open = false;
    process_sheet::begin(sheet, view, session, &go.label);
    out.push(Intent::Run {
        id: go.command.to_owned(),
        params: go.consented(),
        repo: Some(session.0),
    });
}

/// The list of the select that is open: its values, the current one checked; a press elsewhere or Escape closes it.
fn show_list(ctx: &Context, state: &mut PushState, list: ListOf) {
    // 1. Each row is an id (what is stored) and a label (what is read); the current one is the checked one.
    let (anchor, current, values, test_id): (Option<Rect>, String, Vec<(String, String)>, &'static str) =
        match list {
            ListOf::Remote => (
                state.anchors[0],
                state.form.remote.clone(),
                plain_rows(&state.inputs.remotes),
                "push-remote-option",
            ),
            ListOf::Branch => (
                state.anchors[1],
                state.form.local_branch.clone(),
                plain_rows(&state.inputs.local_branches),
                "push-branch-option",
            ),
            // "All tags" comes first and stands for the empty tag.
            ListOf::Tag => (
                state.anchors[2],
                if state.form.tag.is_empty() {
                    ALL_TAGS.to_owned()
                } else {
                    state.form.tag.clone()
                },
                std::iter::once((ALL_TAGS.to_owned(), "All tags".to_owned()))
                    .chain(plain_rows(&state.inputs.tags))
                    .collect(),
                "push-tag-option",
            ),
        };
    // 2. The select has not been drawn yet: nothing to hang the list from.
    let Some(anchor) = anchor else {
        return;
    };
    let entries: Vec<Entry> = values
        .iter()
        .map(|(id, label)| {
            Entry::Row(Row {
                id: id.clone(),
                test_id: test_id.to_owned(),
                label: label.clone(),
                lead: Lead::Check(*id == current),
                shortcut: None,
                enabled: true,
                tooltip: None,
            })
        })
        .collect();
    let outcome = popover_menu::show_ordered(
        ctx,
        "push-select-list",
        anchor,
        anchor.width(),
        &entries,
        &mut [],
        false,
        egui::Order::Debug,
    );
    if let Some(chosen) = outcome.chosen {
        match list {
            ListOf::Remote => state.form.remote = chosen,
            ListOf::Branch => state.form.choose_branch(&chosen),
            ListOf::Tag => state.form.tag = if chosen == ALL_TAGS { String::new() } else { chosen },
        }
        state.list = None;
    } else if outcome.close {
        state.list = None;
    }
}

/// A list whose ids are its labels.
fn plain_rows(names: &[String]) -> Vec<(String, String)> {
    names.iter().map(|n| (n.clone(), n.clone())).collect()
}

/// The form: everything is placed at the dump's offsets from the content's corner.
fn draw_body(ui: &mut Ui, state: &mut PushState, opening: bool) {
    let d = Design::of(ui.visuals().dark_mode);
    // 1. The content's box: its corner is where every offset starts, its size is what the scroll area measures.
    let height = content_height(state.form.error.is_some());
    let (area, _) = ui.allocate_exact_size(Vec2::new(CONTENT_WIDTH, height), egui::Sense::hover());
    let o = area.min;
    let at = |x: f32, y: f32| Pos2::new(o.x + x, o.y + y);
    let rect = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(at(x, y), Vec2::new(w, h));
    let label_font = FontId::new(13.0, weight_family(400));
    let (remote_on, url_on) = fields_enabled(state.form.target);
    // 2. "Push to": the rule above it, the bold legend, the two radios.
    ui.painter().hline(
        o.x..=o.x + CONTENT_WIDTH,
        o.y + GROUP_RULE_Y + 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    ui.painter().text(
        at(0.0, LEGEND_Y),
        Align2::LEFT_CENTER,
        "Push to",
        FontId::new(13.0, weight_family(600)),
        d.label,
    );
    if choice(
        ui,
        at(0.0, RADIO_Y),
        "Remote",
        state.form.target == Target::Remote,
        true,
        "push-target-remote",
    )
    .clicked()
    {
        state.form.target = Target::Remote;
    }
    if choice(
        ui,
        at(RADIO_URL_X, RADIO_Y),
        "URL",
        state.form.target == Target::Url,
        true,
        "push-target-url",
    )
    .clicked()
    {
        state.form.target = Target::Url;
    }
    // 3. The Remote row: the label, the select, "Manage remotes".
    ui.painter().text(
        at(LABEL_RIGHT_X, REMOTE_ROW_Y + 16.0 + TEXT_NUDGE_Y),
        Align2::RIGHT_CENTER,
        "Remote",
        label_font.clone(),
        d.label,
    );
    let select_rect = rect(FIELD_X, REMOTE_ROW_Y + 4.0, REMOTE_SELECT_W, FIELD_HEIGHT);
    state.anchors[0] = Some(select_rect);
    let select = select_box(
        ui,
        select_rect,
        &state.form.remote.clone(),
        remote_on,
        "push-remote",
    );
    if opening {
        select.request_focus();
    }
    if select.clicked() {
        state.list = Some(ListOf::Remote);
    }
    let manage = native_button_at(
        ui,
        rect(MANAGE_X, REMOTE_ROW_Y, MANAGE_W, 32.0),
        &NativeButton {
            label: Some("Manage remotes"),
            tone: Tone::Default,
            height: 32.0,
            font_size: 14.0,
            padding_x: 15.0,
            label_dy: DIALOG_LABEL_DY,
            test_id: Some("push-manage-remotes"),
            ..NativeButton::default()
        },
    );
    if manage.clicked() {
        state.manage_remotes = true;
    }
    // 4. The URL row.
    ui.painter().text(
        at(LABEL_RIGHT_X, URL_ROW_Y + 12.0 + TEXT_NUDGE_Y),
        Align2::RIGHT_CENTER,
        "URL",
        label_font.clone(),
        d.label,
    );
    text_box(
        ui,
        rect(FIELD_X, URL_ROW_Y, URL_W, FIELD_HEIGHT),
        &mut state.form.url,
        url_on,
        Some("push-url"),
    );
    // 5. The tabs and what is under the selected one.
    let tabs = [
        TabSpec {
            label: "Push branches",
            test_id: "tab-branch",
        },
        TabSpec {
            label: "Push tags",
            test_id: "tab-tags",
        },
        TabSpec {
            label: "Push multiple branches",
            test_id: "tab-multiple",
        },
    ];
    let selected = tab_index(state.form.tab);
    if let Some(index) = underline_tabs(ui, rect(0.0, TABS_Y, CONTENT_WIDTH, 33.0), &tabs, selected) {
        state.form.tab = tab_at(index);
    }
    match state.form.tab {
        PushTab::Branch => draw_branch_tab(ui, state, &d, &rect, &at),
        PushTab::Tags => draw_tags_tab(ui, state, &d, &rect, &at),
        PushTab::Multiple => draw_multiple_tab(ui, state, &d, &rect),
    }
    // 6. The error line under the tabs; it is a node of its own so tests and screen readers can read the message.
    if let Some(message) = &state.form.error {
        let line = rect(0.0, CONTENT_HEIGHT + ERROR_GAP, CONTENT_WIDTH, ERROR_LINE);
        let node = ui.interact(line, ui.id().with("push-error"), egui::Sense::hover());
        tag(ui.ctx(), &node, Some("push-error"));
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

/// The content's height: the form, and a line for the error when there is one.
pub fn content_height(has_error: bool) -> f32 {
    if has_error {
        return CONTENT_HEIGHT + ERROR_GAP + ERROR_LINE;
    }
    CONTENT_HEIGHT
}

/// "Push branches": the branch select, "to", the target text, the options.
fn draw_branch_tab(
    ui: &mut Ui,
    state: &mut PushState,
    d: &Design,
    rect: &dyn Fn(f32, f32, f32, f32) -> Rect,
    at: &dyn Fn(f32, f32) -> Pos2,
) {
    ui.painter().text(
        at(BRANCH_LABEL_RIGHT_X, BRANCH_ROW_Y + 12.0 + TEXT_NUDGE_Y),
        Align2::RIGHT_CENTER,
        "Branch to push",
        FontId::new(12.0, weight_family(400)),
        d.label_2,
    );
    let select_rect = rect(BRANCH_SELECT_X, BRANCH_ROW_Y, BRANCH_SELECT_W, FIELD_HEIGHT);
    state.anchors[1] = Some(select_rect);
    let select = select_box(
        ui,
        select_rect,
        &state.form.local_branch.clone(),
        true,
        "push-local-branch",
    );
    if select.clicked() {
        state.list = Some(ListOf::Branch);
    }
    ui.painter().text(
        at(TO_X, BRANCH_ROW_Y + 12.0 + TEXT_NUDGE_Y),
        Align2::LEFT_CENTER,
        "to",
        FontId::new(13.0, weight_family(400)),
        d.label,
    );
    text_box(
        ui,
        rect(TARGET_X, BRANCH_ROW_Y, TARGET_W, FIELD_HEIGHT),
        &mut state.form.remote_branch,
        true,
        Some("push-remote-branch"),
    );
    // The flat "Show options" button, then the options it reveals.
    let toggle = native_button_at(
        ui,
        rect(OPTIONS_X, OPTIONS_Y, OPTIONS_W, 32.0),
        &NativeButton {
            label: Some(options_label(state.form.show_options)),
            tone: Tone::Ghost,
            height: 32.0,
            font_size: 14.0,
            padding_x: 15.0,
            label_dy: DIALOG_LABEL_DY,
            test_id: Some("push-show-options"),
            ..NativeButton::default()
        },
    );
    if toggle.clicked() {
        state.form.show_options = !state.form.show_options;
    }
    if state.form.show_options {
        draw_options(ui, state, at);
    }
}

/// "Push tags": the select ("All tags" or one tag) and "Force push".
fn draw_tags_tab(
    ui: &mut Ui,
    state: &mut PushState,
    d: &Design,
    rect: &dyn Fn(f32, f32, f32, f32) -> Rect,
    at: &dyn Fn(f32, f32) -> Pos2,
) {
    ui.painter().text(
        at(BRANCH_LABEL_RIGHT_X, BRANCH_ROW_Y + 12.0 + TEXT_NUDGE_Y),
        Align2::RIGHT_CENTER,
        "Tag to push",
        FontId::new(12.0, weight_family(400)),
        d.label_2,
    );
    let select_rect = rect(BRANCH_SELECT_X, BRANCH_ROW_Y, TAG_SELECT_W, FIELD_HEIGHT);
    state.anchors[2] = Some(select_rect);
    let shown = if state.form.tag.is_empty() {
        "All tags".to_owned()
    } else {
        state.form.tag.clone()
    };
    if select_box(ui, select_rect, &shown, true, "push-tag").clicked() {
        state.list = Some(ListOf::Tag);
    }
    let force = choice(
        ui,
        at(TAG_FORCE_X, TAG_FORCE_Y),
        "Force push",
        state.form.force_tag,
        false,
        "push-tag-force",
    );
    if force.clicked() {
        state.form.force_tag = !state.form.force_tag;
    }
}

/// The height of what the multiple tab holds: the table, the buttons under it and the page's 8 px padding below.
pub fn multiple_content_height(rows: usize) -> f32 {
    TABLE_Y + table_height(rows) + BUTTONS_BELOW + 32.0 + 4.0 + 8.0
}

/// The table's height: its half borders, the header and a row each.
fn table_height(rows: usize) -> f32 {
    2.0 * TABLE_EDGE + HEADER_HEIGHT + ROW_HEIGHT * rows as f32
}

/// "Push multiple branches": a table with a row per local branch and three buttons under it, in a page that scrolls.
fn draw_multiple_tab(
    ui: &mut Ui,
    state: &mut PushState,
    d: &Design,
    rect: &dyn Fn(f32, f32, f32, f32) -> Rect,
) {
    let page = rect(0.0, PAGE_Y, CONTENT_WIDTH, PAGE_HEIGHT);
    ui.scope_builder(egui::UiBuilder::new().max_rect(page), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("push-multiple-scroll")
            .max_height(PAGE_HEIGHT)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let origin = ui.cursor().min;
                let height = multiple_content_height(state.form.rows.len()).max(PAGE_HEIGHT);
                ui.allocate_space(Vec2::new(CONTENT_WIDTH, height));
                draw_table(ui, state, d, origin);
                draw_table_buttons(ui, state, d, origin);
            });
    });
}

/// The table: a rounded frame, the header, a row per branch (its remote name, its three boxes).
fn draw_table(ui: &mut Ui, state: &mut PushState, d: &Design, origin: Pos2) {
    let table = Rect::from_min_size(
        origin + Vec2::new(TABLE_X, TABLE_Y),
        Vec2::new(TABLE_WIDTH, table_height(state.form.rows.len())),
    );
    let inner_left = table.min.x + TABLE_EDGE;
    // The table is a node of its own, so a test (and a screen reader) can find where it is.
    let node = ui.interact(table, ui.id().with("push-grid"), egui::Sense::hover());
    tag(ui.ctx(), &node, Some("push-grid"));
    // 1. The header: a tinted band with the top corners rounded, its names in small capitals.
    let header = Rect::from_min_size(
        Pos2::new(inner_left, table.min.y + TABLE_EDGE),
        Vec2::new(TABLE_WIDTH - 2.0 * TABLE_EDGE, HEADER_HEIGHT),
    );
    ui.painter().rect_filled(
        header,
        egui::CornerRadius {
            nw: 8,
            ne: 8,
            sw: 0,
            se: 0,
        },
        d.label_4,
    );
    let mut x = inner_left;
    for (title, width) in COLUMNS {
        let mut job = egui::text::LayoutJob::single_section(
            title.to_uppercase(),
            egui::TextFormat {
                font_id: FontId::new(11.0, weight_family(600)),
                color: d.label_2,
                extra_letter_spacing: 0.3,
                ..egui::TextFormat::default()
            },
        );
        job.wrap.max_width = width - 2.0 * CELL_PAD_X;
        let galley = ui.painter().layout_job(job);
        // The header's cells centre their text vertically.
        let top = header.min.y + (HEADER_HEIGHT - galley.size().y) / 2.0;
        ui.painter()
            .galley(Pos2::new(x + CELL_PAD_X, top), galley, d.label_2);
        x += width;
    }
    // 2. A line under the header and under every row, then the frame over them.
    let mut y = header.max.y;
    ui.painter().hline(
        inner_left..=inner_left + TABLE_WIDTH - 2.0 * TABLE_EDGE,
        y - 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    let last = state.form.rows.len().saturating_sub(1);
    for index in 0..state.form.rows.len() {
        y = draw_row(ui, state, d, index, Pos2::new(inner_left, y), index == last);
    }
}

/// One row of the table at `top_left`; returns where the next one starts.
fn draw_row(ui: &mut Ui, state: &mut PushState, d: &Design, index: usize, top_left: Pos2, last: bool) -> f32 {
    let row = state.form.rows[index].clone();
    let band = Rect::from_min_size(top_left, Vec2::new(TABLE_WIDTH - 2.0 * TABLE_EDGE, ROW_HEIGHT));
    // 1. The row under the pointer is tinted (`tr:hover`).
    if ui.rect_contains_pointer(band) {
        ui.painter().rect_filled(band, 0.0, d.control_hover);
    }
    let centre_y = band.min.y + (ROW_HEIGHT - 1.0) / 2.0;
    let mut x = band.min.x;
    let cell = |column: usize| COLUMNS[column].1;
    // 2. The local name and the distance, plain text; a name that does not fit is cut at the cell's edge.
    let text_font = FontId::new(12.5, weight_family(400));
    let painter = ui.painter().clone();
    let clip = |left: f32, width: f32| {
        painter.with_clip_rect(Rect::from_min_size(
            Pos2::new(left + CELL_PAD_X, band.min.y),
            Vec2::new(width - 2.0 * CELL_PAD_X, ROW_HEIGHT),
        ))
    };
    clip(x, cell(0)).text(
        Pos2::new(x + CELL_PAD_X, centre_y),
        Align2::LEFT_CENTER,
        &row.local,
        text_font.clone(),
        d.label,
    );
    x += cell(0);
    // 3. The remote branch's name: a box of its own.
    let remote_box = Rect::from_min_size(
        Pos2::new(x + CELL_PAD_X, band.min.y + ROW_BOX_Y),
        Vec2::new(ROW_BOX_WIDTH, FIELD_HEIGHT),
    );
    let id = format!("push-row-{}-remote", row.local);
    text_box(
        ui,
        remote_box,
        &mut state.form.rows[index].remote_branch,
        true,
        Some(&id),
    );
    x += cell(1);
    clip(x, cell(2)).text(
        Pos2::new(x + CELL_PAD_X, centre_y),
        Align2::LEFT_CENTER,
        &row.ahead_behind,
        text_font,
        d.label,
    );
    x += cell(2);
    // 4. Push, Force and Delete: a box each.
    for (column, kind) in [(3, "push"), (4, "force"), (5, "delete")] {
        let top = Pos2::new(x + CELL_PAD_X, band.min.y + ROW_CHECK_Y);
        let on = match kind {
            "push" => row.push,
            "force" => row.force,
            _ => row.delete,
        };
        let id = format!("push-row-{}-{kind}", row.local);
        if choice(ui, top, "", on, false, &id).clicked() {
            let target = &mut state.form.rows[index];
            match kind {
                "push" => target.push = !on,
                "force" => target.force = !on,
                _ => target.delete = !on,
            }
        }
        x += cell(column);
    }
    // 5. The line under the row (the last row has none: the original's picture shows no line under it).
    if !last {
        ui.painter().hline(
            band.min.x..=band.max.x,
            band.max.y - 0.5,
            Stroke::new(1.0_f32, d.separator),
        );
    }
    band.max.y
}

/// "Select all", "Select tracked" and "Unselect all", under the table.
fn draw_table_buttons(ui: &mut Ui, state: &mut PushState, d: &Design, origin: Pos2) {
    // 1. The row's top border, 8 px under the table (4 px gap and 4 px margin), as wide as the table.
    let rule_y = TABLE_Y + table_height(state.form.rows.len()) + 8.0;
    ui.painter().hline(
        origin.x + TABLE_X..=origin.x + TABLE_X + TABLE_WIDTH,
        origin.y + rule_y + 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    // 2. The buttons, 8 px of padding under that line.
    let top = TABLE_Y + table_height(state.form.rows.len()) + BUTTONS_BELOW;
    for (label, id, x, width) in BUTTONS {
        let pressed = native_button_at(
            ui,
            Rect::from_min_size(origin + Vec2::new(x, top), Vec2::new(width, 32.0)),
            &NativeButton {
                label: Some(label),
                tone: Tone::Default,
                height: 32.0,
                font_size: 14.0,
                padding_x: 15.0,
                label_dy: DIALOG_LABEL_DY,
                test_id: Some(id),
                ..NativeButton::default()
            },
        )
        .clicked();
        if pressed {
            match id {
                "push-select-all" => state.form.select_all(),
                "push-select-tracked" => state.form.select_tracked(),
                _ => state.form.unselect_all(),
            }
        }
    }
}

/// The option checkboxes, 21 px apart: a press flips the option's field.
fn draw_options(ui: &mut Ui, state: &mut PushState, at: &dyn Fn(f32, f32) -> Pos2) {
    for (index, option) in PushOption::ALL.into_iter().enumerate() {
        let top = at(CHECK_X, CHECK_Y + CHECK_STEP * index as f32);
        let on = state.form.option(option);
        if choice(ui, top, option.label(), on, false, option.test_id()).clicked() {
            state.form.toggle(option);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> PushInputs {
        PushInputs {
            remotes: vec!["origin".to_owned(), "backup".to_owned()],
            current_branch: Some("main".to_owned()),
            upstream_remote: Some("backup".to_owned()),
            local_branches: vec!["feature/login".to_owned(), "main".to_owned()],
            tags: Vec::new(),
            tracking: Vec::new(),
        }
    }

    /// `getDefaultRemote`: the current branch's upstream remote when it is a configured remote, else `origin`, else the first one,
    /// else the word `origin`.
    #[test]
    fn the_default_remote_is_the_upstream_then_origin_then_the_first() {
        assert_eq!(default_remote(&inputs()), "backup");
        let mut no_upstream = inputs();
        no_upstream.upstream_remote = None;
        assert_eq!(default_remote(&no_upstream), "origin");
        let mut gone = inputs();
        gone.upstream_remote = Some("deleted".to_owned());
        assert_eq!(default_remote(&gone), "origin");
        let mut only_backup = inputs();
        only_backup.upstream_remote = None;
        only_backup.remotes = vec!["backup".to_owned()];
        assert_eq!(default_remote(&only_backup), "backup");
        let mut none = inputs();
        none.upstream_remote = None;
        none.remotes.clear();
        assert_eq!(default_remote(&none), "origin");
    }

    /// The branch select starts on the current branch and the target text follows it; choosing another branch moves both.
    #[test]
    fn the_target_branch_follows_the_chosen_branch() {
        let mut form = PushForm::initial(&inputs());
        assert_eq!(
            (form.local_branch.as_str(), form.remote_branch.as_str()),
            ("main", "main")
        );
        form.choose_branch("feature/login");
        assert_eq!(
            (form.local_branch.as_str(), form.remote_branch.as_str()),
            ("feature/login", "feature/login")
        );
        // Editing the target text alone leaves the source alone.
        form.remote_branch = "release".to_owned();
        assert_eq!(form.local_branch, "feature/login");
    }

    /// An empty destination is the original's message; the URL field counts when the URL target is chosen.
    #[test]
    fn pushing_needs_a_destination() {
        let mut form = PushForm::initial(&inputs());
        form.remote.clear();
        assert_eq!(form.submit().unwrap_err(), "Specify a remote or URL to push to.");
        form.target = Target::Url;
        form.url = "  ".to_owned();
        assert_eq!(form.submit().unwrap_err(), "Specify a remote or URL to push to.");
        form.url = " https://example.com/r.git ".to_owned();
        assert_eq!(form.submit().unwrap().label, "Push https://example.com/r.git");
    }

    /// `runPush`: `toBranch` only when it differs from the source; `track` and the force mode always.
    #[test]
    fn the_command_carries_the_forms_choices() {
        let mut form = PushForm::initial(&inputs());
        let plain = form.submit().unwrap();
        assert_eq!(plain.label, "Push backup");
        assert_eq!(
            plain.params,
            serde_json::json!({ "remote": "backup", "fromBranch": "main", "force": "none", "track": false })
        );
        form.remote_branch = "release".to_owned();
        form.track = true;
        form.force_lease = true;
        assert_eq!(
            form.submit().unwrap().params,
            serde_json::json!({
                "remote": "backup", "fromBranch": "main", "toBranch": "release", "force": "force-with-lease", "track": true
            })
        );
    }

    /// Two branches: `main` tracks `origin/main` (1 ahead, 2 behind), `feature/x` tracks nothing; two tags.
    fn with_tracking() -> PushInputs {
        PushInputs {
            tags: vec!["v1.0".to_owned(), "v1.1".to_owned()],
            tracking: vec![
                Tracked {
                    name: "main".to_owned(),
                    upstream: Some("origin/main".to_owned()),
                    ahead: 1,
                    behind: 2,
                },
                Tracked {
                    name: "feature/x".to_owned(),
                    upstream: None,
                    ahead: 0,
                    behind: 0,
                },
            ],
            ..inputs()
        }
    }

    fn row(form: &PushForm, local: &str) -> MultiRow {
        form.rows.iter().find(|r| r.local == local).unwrap().clone()
    }

    /// `PushDialog` effect: a row per local branch, aiming at the part of the upstream after its first slash (the branch's own name
    /// without an upstream), "ahead / behind" in its column, only the current branch ticked.
    #[test]
    fn the_rows_start_from_the_tracking_entries() {
        let rows = multi_rows(&with_tracking());
        assert_eq!(
            rows,
            vec![
                MultiRow {
                    local: "main".to_owned(),
                    remote_branch: "main".to_owned(),
                    push: true,
                    force: false,
                    delete: false,
                    ahead_behind: "1 / 2".to_owned(),
                },
                MultiRow {
                    local: "feature/x".to_owned(),
                    remote_branch: "feature/x".to_owned(),
                    push: false,
                    force: false,
                    delete: false,
                    ahead_behind: "0 / 0".to_owned(),
                },
            ]
        );
        // The upstream's own slashes stay: `origin/release/1.x` is the branch `release/1.x` on `origin`.
        let mut nested = with_tracking();
        nested.tracking[1].upstream = Some("origin/release/1.x".to_owned());
        assert_eq!(multi_rows(&nested)[1].remote_branch, "release/1.x");
        // A detached HEAD has no current branch: nothing is ticked.
        let mut detached = with_tracking();
        detached.current_branch = None;
        assert!(multi_rows(&detached).iter().all(|r| !r.push));
    }

    /// The three buttons under the table: "Select tracked" ticks the rows that are not `0 / 0` away; the others leave Force and Delete.
    #[test]
    fn the_buttons_under_the_table_tick_the_push_column() {
        let mut form = PushForm::initial(&with_tracking());
        form.rows[1].force = true;
        form.select_all();
        assert!(form.rows.iter().all(|r| r.push));
        form.unselect_all();
        assert!(form.rows.iter().all(|r| !r.push));
        assert!(row(&form, "feature/x").force, "Unselect all kept the Force tick");
        form.select_tracked();
        assert!(row(&form, "main").push, "main is 1 / 2 away");
        assert!(!row(&form, "feature/x").push, "feature/x is 0 / 0 away");
    }

    /// `runPush`: a plain force is sent as `force`, the lease as `force-with-lease`, both ticked is `force`.
    #[test]
    fn the_branch_tab_sends_each_force_mode() {
        let mut form = PushForm::initial(&inputs());
        form.force = true;
        let sent = form.submit().unwrap();
        assert_eq!(sent.command, "remote.push");
        assert_eq!(sent.params["force"], "force");
        assert!(sent.forcing);
        form.force = false;
        form.force_lease = true;
        let sent = form.submit().unwrap();
        assert_eq!(sent.params["force"], "force-with-lease");
        assert!(
            sent.forcing,
            "the original asks the force question for the lease as well"
        );
        form.force = true;
        assert_eq!(form.submit().unwrap().params["force"], "force");
        form.force = false;
        form.force_lease = false;
        assert!(!form.submit().unwrap().forcing);
    }

    /// `runPush` on the tags tab: "All tags" sends `all`, a tag sends its name; Force push sends `force`.
    #[test]
    fn the_tags_tab_pushes_all_tags_or_one() {
        let mut form = PushForm::initial(&inputs());
        form.tab = PushTab::Tags;
        let all = form.submit().unwrap();
        assert_eq!(all.command, "remote.pushTags");
        assert_eq!(all.label, "Push backup");
        assert_eq!(
            all.params,
            serde_json::json!({ "remote": "backup", "all": true, "force": "none" })
        );
        assert!(!all.forcing);
        form.tag = "v1.0".to_owned();
        form.force_tag = true;
        let one = form.submit().unwrap();
        assert_eq!(
            one.params,
            serde_json::json!({ "remote": "backup", "tag": "v1.0", "force": "force" })
        );
        assert!(one.forcing);
        // The branch tab's own force ticks do not leak into the tags tab.
        form.force_tag = false;
        form.force = true;
        assert!(!form.submit().unwrap().forcing);
    }

    /// `runPush` on the multiple tab: the rows that are pushed or deleted, each with its remote name and force mode. A deleting row has
    /// no force (git's `:branch` has none, and core would ask for a confirmation it does not need).
    #[test]
    fn the_multiple_tab_pushes_the_ticked_rows() {
        let mut form = PushForm::initial(&with_tracking());
        form.tab = PushTab::Multiple;
        form.rows[0].remote_branch = "release".to_owned();
        form.rows[0].force = true;
        let sent = form.submit().unwrap();
        assert_eq!(sent.command, "remote.pushRefs");
        assert_eq!(
            sent.params,
            serde_json::json!({
                "remote": "backup",
                "refs": [{ "localBranch": "main", "remoteBranch": "release", "force": "force", "delete": false }]
            })
        );
        assert!(sent.forcing);
        // A row that is deleted goes too; its Force tick is not sent and does not make the push a forcing one.
        form.rows[0].force = false;
        form.rows[1].delete = true;
        form.rows[1].force = true;
        let sent = form.submit().unwrap();
        assert_eq!(
            sent.params["refs"][1],
            serde_json::json!({ "localBranch": "feature/x", "remoteBranch": "feature/x", "force": "none", "delete": true })
        );
        assert!(!sent.forcing);
        // The yes to the delete question is the one core asks for before it deletes.
        assert_eq!(sent.consented()["confirmed"], true);
        // Force on a row that is not pushed is ignored by `isForcing`.
        form.rows[1].delete = false;
        assert!(!form.forcing());
        assert_eq!(form.submit().unwrap().params["refs"].as_array().unwrap().len(), 1);
    }

    /// Nothing ticked: the original would call `git push` with no refs (which pushes whatever `push.default` says); core refuses an
    /// empty list, so the dialog says what to do instead of running nothing.
    #[test]
    fn the_multiple_tab_needs_a_row() {
        let mut form = PushForm::initial(&with_tracking());
        form.tab = PushTab::Multiple;
        form.unselect_all();
        assert_eq!(form.submit().unwrap_err(), "Select at least one branch to push.");
    }

    /// `confirmAndPush`: the force question is danger red and says what can be lost; the plain one is accent and short.
    #[test]
    fn the_questions_are_the_originals() {
        let force = question(true, "origin");
        assert_eq!(force.question, "Force-push to \"origin\"?");
        assert_eq!(
            force.message,
            "This can overwrite commits on the remote that aren't in your local history. Anyone else's work not yet fetched could be lost."
        );
        assert_eq!(
            (force.ok_label.as_str(), force.cancel_label.as_str()),
            ("Force Push", "Cancel")
        );
        assert!(force.danger);
        assert_eq!(force.asking, Asking::ForcePush);
        let plain = question(false, "https://example.com/r.git");
        assert_eq!(plain.question, "Push to \"https://example.com/r.git\"?");
        assert_eq!(plain.message, "This uploads your local commits to the remote.");
        assert_eq!(plain.ok_label, "Push");
        assert!(!plain.danger);
        assert_eq!(plain.asking, Asking::Push);
        assert!(
            force.on_ok.is_empty() && plain.on_ok.is_empty(),
            "the dialog starts the push itself"
        );
    }

    /// Deleting a remote branch always asks, in red, naming what goes; a forced row in the same push is warned about too.
    #[test]
    fn a_deleting_push_asks_in_red_and_names_the_branches() {
        let mut form = PushForm::initial(&with_tracking());
        form.tab = PushTab::Multiple;
        form.unselect_all();
        form.rows[0].delete = true;
        let one = form.submit().unwrap().question();
        assert_eq!(one.question, "Delete \"main\" on \"backup\"?");
        assert_eq!(
            one.message,
            "This removes main from the remote. Commits that are only there could be lost."
        );
        assert_eq!(
            (one.ok_label.as_str(), one.cancel_label.as_str()),
            ("Delete and Push", "Cancel")
        );
        assert!(one.danger);
        assert_eq!(one.asking, Asking::Always);
        // Two rows deleted.
        form.rows[1].delete = true;
        let two = form.submit().unwrap().question();
        assert_eq!(two.question, "Delete 2 branches on \"backup\"?");
        assert!(two
            .message
            .starts_with("This removes main, feature/x from the remote."));
        // One deleted, one forced: one question says both.
        form.rows[1].delete = false;
        form.rows[1].push = true;
        form.rows[1].force = true;
        let both = form.submit().unwrap().question();
        assert_eq!(both.question, "Delete \"main\" on \"backup\"?");
        assert!(
            both.message
                .ends_with(&format!(" {}", question(true, "backup").message)),
            "{}",
            both.message
        );
    }

    /// Core refuses a plain `--force` unless it is told the person said yes; the dialog tells it once they did (or turned the question
    /// off), and only for a forcing push.
    #[test]
    fn a_forcing_push_carries_the_consent() {
        let mut form = PushForm::initial(&inputs());
        form.force = true;
        assert_eq!(form.submit().unwrap().consented()["confirmed"], true);
        form.force = false;
        assert!(form.submit().unwrap().consented().get("confirmed").is_none());
    }

    /// The tab strip's index and the tab are the same list read both ways.
    #[test]
    fn a_tab_and_its_index_name_each_other() {
        for (index, tab) in [PushTab::Branch, PushTab::Tags, PushTab::Multiple]
            .into_iter()
            .enumerate()
        {
            assert_eq!(tab_index(tab), index);
            assert_eq!(tab_at(index), tab);
        }
        // An index past the strip keeps the first tab instead of panicking.
        assert_eq!(tab_at(9), PushTab::Branch);
    }

    /// The options button says what pressing it does.
    #[test]
    fn the_options_button_names_its_next_action() {
        assert_eq!(options_label(false), "Show options");
        assert_eq!(options_label(true), "Hide options");
    }

    /// Each option checkbox reads and flips its own field of the form.
    #[test]
    fn each_option_flips_its_own_field() {
        let mut form = PushForm::initial(&inputs());
        for option in PushOption::ALL {
            assert!(!form.option(option));
            form.toggle(option);
            assert!(form.option(option));
        }
        assert!(form.track && form.force_lease && form.force);
        form.toggle(PushOption::ForceLease);
        assert!(form.track && !form.force_lease && form.force);
        let names: Vec<_> = PushOption::ALL.iter().map(|o| (o.label(), o.test_id())).collect();
        assert_eq!(
            names,
            [
                ("Replace tracking reference", "push-track"),
                ("Force with lease", "push-force-lease"),
                ("Force push", "push-force"),
            ]
        );
    }

    /// The scroll area measures the form, and a line more when a message is shown.
    #[test]
    fn the_content_grows_by_the_error_line() {
        assert_eq!(content_height(false), 381.0);
        assert_eq!(content_height(true), 381.0 + 8.0 + 16.0);
    }

    /// The radios enable one field: the remote select for `Remote`, the URL box for `URL`.
    #[test]
    fn the_target_enables_one_field() {
        assert_eq!(fields_enabled(Target::Remote), (true, false));
        assert_eq!(fields_enabled(Target::Url), (false, true));
    }
}
