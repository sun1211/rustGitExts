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
}

impl PushInputs {
    /// Reads them from the repository's refs and overview.
    pub fn read(view: &ReadView<'_>, session: SessionId) -> Self {
        let Some(refs) = view.session::<RefsState>(session) else {
            return Self::default();
        };
        let local_branches = refs.branches().iter().map(|r| r.name.clone()).collect();
        let Some(overview) = refs.overview() else {
            return Self {
                local_branches,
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
        }
    }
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
    pub params: serde_json::Value,
}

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
            ..Self::default()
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
        // 2. Only the branch tab has a body; the others must not push its values.
        if self.tab != PushTab::Branch {
            return Err("This tab is not available yet.".to_owned());
        }
        // 3. A plain force push needs the confirmation dialog (core refuses it unconfirmed); there is none yet.
        if self.force {
            return Err("A force push needs a confirmation, which is not available yet.".to_owned());
        }
        let force = if self.force_lease {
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
        // 4. `toBranch` only when it names something else than the source.
        if !self.remote_branch.is_empty() && self.remote_branch != self.local_branch {
            params["toBranch"] = serde_json::Value::String(self.remote_branch.clone());
        }
        Ok(Submit {
            label: format!("Push {to}"),
            params,
        })
    }
}

/// A select whose list is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ListOf {
    Remote,
    Branch,
}

/// UI-only state of the dialog.
#[derive(Clone, Debug, Default)]
pub struct PushState {
    pub open: bool,
    pub form: PushForm,
    inputs: PushInputs,
    /// The first frame: the first field takes the keyboard.
    opening: bool,
    list: Option<ListOf>,
    /// Where each select sat last frame (the list opens under it).
    anchors: [Option<Rect>; 2],
}

/// Opens the dialog with the repository's remotes and branches.
pub fn open(state: &mut PushState, view: &ReadView<'_>, session: SessionId) {
    let inputs = PushInputs::read(view, session);
    state.form = PushForm::initial(&inputs);
    state.inputs = inputs;
    state.open = true;
    state.opening = true;
    state.list = None;
}

/// Draws the dialog when it is open and applies what the user did: Push runs the command and opens the process sheet, Cancel, the
/// close control and Escape close it, Enter pushes.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut PushState,
    sheet: &mut SheetState,
    out: &mut Vec<Intent>,
) {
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
        keys: state.list.is_none(),
        plain_body: false,
        footer_strip: None,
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
    if outcome.enter || outcome.pressed.as_deref() == Some("dialog-ok") {
        match state.form.submit() {
            Ok(go) => {
                state.open = false;
                process_sheet::begin(sheet, view, session, &go.label);
                out.push(Intent::Run {
                    id: "remote.push".to_owned(),
                    params: go.params,
                    repo: Some(session.0),
                });
            }
            Err(message) => state.form.error = Some(message),
        }
    }
}

/// The list of the select that is open: its values, the current one checked; a press elsewhere or Escape closes it.
fn show_list(ctx: &Context, state: &mut PushState, list: ListOf) {
    let (anchor, current, values, test_id): (Option<Rect>, &str, &[String], &'static str) = match list {
        ListOf::Remote => (
            state.anchors[0],
            state.form.remote.as_str(),
            &state.inputs.remotes,
            "push-remote-option",
        ),
        ListOf::Branch => (
            state.anchors[1],
            state.form.local_branch.as_str(),
            &state.inputs.local_branches,
            "push-branch-option",
        ),
    };
    // The select has not been drawn yet: nothing to hang the list from.
    let Some(anchor) = anchor else {
        return;
    };
    let entries: Vec<Entry> = values
        .iter()
        .map(|v| {
            Entry::Row(Row {
                id: v.clone(),
                test_id: test_id.to_owned(),
                label: v.clone(),
                lead: Lead::Check(v == current),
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
        }
        state.list = None;
    } else if outcome.close {
        state.list = None;
    }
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
        state.form.error = Some("Manage remotes is not available yet.".to_owned());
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
    if state.form.tab == PushTab::Branch {
        draw_branch_tab(ui, state, &d, &rect, &at);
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

    /// A plain force push needs the confirmation dialog, which does not exist yet: it is refused with a message and nothing runs.
    #[test]
    fn a_plain_force_push_is_refused_until_the_confirmation_exists() {
        let mut form = PushForm::initial(&inputs());
        form.force = true;
        assert_eq!(
            form.submit().unwrap_err(),
            "A force push needs a confirmation, which is not available yet."
        );
    }

    /// The tabs other than "Push branches" have no body yet; their Push must not push the branch tab's values.
    #[test]
    fn the_other_tabs_do_not_push_yet() {
        let mut form = PushForm::initial(&inputs());
        form.tab = PushTab::Tags;
        assert_eq!(form.submit().unwrap_err(), "This tab is not available yet.");
        form.tab = PushTab::Multiple;
        assert!(form.submit().is_err());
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
