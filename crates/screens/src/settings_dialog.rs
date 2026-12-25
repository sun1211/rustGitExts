//! The "Settings" dialog (`settings/settings-dialog.tsx`, `custom-pages.tsx` `ChecklistPage`): a searchable tree of pages on the left and
//! the selected page on the right, under the kit's panel. Only the first page, "Git Extensions" (the checklist), has a body so far; every
//! position below is relative to the body's top-left corner and comes from the reference dump and picture `031` (body origin = window
//! 141,76).

use std::collections::{BTreeSet, VecDeque};

use egui::{
    Align2, Color32, Context, CornerRadius, FontId, Pos2, Rect, ScrollArea, Sense, Stroke, Ui, UiBuilder,
    Vec2,
};
use gx_feature_settings::{ConfigView, SettingsState};
use gx_kernel::ReadView;
use gx_settings_model::{settings_pages, SettingsPageDef, SettingsPageKind};

use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice, choice_in, choice_width, text_box_hinted, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{paint_icon_at, TEXT_NUDGE_Y};
use gx_ui_kit::widgets::panel::{show_panel, PanelSpec};
use gx_ui_kit::widgets::sheet::FooterButton;
use gx_ui_kit::widgets::tree_view::{tree_keys, KeyRow, TreeMove};
use serde_json::json;

use crate::settings_draft::Draft;
use crate::settings_git::{GitBatch, GitDraft, GitScope, GitValues};
use crate::settings_hotkeys::{self, HotkeysUi};
use crate::settings_links::{self, LinksUi};
use crate::settings_pages::{self, PagesUi};
use crate::settings_scripts::{self, ScriptsUi};
use crate::{BrowseField, Intent};

/// The id of the dialog's node and the panel's size (`width={1000} height={700}`).
const DIALOG_ID: &str = "settings-dialog";
const WIDTH: f32 = 1000.0;
const HEIGHT: f32 = 700.0;
/// The page shown first (`props.initialPage ?? "gitext"`).
const FIRST_PAGE: &str = "gitext";

/// The id of the Revision links page.
const LINKS_PAGE: &str = "links";
/// The id of the Hotkeys page.
const HOTKEYS_PAGE: &str = "hotkeys";
const SCRIPTS_PAGE: &str = "scripts";

/// The body: 998 x 603 inside the panel's border and rules. The left pane is 200 px wide with its 1 px right border; the right pane has
/// `padding: 22px 28px 16px`.
const BODY_RADIUS: u8 = 10;
const PANE_WIDTH: f32 = 200.0;
const PANE_PAD_X: f32 = 8.0;
const PANE_PAD_Y: f32 = 10.0;
const SEARCH_HEIGHT: f32 = FIELD_HEIGHT;
const TREE_TOP: f32 = PANE_PAD_Y + SEARCH_HEIGHT + 6.0;
const PAGE_X: f32 = PANE_WIDTH + 28.0;
const PAGE_WIDTH: f32 = 742.0;
const TITLE_TOP: f32 = 22.0;
const TITLE_HEIGHT: f32 = 19.0;
const TITLE_FONT: f32 = 16.0;
/// The title's box (`.settings-page-title`: a 16 px line of 21.59 with 2 px above and 6 px below), which a page without a banner starts under.
const TITLE_BOX: f32 = 29.59;
/// The error banner's padding (10 px above and below, 12 px at the sides) and its 17 px line at 12.5 px.
const ERROR_PAD_X: f32 = 12.0;
const ERROR_PAD_Y: f32 = 10.0;
const ERROR_LINE: f32 = 17.0;
const BANNER_Y: f32 = 51.0;
const BANNER_HEIGHT: f32 = 39.0;
const BANNER_PAD_X: f32 = 13.0;
const BANNER_FONT: f32 = 12.5;
const BANNER_TEXT: &str =
    "Changes on the selected page will be saved instantly. Therefore the Cancel button does NOT revert any changes made.";
/// `.settings-page` follows the banner by its 10 px margin (or the title, when a page has no banner).
const PAGE_GAP: f32 = 10.0;
/// The "Settings source" strip of the git pages (`.settings-source`: 8 px above, 14 px below; its label, 7 px, four radio rows 4 px apart,
/// 12 px of padding and a 1 px rule). Measured in headless Chromium on the original's markup.
const STRIP_MARGIN_TOP: f32 = 8.0;
const STRIP_MARGIN_BOTTOM: f32 = 14.0;
const STRIP_LABEL_HEIGHT: f32 = 16.88;
const STRIP_GAP: f32 = 7.0;
const STRIP_ROW: f32 = 17.55;
const STRIP_ROW_GAP: f32 = 4.0;
const STRIP_PAD_BOTTOM: f32 = 12.0;
const STRIP_LABEL_FONT: f32 = 12.5;
/// The "?" after a radio's label: 7 px of gap and 6 px of margin after the text, 14 px square.
const HELP_AFTER: f32 = 13.0;
const HELP_SIZE: f32 = 14.0;
/// What is left under a page of the dialog's body: its 16 px of bottom padding.
const PAGE_BOTTOM: f32 = 16.0;
/// The intro page's paragraph: 4 px of margin above, 13 px text.
const INTRO_TOP: f32 = 4.0;
const INTRO_FONT: f32 = 13.0;

/// A tree row: 28 px high (a sub-page grows with a wrapped label), 6 px above a root row but the first, the content `4 + 16 x depth` px in.
const ROW_HEIGHT: f32 = 28.0;
const ROOT_GAP: f32 = 6.0;
const ROW_PAD_X: f32 = 4.0;
const ROW_INDENT: f32 = 16.0;
const TWISTY: f32 = 12.0;
const TWISTY_ICON: f32 = 9.0;
const ROW_GAP: f32 = 6.0;
const PAGE_ICON: f32 = 17.0;
const ROW_RADIUS: u8 = 6;
const ROW_FONT: f32 = 12.5;
/// A sub-page's label wraps (`white-space: normal`, `line-height: 1.25`) onto the width the row leaves; "Browse repository window"
/// becomes three lines in the reference.
const WRAP_WIDTH: f32 = 100.0;
const WRAP_LINE: f32 = 15.625;
const WRAP_PAD_Y: f32 = 3.0;
/// The amber diamond before a root label: 8 px, turned 45 degrees, 8 px before the text.
const DIAMOND: f32 = 8.0;
const DIAMOND_GAP: f32 = 8.0;
const DIAMOND_RADIUS: f32 = 2.0;
const DIAMOND_RISE: f32 = 2.0;

/// The checklist: a paragraph, five rows of 26 px, then the "at startup" checkbox.
const CHECKLIST_X: f32 = PAGE_X;
const CHECKLIST_WIDTH: f32 = 736.0;
const CHECK_PARAGRAPH_Y: f32 = 104.0;
const CHECK_PARAGRAPH_FONT: f32 = 13.0;
const CHECK_ROWS_Y: f32 = 126.0;
const CHECK_ROW_HEIGHT: f32 = 26.0;
/// The line of the "at startup" checkbox under the rows.
const CHECK_LINE: f32 = 20.0;
const CHECK_MARK: f32 = 15.0;
const CHECK_LABEL_X: f32 = CHECK_MARK + 10.0;
const CHECK_FONT: f32 = 13.0;
const CHECK_DETAIL_FONT: f32 = 12.0;
const STARTUP_LABEL: &str = "Check settings at startup (disables automatically if all settings are correct)";

/// The vertical shifts that a few texts need to sit where the reference's do (the browser rounds each text from its own fractional
/// position, see `init_dialog`). Measured on picture `031` (vertical centre of the ink, Rust minus Electron, before the shift).
const ROOT_LABEL_DY: f32 = 0.0;
const TITLE_DY: f32 = 4.0;
const BANNER_DY: f32 = 0.0;
const PARAGRAPH_DY: f32 = -2.0;
const ROW_LABEL_DY: f32 = 0.0;
const WRAPPING_LABEL_DY: f32 = 1.0;
const DETAIL_DY: f32 = -1.0;
/// The three footer buttons: OK waits while a save is being written, Apply is on while there is something to write and nothing is being
/// written (`disabled={isSaving}` and `disabled={anyOf(!isDirty, isSaving)}`).
fn footer_buttons(ok_enabled: bool, apply_enabled: bool) -> [FooterButton<'static>; 3] {
    [
        FooterButton {
            label: "OK",
            test_id: "settings-ok",
            primary: true,
            enabled: ok_enabled,
        },
        FooterButton {
            label: "Cancel",
            test_id: "settings-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Apply",
            test_id: "settings-apply",
            primary: false,
            enabled: apply_enabled,
        },
    ]
}

/// One visible row of the page tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageRow {
    pub id: String,
    pub title: String,
    pub depth: usize,
    pub has_children: bool,
    pub expanded: bool,
    /// The page's small icon (sub-pages only; the two roots draw a diamond instead).
    pub icon: Option<&'static str>,
    /// A search is on and this page matches it (shown bold).
    pub matched: bool,
}

/// The icon a page shows in the rail (`MAC_PAGE_ICONS`).
pub fn page_icon(id: &str) -> Option<&'static str> {
    match id {
        "general" | "gitconfig" => Some("settings-gear"),
        "appearance" => Some("theme-system"),
        "links" => Some("external-link"),
        "hotkeys" => Some("key"),
        "scripts" => Some("console"),
        "advanced" => Some("information"),
        "confirmations" => Some("check"),
        _ => None,
    }
}

/// The text a search looks in: the title, the intro, the group titles and the setting labels, lower case.
fn search_text(page: &SettingsPageDef) -> String {
    let mut parts = vec![page.title.clone(), page.intro.clone().unwrap_or_default()];
    for group in &page.groups {
        parts.push(group.title.clone().unwrap_or_default());
        parts.extend(group.settings.iter().map(|s| s.label.clone()));
    }
    parts.join(" ").to_lowercase()
}

/// A page and the pages under it, after the search filter.
struct Node<'a> {
    page: &'a SettingsPageDef,
    matched: bool,
    children: Vec<Node<'a>>,
}

/// The pages under `parent`: with a search, a page stays when it or any page under it matches, so a match never hides its path.
fn build_nodes<'a>(pages: &'a [SettingsPageDef], parent: Option<&str>, keywords: &[String]) -> Vec<Node<'a>> {
    let mut nodes = Vec::new();
    for page in pages
        .iter()
        .filter(|p| !p.windows_only && p.parent.as_deref() == parent)
    {
        let children = build_nodes(pages, Some(&page.id), keywords);
        let text = search_text(page);
        let matched = !keywords.is_empty() && keywords.iter().all(|k| text.contains(k));
        if !keywords.is_empty() && !matched && children.is_empty() {
            continue;
        }
        nodes.push(Node {
            page,
            matched,
            children,
        });
    }
    nodes
}

/// Appends the rows of `nodes`, going into a node's children only when it is expanded.
fn flatten(nodes: &[Node<'_>], depth: usize, expanded: &dyn Fn(&str) -> bool, rows: &mut Vec<PageRow>) {
    for node in nodes {
        let has_children = !node.children.is_empty();
        let is_expanded = has_children && expanded(&node.page.id);
        rows.push(PageRow {
            id: node.page.id.clone(),
            title: node.page.title.clone(),
            depth,
            has_children,
            expanded: is_expanded,
            icon: page_icon(&node.page.id),
            matched: node.matched,
        });
        if is_expanded {
            flatten(&node.children, depth + 1, expanded, rows);
        }
    }
}

/// The rows the tree shows. Every page with pages under it starts expanded, except those the user collapsed; a search expands them all.
pub fn page_rows(pages: &[SettingsPageDef], collapsed: &BTreeSet<String>, search: &str) -> Vec<PageRow> {
    let keywords: Vec<String> = search
        .to_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let nodes = build_nodes(pages, None, &keywords);
    let searching = !keywords.is_empty();
    let mut rows = Vec::new();
    flatten(&nodes, 0, &|id| searching || !collapsed.contains(id), &mut rows);
    rows
}

/// Selecting a page that has no body of its own (an `app` page without groups) shows its first sub-page instead.
pub fn redirect_to_first_child(id: &str, pages: &[SettingsPageDef]) -> String {
    let Some(page) = pages.iter().find(|p| p.id == id) else {
        return id.to_owned();
    };
    if !page.groups.is_empty() || page.kind != SettingsPageKind::App {
        return id.to_owned();
    }
    pages
        .iter()
        .find(|p| p.parent.as_deref() == Some(id))
        .map_or_else(|| id.to_owned(), |p| p.id.clone())
}

/// One line of the checklist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckRow {
    pub id: &'static str,
    pub label: &'static str,
    pub ok: bool,
    pub detail: String,
    /// The answer has not arrived yet (only the git row waits for it).
    pub pending: bool,
}

/// The five lines of the "Git Extensions" page, from the merged config and the git version (`ChecklistPage`).
pub fn checklist_rows(config: &ConfigView) -> Vec<CheckRow> {
    // 1. Only the merged view counts; before its answer there are no entries and no version.
    let arrived = config.scope.as_deref() == Some("effective");
    let value = |key: &str| -> String {
        if !arrived {
            return String::new();
        }
        config
            .entries
            .iter()
            .rev()
            .find(|e| e.key == key)
            .map(|e| e.value.clone())
            .unwrap_or_default()
    };
    let or = |text: String, fallback: &str| -> String {
        if text.is_empty() {
            fallback.to_owned()
        } else {
            text
        }
    };
    // 2. The version of git, as `git --version` prints it.
    let git_text = config
        .git_version
        .as_deref()
        .filter(|_| arrived)
        .map(|v| format!("git version {v}"))
        .unwrap_or_default();
    let (name_, email) = (value("user.name"), value("user.email"));
    vec![
        CheckRow {
            id: "git",
            label: "Git is found and its version is supported",
            ok: !git_text.is_empty(),
            detail: if !arrived {
                "Checking…".to_owned()
            } else {
                or(git_text.clone(), "git was not found")
            },
            pending: !arrived,
        },
        CheckRow {
            id: "user",
            label: "User name and e-mail are configured",
            ok: !name_.is_empty() && !email.is_empty(),
            detail: format!("{name_} <{email}>"),
            pending: false,
        },
        CheckRow {
            id: "merge",
            label: "A merge tool is configured",
            ok: !value("merge.tool").is_empty(),
            detail: or(value("merge.tool"), "not set"),
            pending: false,
        },
        CheckRow {
            id: "diff",
            label: "A diff tool is configured",
            ok: !value("diff.tool").is_empty(),
            detail: or(value("diff.tool"), "not set"),
            pending: false,
        },
        CheckRow {
            id: "editor",
            label: "An editor is configured",
            ok: !value("core.editor").is_empty(),
            detail: or(value("core.editor"), "not set (git will use its default)"),
            pending: false,
        },
    ]
}

/// The dialog's state.
#[derive(Clone, Debug)]
pub struct SettingsDialogState {
    pub open: bool,
    /// The selected page.
    pub page: String,
    pub search: String,
    /// The pages the user folded (a page with pages under it starts unfolded).
    pub collapsed: BTreeSet<String>,
    /// "Check settings at startup" (default on; the original keeps it in the persisted UI state, not built here).
    pub check_at_startup: bool,
    /// The edited copy of the app settings (`draft`); `None` until the dialog is opened.
    pub draft: Option<Draft>,
    /// What the generic pages keep between frames (the number boxes' text, the open select).
    pub pages: PagesUi,
    /// What the Revision links page keeps between frames (the rule being edited); it starts afresh whenever the page is entered.
    pub links: LinksUi,
    /// What the Hotkeys page keeps between frames (the scope, the command and the chord being recorded); it starts afresh whenever the
    /// page is entered.
    pub hotkeys: HotkeysUi,
    /// What the Scripts page keeps between frames (the script being edited and the text of its boxes); it starts afresh whenever the page is
    /// entered.
    pub scripts: ScriptsUi,
    /// A write that was sent and has not been seen in the core yet (`savingBy`): which button started it.
    pub saving: Option<Saving>,
    /// Why the last save failed (`error`), shown in a red banner above the page.
    pub error: Option<String>,
    /// The source the git pages show (`scope`).
    pub scope: GitScope,
    /// The edits of git config that wait for OK or Apply (`gitDraft`).
    pub git: GitDraft,
    /// The open repository's folder, which the local source reads and writes.
    pub repo_path: Option<String>,
    /// A config command this dialog sent that the core has not answered yet: the revision of the config the core held when it was sent.
    pub asked: Option<u64>,
    /// The app settings of a save are still being written.
    app_pending: bool,
    /// The git batches of a save that are not sent yet, and whether one has been sent and not answered.
    git_queue: VecDeque<GitBatch>,
    git_in_flight: bool,
}

/// Which button started the save that is being written (only that one shows the spinner in the original; both are disabled).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saving {
    Ok,
    Apply,
}

impl Default for SettingsDialogState {
    fn default() -> Self {
        Self {
            open: false,
            page: FIRST_PAGE.to_owned(),
            search: String::new(),
            collapsed: BTreeSet::new(),
            check_at_startup: true,
            draft: None,
            pages: PagesUi::default(),
            links: LinksUi::default(),
            hotkeys: HotkeysUi::default(),
            scripts: ScriptsUi::default(),
            saving: None,
            error: None,
            scope: GitScope::Effective,
            git: GitDraft::default(),
            repo_path: None,
            asked: None,
            app_pending: false,
            git_queue: VecDeque::new(),
            git_in_flight: false,
        }
    }
}

/// Opens the dialog on its first page and asks the core for what the checklist shows: the merged config of the open repository and the
/// version of git.
pub fn open(
    state: &mut SettingsDialogState,
    view: &ReadView<'_>,
    repo_path: Option<&str>,
    out: &mut Vec<Intent>,
) {
    let held = view.slice::<SettingsState>();
    let saved = held.map(|s| s.settings().clone());
    let revision = held.map_or(0, |s| s.config().revision);
    open_with(state, saved.as_ref(), repo_path, revision, out);
}

/// "Keyboard Shortcuts…" of the Help menu: [`open`] on the Hotkeys page.
pub fn open_shortcuts(
    state: &mut SettingsDialogState,
    view: &ReadView<'_>,
    repo_path: Option<&str>,
    out: &mut Vec<Intent>,
) {
    open(state, view, repo_path, out);
    state.page = HOTKEYS_PAGE.to_owned();
}

/// [`open`] with the settings the core holds given.
pub fn open_with(
    state: &mut SettingsDialogState,
    saved: Option<&gx_settings_model::AppSettings>,
    repo_path: Option<&str>,
    config_revision: u64,
    out: &mut Vec<Intent>,
) {
    // 1. The controls edit a copy of what the core holds now; the copy is thrown away when the dialog closes. The merged view is asked for
    //    below, so the dialog waits for an answer newer than the config the core holds now.
    *state = SettingsDialogState {
        open: true,
        draft: saved.map(Draft::new),
        repo_path: repo_path.map(str::to_owned),
        asked: Some(config_revision),
        ..SettingsDialogState::default()
    };
    let mut params = json!({ "scope": "effective" });
    if let Some(path) = repo_path {
        params["repoPath"] = json!(path);
    }
    out.push(Intent::run("settings.loadConfig", params));
}

/// What a press of OK or Apply (or Enter) does with the draft.
#[derive(Clone, Debug, PartialEq)]
pub enum SaveStep {
    /// Nothing is written and the dialog stays (Apply with nothing changed).
    Nothing,
    /// Nothing is written and the dialog closes (OK with nothing changed).
    Close,
    /// Send this patch to `settings.update` and wait for the core to hold it.
    Write(serde_json::Value),
}

/// The step for `by` (`save`): a clean draft writes nothing, a draft whose changes cancelled out writes nothing either, anything else sends
/// the changed sections.
pub fn save_step(draft: &mut Draft, by: Saving) -> SaveStep {
    // 1. Ticking a box and unticking it leaves Apply on but nothing to send: that counts as written.
    let nothing_to_send = draft.patch().as_object().is_some_and(serde_json::Map::is_empty);
    if draft.is_dirty() && nothing_to_send {
        draft.mark_saved();
    }
    // 2. A clean draft: OK just closes, Apply has nothing to do.
    if !draft.is_dirty() {
        return match by {
            Saving::Ok => SaveStep::Close,
            Saving::Apply => SaveStep::Nothing,
        };
    }
    SaveStep::Write(draft.patch())
}

/// How a write that was sent stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Settled {
    /// The core does not hold the draft yet.
    Waiting,
    /// The core holds the draft.
    Written,
    /// The core holds it but could not put it on disk; these are its words.
    Failed(String),
}

/// Looks at what the core holds. A failed disk write is reported by the core after it took the value, and taking a value clears the
/// previous error, so an error is only this write's once the core holds the draft.
pub fn settle_save(
    draft: &Draft,
    core: &gx_settings_model::AppSettings,
    save_error: Option<&str>,
) -> Settled {
    if !draft.matches(core) {
        return Settled::Waiting;
    }
    match save_error {
        Some(words) => Settled::Failed(words.to_owned()),
        None => Settled::Written,
    }
}

/// What the git stage of a save does next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitStep {
    /// Nothing yet: a batch is out, or the core is still answering an earlier question.
    Waiting,
    /// Send this batch.
    Send(GitBatch),
    /// The save stops here; these are the words.
    Failed(String),
    /// Every batch is written.
    Done,
}

/// The next step of the git stage (`save`'s loop over `gitDraft`): the batches go one at a time, each only once the core has answered the
/// one before (a newer config request replaces an older one still running), and the first refusal ends the save. `idle` is whether the core
/// has answered everything this dialog asked; `error` is the words of the answer that arrived.
pub fn git_step(
    queue: &mut VecDeque<GitBatch>,
    in_flight: &mut bool,
    idle: bool,
    error: Option<&str>,
    has_repo: bool,
) -> GitStep {
    // 1. A batch that was sent: wait for its answer, then see whether git took it.
    if *in_flight {
        if !idle {
            return GitStep::Waiting;
        }
        *in_flight = false;
        if let Some(words) = error {
            return GitStep::Failed(words.to_owned());
        }
    }
    // 2. Nothing left to send: the save is done.
    let Some(next) = queue.front() else {
        return GitStep::Done;
    };
    if !idle {
        return GitStep::Waiting;
    }
    // 3. The repository's own file cannot be written when no repository is open.
    if next.scope == GitScope::Local && !has_repo {
        let key = next.changes.first().map(|c| c.key.clone()).unwrap_or_default();
        return GitStep::Failed(format!("{key}: there is no open repository to write to"));
    }
    *in_flight = true;
    match queue.pop_front() {
        Some(batch) => GitStep::Send(batch),
        None => GitStep::Done,
    }
}

/// OK, Apply or Enter was pressed: send what changed, or just close.
fn begin_save(state: &mut SettingsDialogState, by: Saving, out: &mut Vec<Intent>) {
    // 1. One write at a time (`isSaving`: Enter or Apply pressed again while it is being written does nothing).
    if state.saving.is_some() {
        return;
    }
    let git_waiting = !state.git.is_empty();
    // 2. The app settings are written first, when they changed; a draft whose changes cancelled out counts as written.
    let app_step = state.draft.as_mut().map(|draft| save_step(draft, by));
    if let Some(SaveStep::Write(patch)) = app_step {
        state.error = None;
        out.push(Intent::run("settings.update", patch));
        state.app_pending = true;
        state.saving = Some(by);
        return;
    }
    // 3. Then git config, one run of edits of one source at a time.
    if git_waiting {
        state.error = None;
        state.git_queue = state.git.batches().into();
        state.saving = Some(by);
        return;
    }
    // 4. Nothing changed: OK just closes, Apply has nothing to do.
    if by == Saving::Ok {
        state.open = false;
    }
}

/// Puts a failed save on the page: the dialog stays, what was edited stays, and the banner says why.
fn fail_save(state: &mut SettingsDialogState, words: &str) {
    state.saving = None;
    state.app_pending = false;
    state.git_queue.clear();
    state.git_in_flight = false;
    state.error = Some(format!("Failed to save all settings: {words}"));
}

/// Takes a save that was sent one step on, looking at what the core holds now. Returns true when the dialog was closed (OK, all written).
fn advance_save(
    state: &mut SettingsDialogState,
    by: Saving,
    core: Option<&gx_settings_model::AppSettings>,
    save_error: Option<&str>,
    config: &ConfigView,
    out: &mut Vec<Intent>,
) -> bool {
    // 1. The app settings: written when the core holds the draft.
    if state.app_pending {
        let settled = match (state.draft.as_ref(), core) {
            (Some(draft), Some(core)) => settle_save(draft, core, save_error),
            _ => Settled::Written,
        };
        match settled {
            Settled::Waiting => return false,
            Settled::Written => {
                if let Some(draft) = state.draft.as_mut() {
                    draft.mark_saved();
                }
                state.app_pending = false;
                state.git_queue = state.git.batches().into();
            }
            Settled::Failed(words) => {
                fail_save(state, &words);
                return false;
            }
        }
    }
    // 2. Git config: a batch at a time.
    let step = git_step(
        &mut state.git_queue,
        &mut state.git_in_flight,
        state.asked.is_none(),
        config.error.as_deref(),
        state.repo_path.is_some(),
    );
    match step {
        GitStep::Waiting => false,
        GitStep::Send(batch) => {
            out.push(Intent::run(
                "settings.applyConfig",
                batch.params(state.repo_path.as_deref()),
            ));
            state.asked = Some(config.revision);
            false
        }
        GitStep::Failed(words) => {
            fail_save(state, &words);
            false
        }
        GitStep::Done => {
            // 3. Everything is in: the dialog is clean again, and OK closes it.
            state.git.clear();
            state.saving = None;
            state.error = None;
            if by == Saving::Ok {
                state.open = false;
                return true;
            }
            false
        }
    }
}

/// The source the page being shown needs the core to hold: the merged view for the checklist, the chosen one for a git page.
fn wanted_source(state: &SettingsDialogState) -> Option<GitScope> {
    let page = settings_pages().iter().find(|p| p.id == state.page)?;
    if page.id == FIRST_PAGE {
        return Some(GitScope::Effective);
    }
    (page.kind == SettingsPageKind::Git).then_some(state.scope)
}

/// Asks the core for the source the page needs when it holds another one (the original reads all four when it opens; the core keeps one).
fn ask_for_source(state: &mut SettingsDialogState, config: &ConfigView, out: &mut Vec<Intent>) {
    // 1. Nothing is asked while a save is writing or an earlier question is out.
    if state.saving.is_some() || state.asked.is_some() {
        return;
    }
    let Some(want) = wanted_source(state) else {
        return;
    };
    if config.scope.as_deref() == Some(want.name()) {
        return;
    }
    // 2. The repository's own file needs a repository; without one the page shows nothing in it.
    if want == GitScope::Local && state.repo_path.is_none() {
        return;
    }
    let mut params = json!({ "scope": want.name() });
    if let Some(path) = &state.repo_path {
        params["repoPath"] = json!(path);
    }
    out.push(Intent::run("settings.loadConfig", params));
    state.asked = Some(config.revision);
}

/// Draws the dialog when it is open and applies what the user did: Cancel, the close control and Escape close it without saving; OK and
/// Enter save what changed and close; Apply saves and stays; a row selects its page, a twisty folds it; a control edits the draft.
pub fn show(ctx: &Context, view: &ReadView<'_>, state: &mut SettingsDialogState, out: &mut Vec<Intent>) {
    if !state.open {
        return;
    }
    let (config, core, save_error) = view
        .slice::<SettingsState>()
        .map(|s| {
            (
                s.config().clone(),
                Some(s.settings().clone()),
                s.save_error().map(str::to_owned),
            )
        })
        .unwrap_or_default();
    // 1. An answer to a config command this dialog sent ends the wait for it.
    if state.asked.is_some_and(|revision| config.revision > revision) {
        state.asked = None;
    }
    // 2. A save that was sent goes on, so the buttons below are drawn for what is true now.
    if let Some(by) = state.saving {
        if advance_save(state, by, core.as_ref(), save_error.as_deref(), &config, out) {
            return;
        }
    }
    // 3. The source the page shows is asked for when the core holds another.
    ask_for_source(state, &config, out);
    let dirty = state.draft.as_ref().is_some_and(Draft::is_dirty) || !state.git.is_empty();
    let busy = state.saving.is_some();
    let buttons = footer_buttons(!busy, dirty && !busy);
    let spec = PanelSpec {
        test_id: DIALOG_ID,
        title: "Settings",
        icon: "settings-gear",
        width: WIDTH,
        height: HEIGHT,
        buttons: &buttons,
        keys: true,
        plain_body: true,
        footer_strip: None,
        over_dialog: false,
        covered: false,
    };
    // 2. An open select list takes Escape and Enter for itself: the dialog behind it stays.
    let list_was_open = state.pages.open_select.is_some() || state.scripts.open_event.is_some();
    let page_before = state.page.clone();
    // The Hotkeys page shows the keymap the core holds now.
    state.hotkeys.keymap = view
        .slice::<gx_feature_hotkeys::HotkeyState>()
        .map(gx_feature_hotkeys::HotkeyState::keymap)
        .unwrap_or_default();
    // The Scripts page shows the scripts the core holds now.
    settings_scripts::sync(
        &mut state.scripts,
        settings_scripts::scripts_of(view),
        state.repo_path.clone(),
    );
    let outcome = show_panel(ctx, &spec, |ui| draw_body(ui, state, &config));
    // The chords the page's buttons asked to store go to the core; while its recording box has the keyboard Escape and Enter are chords,
    // so the dialog leaves them alone from the next frame on.
    out.append(&mut state.hotkeys.asks);
    gx_ui_kit::widgets::sheet::hold_keys(ctx, DIALOG_ID, state.hotkeys.recording);
    // 3. A list left open on another page is dropped; the open one is drawn above the dialog.
    if state.page != page_before {
        state.pages.open_select = None;
        state.links = LinksUi::default();
        state.hotkeys = HotkeysUi::default();
        state.scripts = ScriptsUi::default();
    }
    match settings_pages().iter().find(|p| p.id == state.page) {
        Some(page) if page.kind == SettingsPageKind::App || page.id == settings_pages::COLORS_PAGE => {
            if let Some(draft) = state.draft.as_mut() {
                settings_pages::show_select_list(ctx, page, draft, &mut state.pages);
            }
        }
        Some(page) if page.kind == SettingsPageKind::Git => {
            let scope = state.scope;
            let mut values = GitValues {
                draft: &mut state.git,
                entries: entries_of(&config, scope),
                scope,
            };
            settings_pages::show_select_list(ctx, page, &mut values, &mut state.pages);
        }
        _ => {}
    }
    // 3a. The Event select of the Scripts page lists its choices above the dialog; what the page asked of the core goes out at once (the page
    //     keeps no draft, so Cancel does not take a change back).
    settings_scripts::show_event_list(ctx, &mut state.scripts);
    out.append(&mut state.scripts.asks);
    // 3b. A Browse button that was pressed asks the app for a file; the answer comes back through `deliver_file`.
    if let Some(ask) = state.pages.browse.take() {
        state.pages.asking = Some(ask);
        out.push(Intent::Browse {
            field: BrowseField::SettingsFile,
        });
    }
    // 4. Escape with a list open closes the list only (the panel read the key first, so the list is closed here).
    if outcome.escape && list_was_open {
        state.pages.open_select = None;
        state.scripts.open_event = None;
    }
    // 5. Cancel, the close control and Escape close without saving.
    let pressed = outcome.pressed.as_deref();
    if outcome.close || pressed == Some("settings-cancel") || (outcome.escape && !list_was_open) {
        state.open = false;
        return;
    }
    // 6. OK and Enter save and close; Apply saves and stays.
    if pressed == Some("settings-ok") || (outcome.enter && !list_was_open) {
        begin_save(state, Saving::Ok, out);
    } else if pressed == Some("settings-apply") {
        begin_save(state, Saving::Apply, out);
    }
}

/// The app's answer to a Browse button's question: the file picked goes into the setting that asked when the page is next drawn; a
/// cancelled picker (`None`) changes nothing.
pub fn deliver_file(state: &mut SettingsDialogState, path: Option<String>) {
    let ask = state.pages.asking.take();
    if let (Some(ask), Some(path)) = (ask, path) {
        state.pages.picked = Some((ask, path));
    }
}

/// The two panes.
fn draw_body(ui: &mut Ui, state: &mut SettingsDialogState, config: &ConfigView) {
    let d = Design::of(ui.visuals().dark_mode);
    let area = ui.max_rect();
    let o = area.min;
    let at = |x: f32, y: f32| Pos2::new(o.x + x, o.y + y);
    let pages = settings_pages();
    // 1. The body is white with rounded corners; the left pane is the window's colour with the left corners rounded and a rule on its right.
    ui.painter()
        .rect_filled(area, CornerRadius::same(BODY_RADIUS), d.content);
    let pane = Rect::from_min_size(o, Vec2::new(PANE_WIDTH, area.height()));
    ui.painter().rect_filled(
        pane,
        CornerRadius {
            nw: BODY_RADIUS,
            sw: BODY_RADIUS,
            ne: 0,
            se: 0,
        },
        d.window,
    );
    ui.painter().vline(
        o.x + PANE_WIDTH - 0.5,
        area.y_range(),
        Stroke::new(1.0_f32, d.separator),
    );
    // 2. The search box, then the tree under it.
    let search_rect = Rect::from_min_size(
        at(PANE_PAD_X, PANE_PAD_Y),
        Vec2::new(PANE_WIDTH - 1.0 - 2.0 * PANE_PAD_X, SEARCH_HEIGHT),
    );
    text_box_hinted(
        ui,
        search_rect,
        &mut state.search,
        true,
        Some("settings-search"),
        "Type to find",
    );
    // The original shows a loading dialog first, whose place this one takes, so its `focusFirstField` finds no field.
    gx_ui_kit::widgets::a11y::no_first_field(ui.ctx());
    let tree_rect = Rect::from_min_max(
        at(PANE_PAD_X, TREE_TOP),
        Pos2::new(search_rect.max.x, area.max.y - PANE_PAD_Y),
    );
    draw_tree(ui, state, pages, tree_rect, &d);
    // 3. The right pane: the selected page.
    let page = pages
        .iter()
        .find(|p| p.id == state.page)
        .or_else(|| pages.first());
    if let Some(page) = page {
        draw_page(ui, state, page, config, o, &d);
    }
}

/// The tree's rows from the top: each is a node of its own (`settings-page-<id>`), its twisty too.
fn draw_tree(
    ui: &mut Ui,
    state: &mut SettingsDialogState,
    pages: &[SettingsPageDef],
    area: Rect,
    d: &Design,
) {
    let tree = ui.interact(
        area,
        ui.id().with("settings-tree"),
        Sense::focusable_noninteractive(),
    );
    tag(ui.ctx(), &tree, Some("settings-tree"));
    gx_ui_kit::widgets::a11y::speak(ui.ctx(), &tree, egui::accesskit::Role::Tree, "Settings pages");
    let rows = page_rows(pages, &state.collapsed, &state.search);
    let mut top = area.min.y;
    let mut clicked: Option<String> = None;
    let mut toggled: Option<(String, bool)> = None;
    for (index, row) in rows.iter().enumerate() {
        let root = row.depth == 0;
        // 1. A root row (but the first) has 6 px above it.
        if root && index > 0 {
            top += ROOT_GAP;
        }
        let selected = row.id == state.page;
        let label = row_label(ui, row, selected, d);
        // A sub-page grows with the lines of its label; the height comes from the line count, because the galley's own height is
        // rounded up to whole pixels (three lines: 48 instead of 46.875) and the rows below would drift down.
        let height = if root {
            ROW_HEIGHT
        } else {
            ROW_HEIGHT.max(label.rows.len() as f32 * WRAP_LINE + 2.0 * WRAP_PAD_Y)
        };
        let rect = Rect::from_min_size(Pos2::new(area.min.x, top), Vec2::new(area.width(), height));
        // 2. The row: selected is the selection tint, hovered the hover layer.
        let response = ui.interact(rect, ui.id().with(("settings-row", &row.id)), Sense::CLICK);
        gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::TreeItem);
        tag(ui.ctx(), &response, Some(&format!("settings-page-{}", row.id)));
        name(ui.ctx(), &response, &row.title);
        if selected {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(ROW_RADIUS), d.selection_tint);
        } else if response.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(ROW_RADIUS), d.control_hover);
        }
        // 3. The twisty, the page's icon (a root draws its diamond with the label) and the label. A row below the wrapped one starts on a
        // fraction (the wrapped row is 52.875 px high); the browser puts an icon's box on the whole pixel below its fractional top.
        let centre_y = rect.center().y;
        let icon_top = |size: f32| (centre_y - size / 2.0).floor() + size / 2.0;
        let content = rect.min.x + ROW_PAD_X + row.depth as f32 * ROW_INDENT;
        let twisty = Rect::from_min_size(Pos2::new(content, rect.min.y), Vec2::new(TWISTY, rect.height()));
        if row.has_children {
            let hit = ui.interact(twisty, ui.id().with(("settings-twisty", &row.id)), Sense::CLICK);
            tag(ui.ctx(), &hit, Some(&format!("settings-twisty-{}", row.id)));
            name(ui.ctx(), &hit, if row.expanded { "Collapse" } else { "Expand" });
            paint_icon_at(
                ui,
                if row.expanded {
                    "chevron-down-thick"
                } else {
                    "chevron-right-thick"
                },
                Pos2::new(twisty.center().x - TWISTY_ICON / 2.0, icon_top(TWISTY_ICON)),
                TWISTY_ICON,
                d.label_3,
            );
            if hit.clicked() {
                toggled = Some((row.id.clone(), row.expanded));
            }
        }
        let after_twisty = content + TWISTY + ROW_GAP;
        let ink = row_ink(row, selected, d);
        let label_x = if root {
            // The diamond: 8 px, turned 45 degrees, 8 px before the text, its middle 2 px above the row's (it sits on the text's baseline).
            let centre = Pos2::new(after_twisty + DIAMOND / 2.0, centre_y - DIAMOND_RISE);
            paint_diamond(ui, centre, d.warning);
            after_twisty + DIAMOND + DIAMOND_GAP
        } else {
            if let Some(icon) = row.icon {
                paint_icon_at(
                    ui,
                    icon,
                    Pos2::new(after_twisty, icon_top(PAGE_ICON)),
                    PAGE_ICON,
                    ink,
                );
            }
            after_twisty + PAGE_ICON + ROW_GAP
        };
        // A one-line label of a depth-2 page sits a pixel lower than the standard placement (its box is a wrapping one).
        let dy = if root {
            ROOT_LABEL_DY
        } else if row.depth >= 2 && label.rows.len() == 1 {
            WRAPPING_LABEL_DY
        } else {
            ROW_LABEL_DY
        };
        // A wrapped label starts under the row's 3 px padding; a one-line label is centred in the row.
        let label_y = if label.rows.len() > 1 {
            rect.min.y + WRAP_PAD_Y
        } else {
            centre_y - label.size().y / 2.0
        };
        ui.painter()
            .galley(Pos2::new(label_x, label_y + TEXT_NUDGE_Y + dy), label, ink);
        if response.clicked() && toggled.is_none() {
            clicked = Some(row.id.clone());
        }
        top += height;
    }
    if clicked.is_some() || toggled.is_some() {
        // A press on a row gives the tree the keyboard.
        tree.request_focus();
    }
    // Enter means nothing in the tree, so it is not read as OK either (the original's tree is no form field).
    gx_ui_kit::widgets::sheet::keep_enter(ui.ctx(), DIALOG_ID, tree.has_focus());
    // 3b. The keys, while the tree has the keyboard.
    let key_rows: Vec<KeyRow> = rows
        .iter()
        .map(|row| KeyRow {
            depth: row.depth,
            selectable: true,
            expanded: row.has_children.then_some(row.expanded),
        })
        .collect();
    let current = rows.iter().position(|row| row.id == state.page);
    match tree_keys(ui.ctx(), &tree, &key_rows, current, false) {
        Some(TreeMove::Select(at)) => clicked = Some(rows[at].id.clone()),
        Some(TreeMove::Toggle(at, open)) => toggled = Some((rows[at].id.clone(), !open)),
        _ => {}
    }
    // 4. What was done: a twisty folds, a row selects (a page without a body shows its first sub-page).
    if let Some((id, expanded)) = toggled {
        if expanded {
            state.collapsed.insert(id);
        } else {
            state.collapsed.remove(&id);
        }
    }
    if let Some(id) = clicked {
        state.page = redirect_to_first_child(&id, pages);
    }
}

/// The ink of a row's label: a root is the label's colour, a sub-page the quieter one, the selected one the accent.
fn row_ink(row: &PageRow, selected: bool, d: &Design) -> Color32 {
    if selected {
        d.accent
    } else if row.depth == 0 {
        d.label
    } else {
        d.label_2
    }
}

/// The label laid out: a root is bold, the selected page and a search match semi-bold, a depth-2 label wraps.
fn row_label(ui: &Ui, row: &PageRow, selected: bool, d: &Design) -> std::sync::Arc<egui::Galley> {
    let weight = if row.depth == 0 || selected || row.matched {
        600
    } else {
        400
    };
    let mut job = egui::text::LayoutJob::single_section(
        row.title.clone(),
        egui::text::TextFormat {
            font_id: FontId::new(ROW_FONT, weight_family(weight)),
            color: row_ink(row, selected, d),
            line_height: Some(WRAP_LINE),
            ..Default::default()
        },
    );
    if row.depth >= 2 {
        job.wrap.max_width = WRAP_WIDTH;
    }
    ui.painter().layout_job(job)
}

/// A square of `DIAMOND` px with 2 px corners, turned 45 degrees (the root pages' marker): four arcs of 90 degrees around the corners'
/// centres, which lie `(DIAMOND / 2 - radius) x sqrt 2` from the middle on the axes.
fn paint_diamond(ui: &Ui, centre: Pos2, colour: Color32) {
    let reach = (DIAMOND / 2.0 - DIAMOND_RADIUS) * std::f32::consts::SQRT_2;
    let mut points = Vec::new();
    // Each tip: the corner circle's centre and the angle its arc starts at (screen y points down, so the arcs run clockwise).
    for (tip, from) in [
        (Vec2::new(reach, 0.0), -45.0_f32),
        (Vec2::new(0.0, reach), 45.0),
        (Vec2::new(-reach, 0.0), 135.0),
        (Vec2::new(0.0, -reach), 225.0),
    ] {
        for step in 0..=6 {
            let angle = (from + 15.0 * step as f32).to_radians();
            points.push(centre + tip + DIAMOND_RADIUS * Vec2::new(angle.cos(), angle.sin()));
        }
    }
    ui.painter()
        .add(egui::Shape::convex_polygon(points, colour, Stroke::NONE));
}

/// The right pane: the page's title, its banner and its body.
fn draw_page(
    ui: &mut Ui,
    state: &mut SettingsDialogState,
    page: &SettingsPageDef,
    config: &ConfigView,
    o: Pos2,
    d: &Design,
) {
    let at = |x: f32, y: f32| Pos2::new(o.x + x, o.y + y);
    // 1. The title.
    let title_rect = Rect::from_min_size(at(PAGE_X, TITLE_TOP), Vec2::new(PAGE_WIDTH, TITLE_HEIGHT));
    let title_node = ui.interact(title_rect, ui.id().with("settings-page-title"), Sense::hover());
    tag(ui.ctx(), &title_node, Some("settings-page-title"));
    name(ui.ctx(), &title_node, &page.title);
    ui.painter().text(
        Pos2::new(title_rect.min.x, title_rect.center().y + TEXT_NUDGE_Y + TITLE_DY),
        Align2::LEFT_CENTER,
        &page.title,
        FontId::new(TITLE_FONT, weight_family(600)),
        d.label,
    );
    // 2. A page that saves as you type says so in a banner (the checklist); without one the page starts under the title's box.
    let mut top = TITLE_TOP + TITLE_BOX;
    if page.instant_save {
        let banner = Rect::from_min_size(at(PAGE_X, BANNER_Y), Vec2::new(PAGE_WIDTH, BANNER_HEIGHT));
        let node = ui.interact(banner, ui.id().with("settings-instant-note"), Sense::hover());
        tag(ui.ctx(), &node, Some("settings-instant-note"));
        name(ui.ctx(), &node, BANNER_TEXT);
        ui.painter()
            .rect_filled(banner, CornerRadius::same(8), d.accent_tint);
        ui.painter().text(
            Pos2::new(
                banner.min.x + BANNER_PAD_X,
                banner.center().y + TEXT_NUDGE_Y + BANNER_DY,
            ),
            Align2::LEFT_CENTER,
            BANNER_TEXT,
            FontId::new(BANNER_FONT, weight_family(400)),
            d.accent_strong,
        );
        top = BANNER_Y + BANNER_HEIGHT + PAGE_GAP;
    }
    // 3. Why a save failed, above the page (`settings-error`), 10 px under whatever is above it.
    if let Some(words) = state.error.clone() {
        top += draw_error_banner(ui, at(PAGE_X, top), PAGE_WIDTH, &words, d) + PAGE_GAP;
    }
    // 4. A git page has the Settings source strip under whatever is above it, and its own body under the strip.
    if page.kind == SettingsPageKind::Git {
        let strip_top = top + STRIP_MARGIN_TOP;
        draw_source_strip(ui, at(PAGE_X, strip_top), state, d);
        top = strip_top + strip_height() + STRIP_MARGIN_BOTTOM;
    }
    // 5. The page: a node of its own, with the body of the page inside.
    let page_rect = Rect::from_min_max(
        at(PAGE_X, top),
        at(PAGE_X + PAGE_WIDTH, ui.max_rect().height() - PAGE_BOTTOM),
    );
    let node = ui.interact(page_rect, ui.id().with("settings-page"), Sense::hover());
    tag(ui.ctx(), &node, Some("settings-page"));
    name(ui.ctx(), &node, &page.id);
    if page.id == FIRST_PAGE {
        // The checklist's rows are placed for a page that starts under the instant note; an error banner pushes them down with the page.
        let shifted = Pos2::new(o.x, o.y + (top - (BANNER_Y + BANNER_HEIGHT + PAGE_GAP)));
        draw_checklist(ui, state, config, shifted, d);
    } else if page.kind == SettingsPageKind::App || page.id == settings_pages::COLORS_PAGE {
        // The generic pages: the registry's groups and settings, editing the draft (Colors adds its own group under them).
        if let Some(draft) = state.draft.as_mut() {
            settings_pages::draw_page(ui, at(PAGE_X, top), page, draft, &mut state.pages, d);
        }
    } else if page.id == LINKS_PAGE {
        // Revision links: its own two panes, editing the rules in the draft.
        if let Some(draft) = state.draft.as_mut() {
            settings_links::draw(ui, page_rect.min, page_rect.height(), draft, &mut state.links, d);
        }
    } else if page.id == HOTKEYS_PAGE {
        // Hotkeys: the keymap the core holds; a change goes to the core at once, not through the draft.
        settings_hotkeys::draw(ui, page_rect, &mut state.hotkeys, d);
    } else if page.id == SCRIPTS_PAGE {
        // Scripts: the list the core holds; a change goes to the core at once, not through the draft.
        settings_scripts::draw(ui, page_rect, &mut state.scripts, d);
    } else if page.kind == SettingsPageKind::Git {
        draw_git_page(ui, state, page, config, page_rect, d);
    } else if page.kind == SettingsPageKind::Intro {
        draw_intro(ui, page, page_rect, d);
    }
}

/// The height of the strip: its label, the four radios and the padding and rule under them (119.08 in Chromium; the browser's own rounding
/// makes it 119.06).
pub fn strip_height() -> f32 {
    STRIP_LABEL_HEIGHT + STRIP_GAP + 4.0 * STRIP_ROW + 3.0 * STRIP_ROW_GAP + STRIP_PAD_BOTTOM + 1.0
}

/// The entries of `scope` when the core holds that source, none while it holds another (or is reading this one).
fn entries_of(config: &ConfigView, scope: GitScope) -> &[gx_feature_settings::ConfigEntryView] {
    if config.scope.as_deref() == Some(scope.name()) {
        &config.entries
    } else {
        &[]
    }
}

/// "Settings source": a label, a radio for each of the four sources with its "?" (hover for what the source is), and a rule under them.
fn draw_source_strip(ui: &mut Ui, top_left: Pos2, state: &mut SettingsDialogState, d: &Design) {
    let strip = Rect::from_min_size(top_left, Vec2::new(PAGE_WIDTH, strip_height()));
    let node = ui.interact(strip, ui.id().with("settings-source"), Sense::hover());
    tag(ui.ctx(), &node, Some("settings-source"));
    name(ui.ctx(), &node, "Settings source");
    // 1. The label, in the label colour and weight 600.
    ui.painter().text(
        Pos2::new(top_left.x, top_left.y + STRIP_LABEL_HEIGHT / 2.0 + TEXT_NUDGE_Y),
        Align2::LEFT_CENTER,
        "Settings source",
        FontId::new(STRIP_LABEL_FONT, weight_family(600)),
        d.label,
    );
    // 2. The radios, 21.55 px apart; the strip's text is the secondary colour. A press on the row or on its "?" picks the source.
    for (index, scope) in GitScope::ALL.into_iter().enumerate() {
        let row_top =
            top_left.y + STRIP_LABEL_HEIGHT + STRIP_GAP + index as f32 * (STRIP_ROW + STRIP_ROW_GAP);
        let radio = choice_in(
            ui,
            Pos2::new(top_left.x, row_top),
            scope.label(),
            state.scope == scope,
            true,
            &format!("settings-source-{}", scope.name()),
            true,
            None,
            Some(d.label_2),
        );
        let help_x = top_left.x + choice_width(ui, scope.label()) + HELP_AFTER;
        let help = Rect::from_min_size(
            Pos2::new(help_x, row_top + (STRIP_ROW - HELP_SIZE) / 2.0),
            Vec2::splat(HELP_SIZE),
        );
        let help_response = ui.interact(help, ui.id().with(("help-scope", scope.name())), Sense::click());
        tag(
            ui.ctx(),
            &help_response,
            Some(&format!("help-scope-{}", scope.name())),
        );
        name(ui.ctx(), &help_response, scope.help());
        paint_icon_at(
            ui,
            "help-circle",
            Pos2::new(help.min.x, help.center().y),
            HELP_SIZE,
            if help_response.hovered() {
                d.label_2
            } else {
                d.label_3
            },
        );
        if radio.clicked() || help_response.clicked() {
            state.scope = scope;
        }
        help_response.on_hover_text(scope.help());
    }
    // 3. The rule under the strip, across the page.
    ui.painter().hline(
        strip.x_range(),
        strip.max.y - 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
}

/// A git page: its controls over the source being shown, in a region that scrolls when the page is taller than the dialog.
fn draw_git_page(
    ui: &mut Ui,
    state: &mut SettingsDialogState,
    page: &SettingsPageDef,
    config: &ConfigView,
    region: Rect,
    d: &Design,
) {
    // 1. The controls wait for the core to hold the source (a repository's own file with no repository is empty and needs no wait).
    let scope = state.scope;
    let held = config.scope.as_deref() == Some(scope.name());
    let local_without_repo = scope == GitScope::Local && state.repo_path.is_none();
    if !held && !local_without_repo {
        return;
    }
    let content = settings_pages::place_page(ui, page, settings_pages::style_of(page), d).height;
    let mut values = GitValues {
        draft: &mut state.git,
        entries: entries_of(config, scope),
        scope,
    };
    // 2. A page taller than its region scrolls (the original's `.settings-page { overflow: auto }`); the scroll bar is not drawn.
    let mut inner = ui.new_child(UiBuilder::new().max_rect(region));
    ScrollArea::vertical()
        .id_salt(("settings-git-scroll", &page.id))
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(&mut inner, |ui| {
            let origin = ui.cursor().min;
            settings_pages::draw_page(ui, origin, page, &mut values, &mut state.pages, d);
            ui.allocate_space(Vec2::new(PAGE_WIDTH, content));
        });
}

/// A page that only introduces its subpages: one paragraph.
fn draw_intro(ui: &mut Ui, page: &SettingsPageDef, region: Rect, d: &Design) {
    let Some(text) = &page.intro else {
        return;
    };
    let line = Rect::from_min_size(
        Pos2::new(region.min.x, region.min.y + INTRO_TOP),
        Vec2::new(settings_pages::BODY_WIDTH, 17.55),
    );
    let node = ui.interact(line, ui.id().with("settings-intro"), Sense::hover());
    tag(ui.ctx(), &node, Some("settings-intro"));
    name(ui.ctx(), &node, text);
    ui.painter().text(
        Pos2::new(line.min.x, line.center().y + TEXT_NUDGE_Y),
        Align2::LEFT_CENTER,
        text,
        FontId::new(INTRO_FONT, weight_family(400)),
        d.label,
    );
}

/// A red banner with `words` (`<Banner tone="error">`: 8 px radius, 10 px and 12 px of padding, 12.5 px text in the danger colour on its tint
/// with a border of 30 %); the text wraps in the box. Returns its height.
fn draw_error_banner(ui: &mut Ui, top_left: Pos2, width: f32, words: &str, d: &Design) -> f32 {
    // 1. The text wraps inside the padding and the 1 px border.
    let text_width = width - 2.0 - 2.0 * ERROR_PAD_X;
    let galley = ui.painter().layout(
        words.to_owned(),
        FontId::new(BANNER_FONT, weight_family(400)),
        d.danger,
        text_width,
    );
    // 2. The box is as high as its lines (17 px each at this size) with 10 px of padding and the border above and below.
    let lines = galley.rows.len().max(1) as f32;
    let height = 2.0 + 2.0 * ERROR_PAD_Y + lines * ERROR_LINE;
    let rect = Rect::from_min_size(top_left, Vec2::new(width, height));
    ui.painter()
        .rect_filled(rect, CornerRadius::same(8), d.danger_tint);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(209, 36, 47, 77)),
        egui::StrokeKind::Inside,
    );
    ui.painter().galley(
        Pos2::new(rect.min.x + 1.0 + ERROR_PAD_X, rect.min.y + 1.0 + ERROR_PAD_Y),
        galley,
        d.danger,
    );
    let node = ui.interact(rect, ui.id().with("settings-error"), Sense::hover());
    tag(ui.ctx(), &node, Some("settings-error"));
    name(ui.ctx(), &node, words);
    height
}

/// The "Git Extensions" page: what GitExt needs to work, one line each, and the startup checkbox.
fn draw_checklist(ui: &mut Ui, state: &mut SettingsDialogState, config: &ConfigView, o: Pos2, d: &Design) {
    let at = |x: f32, y: f32| Pos2::new(o.x + x, o.y + y);
    let rows = checklist_rows(config);
    // The list starts 4 px into the page and ends under the checkbox's 20 px line.
    let top = BANNER_Y + BANNER_HEIGHT + PAGE_GAP + 4.0;
    let bottom = CHECK_ROWS_Y + CHECK_ROW_HEIGHT * rows.len() as f32 + CHECK_LINE;
    let list = Rect::from_min_size(at(CHECKLIST_X, top), Vec2::new(CHECKLIST_WIDTH, bottom - top));
    let node = ui.interact(list, ui.id().with("checklist"), Sense::hover());
    tag(ui.ctx(), &node, Some("checklist"));
    name(ui.ctx(), &node, "Checklist");
    // 1. The sentence above the rows.
    ui.painter().text(
        at(
            CHECKLIST_X,
            CHECK_PARAGRAPH_Y + 11.0 + TEXT_NUDGE_Y + PARAGRAPH_DY,
        ),
        Align2::LEFT_CENTER,
        "The checklist below validates the basic settings needed for GitExt to work.",
        FontId::new(CHECK_PARAGRAPH_FONT, weight_family(400)),
        d.label,
    );
    // 2. A row: the mark, the label, and the detail against the right edge.
    for (index, row) in rows.iter().enumerate() {
        let rect = Rect::from_min_size(
            at(CHECKLIST_X, CHECK_ROWS_Y + index as f32 * CHECK_ROW_HEIGHT),
            Vec2::new(CHECKLIST_WIDTH, CHECK_ROW_HEIGHT),
        );
        let node = ui.interact(rect, ui.id().with(("check-row", row.id)), Sense::hover());
        tag(ui.ctx(), &node, Some(&format!("check-{}", row.id)));
        name(ui.ctx(), &node, &format!("{}: {}", row.label, row.detail));
        let mark = Rect::from_min_size(
            Pos2::new(rect.min.x, rect.center().y - CHECK_MARK / 2.0),
            Vec2::splat(CHECK_MARK),
        );
        let mark_node = ui.interact(mark, ui.id().with(("check-mark", row.id)), Sense::hover());
        tag(ui.ctx(), &mark_node, Some(&format!("check-{}-mark", row.id)));
        name(
            ui.ctx(),
            &mark_node,
            if row.pending {
                "Checking"
            } else if row.ok {
                "OK"
            } else {
                "Not OK"
            },
        );
        if row.pending {
            // As large as the toolkit's own: its size does not follow the mark's.
            let size = Vec2::splat(ui.style().spacing.interact_size.y);
            gx_ui_kit::repaint::spinner_at(ui, Rect::from_center_size(mark.center(), size));
        } else {
            paint_icon_at(
                ui,
                if row.ok { "checklist-ok" } else { "checklist-bad" },
                Pos2::new(mark.min.x, mark.center().y),
                CHECK_MARK,
                if row.ok { d.success } else { d.danger },
            );
        }
        ui.painter().text(
            Pos2::new(rect.min.x + CHECK_LABEL_X, rect.center().y + TEXT_NUDGE_Y),
            Align2::LEFT_CENTER,
            row.label,
            FontId::new(CHECK_FONT, weight_family(400)),
            d.label,
        );
        ui.painter().text(
            Pos2::new(rect.max.x, rect.center().y + TEXT_NUDGE_Y + DETAIL_DY),
            Align2::RIGHT_CENTER,
            &row.detail,
            FontId::new(CHECK_DETAIL_FONT, weight_family(400)),
            d.label_2,
        );
    }
    // 3. The checkbox under the rows.
    let startup = choice(
        ui,
        at(
            CHECKLIST_X,
            CHECK_ROWS_Y + CHECK_ROW_HEIGHT * rows.len() as f32 + 1.0,
        ),
        STARTUP_LABEL,
        state.check_at_startup,
        false,
        "settings-check-at-startup",
    );
    if startup.clicked() {
        state.check_at_startup = !state.check_at_startup;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_feature_settings::ConfigEntryView;

    fn rows(collapsed: &[&str], search: &str) -> Vec<(String, usize)> {
        let collapsed = collapsed.iter().map(|s| (*s).to_owned()).collect();
        page_rows(settings_pages(), &collapsed, search)
            .into_iter()
            .map(|r| (r.id, r.depth))
            .collect()
    }

    /// Picture `031`: the tree lists the pages in the registry's order, every page with pages under it unfolded, the Windows-only page
    /// left out: Git Extensions (General, Appearance (Colors), Revision links, Scripts, Hotkeys, Advanced (Confirmations, Browse
    /// repository window)) and Git (Config, Advanced).
    #[test]
    fn the_tree_lists_the_pages_unfolded() {
        let ids: Vec<(String, usize)> = rows(&[], "");
        let want = [
            ("gitext", 0),
            ("general", 1),
            ("appearance", 1),
            ("colors", 2),
            ("links", 1),
            ("scripts", 1),
            ("hotkeys", 1),
            ("advanced", 1),
            ("confirmations", 2),
            ("browse", 2),
            ("git", 0),
            ("gitconfig", 1),
            ("gitadvanced", 1),
        ];
        let want: Vec<(String, usize)> = want.iter().map(|(i, d)| ((*i).to_owned(), *d)).collect();
        assert_eq!(ids, want);
    }

    /// Spec (`collapsedIds`): a folded page hides everything under it and keeps its own row; the others stay.
    #[test]
    fn a_folded_page_hides_what_is_under_it() {
        let ids: Vec<String> = rows(&["appearance", "advanced"], "")
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert!(!ids.contains(&"colors".to_owned()) && !ids.contains(&"confirmations".to_owned()));
        assert!(ids.contains(&"appearance".to_owned()) && ids.contains(&"hotkeys".to_owned()));
        let all = page_rows(settings_pages(), &BTreeSet::from(["appearance".to_owned()]), "");
        let appearance = all.iter().find(|r| r.id == "appearance").unwrap();
        assert!(appearance.has_children && !appearance.expanded);
    }

    /// Spec (`buildTree`): a search keeps the pages that match and the pages above them, expands them all (even folded ones) and marks the
    /// matches; words must all be found.
    #[test]
    fn a_search_keeps_the_matches_and_their_path() {
        let found = page_rows(
            settings_pages(),
            &BTreeSet::from(["advanced".to_owned()]),
            "confirm",
        );
        let ids: Vec<&str> = found.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids.first(), Some(&"gitext"));
        assert!(ids.contains(&"advanced") && ids.contains(&"confirmations"));
        assert!(!ids.contains(&"hotkeys") && !ids.contains(&"git"));
        assert!(found.iter().any(|r| r.id == "confirmations" && r.matched));
        assert!(!rows(&[], "colors").is_empty());
        assert!(rows(&[], "zzzz no such setting").is_empty());
        // Capitals and extra blanks do not matter.
        assert_eq!(rows(&[], "  COLORS "), rows(&[], "colors"));
    }

    fn page(id: &str, kind: SettingsPageKind, parent: Option<&str>, groups: usize) -> SettingsPageDef {
        SettingsPageDef {
            id: id.to_owned(),
            title: id.to_owned(),
            kind,
            icon: None,
            parent: parent.map(str::to_owned),
            groups: (0..groups)
                .map(|_| gx_settings_model::SettingsGroupDef {
                    title: None,
                    settings: Vec::new(),
                })
                .collect(),
            intro: None,
            windows_only: false,
            instant_save: false,
            restart_note: None,
        }
    }

    /// Spec (`redirectToFirstChild`): an `app` page with no groups of its own only holds its sub-pages, so it opens the first one; a page
    /// with groups, a page of another kind and an unknown id stay as they are. (The registry has no such page today.)
    #[test]
    fn a_page_without_a_body_opens_its_first_sub_page() {
        use SettingsPageKind::{App, Git};
        let pages = [
            page("holder", App, None, 0),
            page("first", App, Some("holder"), 1),
            page("second", App, Some("holder"), 1),
            page("full", App, None, 1),
            page("git-holder", Git, None, 0),
            page("git-child", Git, Some("git-holder"), 1),
            page("lonely", App, None, 0),
        ];
        assert_eq!(redirect_to_first_child("holder", &pages), "first");
        assert_eq!(redirect_to_first_child("full", &pages), "full");
        assert_eq!(redirect_to_first_child("git-holder", &pages), "git-holder");
        assert_eq!(redirect_to_first_child("lonely", &pages), "lonely");
        assert_eq!(redirect_to_first_child("nope", &pages), "nope");
        // The registry's own pages all have a body or are not `app` pages, so none of them moves.
        for p in settings_pages() {
            assert_eq!(redirect_to_first_child(&p.id, settings_pages()), p.id, "{}", p.id);
        }
    }

    fn config(entries: &[(&str, &str)], version: Option<&str>) -> ConfigView {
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
            error: None,
            git_version: version.map(str::to_owned),
            revision: 1,
        }
    }

    /// Picture `031`: git found (`git version 2.43.0`), the user configured (`Demo Dev <dev@example.com>`), no merge or diff tool
    /// (`not set`), no editor (`not set (git will use its default)`).
    #[test]
    fn the_checklist_follows_the_config() {
        let rows = checklist_rows(&config(
            &[("user.name", "Demo Dev"), ("user.email", "dev@example.com")],
            Some("2.43.0"),
        ));
        let line = |id: &str| rows.iter().find(|r| r.id == id).unwrap().clone();
        assert!(line("git").ok && line("git").detail == "git version 2.43.0" && !line("git").pending);
        assert!(line("user").ok && line("user").detail == "Demo Dev <dev@example.com>");
        assert!(!line("merge").ok && line("merge").detail == "not set");
        assert!(!line("diff").ok && line("diff").detail == "not set");
        assert!(!line("editor").ok && line("editor").detail == "not set (git will use its default)");
        // Tools and an editor turn their lines green; the last value of a key wins (a repository over the global file).
        let set = checklist_rows(&config(
            &[
                ("merge.tool", "vimdiff"),
                ("diff.tool", "meld"),
                ("core.editor", "vim"),
                ("core.editor", "nano"),
                ("user.name", "A"),
            ],
            Some("2.43.0"),
        ));
        assert!(set.iter().find(|r| r.id == "merge").unwrap().ok);
        assert_eq!(set.iter().find(|r| r.id == "editor").unwrap().detail, "nano");
        // A name without an e-mail is not configured.
        assert!(!set.iter().find(|r| r.id == "user").unwrap().ok);
    }

    /// Spec: while the answer is pending the git line says "Checking…" and waits; an answer without a version says git was not found; an
    /// answer for another scope is no answer (the checklist reads the merged view only).
    #[test]
    fn the_checklist_waits_for_the_merged_answer() {
        let waiting = checklist_rows(&ConfigView::default());
        let git = &waiting[0];
        assert!(git.pending && !git.ok && git.detail == "Checking…");
        let other = checklist_rows(&ConfigView {
            scope: Some("global".to_owned()),
            entries: vec![ConfigEntryView {
                key: "merge.tool".to_owned(),
                value: "x".to_owned(),
                origin: None,
            }],
            ..ConfigView::default()
        });
        assert!(other[0].pending && !other[2].ok);
        let missing = checklist_rows(&config(&[], None));
        assert!(!missing[0].pending && !missing[0].ok && missing[0].detail == "git was not found");
    }

    /// Opening starts from the first page, unfolded and unsearched, and asks the core for the merged config of the open repository.
    #[test]
    fn opening_starts_on_the_first_page_and_asks_for_the_merged_config() {
        let mut state = SettingsDialogState {
            page: "hotkeys".to_owned(),
            search: "x".to_owned(),
            collapsed: BTreeSet::from(["advanced".to_owned()]),
            check_at_startup: false,
            ..SettingsDialogState::default()
        };
        let mut out = Vec::new();
        open_with(&mut state, None, Some("/work/demo"), 7, &mut out);
        assert!(state.open && state.page == "gitext" && state.search.is_empty());
        assert!(state.collapsed.is_empty() && state.check_at_startup);
        assert_eq!(out.len(), 1);
        assert_eq!(
            out[0],
            Intent::run(
                "settings.loadConfig",
                json!({ "scope": "effective", "repoPath": "/work/demo" })
            )
        );
        let mut without = Vec::new();
        open_with(&mut state, None, None, 7, &mut without);
        assert_eq!(
            without[0],
            Intent::run("settings.loadConfig", json!({ "scope": "effective" }))
        );
        // The dialog now waits for an answer newer than the config the core held (revision 7) when it asked.
        assert_eq!(state.asked, Some(7));
    }

    fn draft_with(key: &str, value: gx_settings_model::SettingValue) -> Draft {
        let mut draft = Draft::new(&gx_settings_model::default_app_settings());
        let def = gx_settings_model::get_all_setting_defs()
            .into_iter()
            .find(|d| d.key == key)
            .expect("setting");
        assert!(draft.set(def, value));
        draft
    }

    /// Spec (`save`, `ok`): OK with nothing changed just closes; Apply with nothing changed does nothing.
    #[test]
    fn a_clean_draft_writes_nothing() {
        let mut clean = Draft::new(&gx_settings_model::default_app_settings());
        assert_eq!(save_step(&mut clean, Saving::Ok), SaveStep::Close);
        assert_eq!(save_step(&mut clean, Saving::Apply), SaveStep::Nothing);
    }

    /// Spec: a changed draft sends what changed, for OK and for Apply alike.
    #[test]
    fn a_changed_draft_sends_its_patch() {
        let mut draft = draft_with(
            "confirmations.amend",
            gx_settings_model::SettingValue::Bool(false),
        );
        let step = save_step(&mut draft, Saving::Apply);
        let SaveStep::Write(patch) = step else {
            panic!("expected a write, got {step:?}");
        };
        assert_eq!(patch["confirmations"]["amend"], json!(false));
        assert!(draft.is_dirty(), "the draft is clean only once the core holds it");
    }

    /// Spec: a box ticked and unticked again leaves Apply on, but there is nothing to send, so OK closes at once.
    #[test]
    fn changes_that_cancelled_out_send_nothing() {
        // 1. A typed section goes back to exactly what was saved (Amend is on by default).
        let mut draft = draft_with(
            "confirmations.amend",
            gx_settings_model::SettingValue::Bool(false),
        );
        let def = gx_settings_model::get_all_setting_defs()
            .into_iter()
            .find(|d| d.key == "confirmations.amend")
            .expect("setting");
        draft.set(def, gx_settings_model::SettingValue::Bool(true));
        assert!(draft.is_dirty());
        assert_eq!(save_step(&mut draft, Saving::Ok), SaveStep::Close);
        assert!(!draft.is_dirty());
    }

    /// Spec (`save` throws, the banner says "Failed to save all settings"): the core holding the draft is the write taken; a disk error
    /// counts only once the core holds it, because taking a value clears the previous error.
    #[test]
    fn a_write_is_settled_by_what_the_core_holds() {
        let draft = draft_with(
            "browse.terminalApp",
            gx_settings_model::SettingValue::Text("iTerm".into()),
        );
        let before = gx_settings_model::default_app_settings();
        let mut after = Draft::new(&before);
        let def = gx_settings_model::get_all_setting_defs()
            .into_iter()
            .find(|d| d.key == "browse.terminalApp")
            .expect("setting");
        after.set(def, gx_settings_model::SettingValue::Text("iTerm".into()));
        let held = gx_settings_model::decode_app_settings(Some(&gx_settings_model::encode_app_settings(
            &gx_settings_model::decode_app_settings(Some(r#"{"values":{"browse.terminalApp":"iTerm"}}"#))
                .unwrap(),
        )))
        .unwrap();
        // 1. The core does not hold it yet: an old error is not this write's.
        assert_eq!(settle_save(&draft, &before, Some("old")), Settled::Waiting);
        assert_eq!(settle_save(&draft, &before, None), Settled::Waiting);
        // 2. The core holds it: written, or written in memory but not on disk.
        assert_eq!(settle_save(&draft, &held, None), Settled::Written);
        assert_eq!(
            settle_save(&draft, &held, Some("disk full")),
            Settled::Failed("disk full".to_owned())
        );
    }

    /// Opening copies what the core holds into a clean draft, so Apply starts off.
    #[test]
    fn opening_makes_a_clean_draft_of_the_stored_settings() {
        let stored =
            gx_settings_model::decode_app_settings(Some(r#"{"confirmations":{"amend":false}}"#)).unwrap();
        let mut state = SettingsDialogState::default();
        let mut out = Vec::new();
        open_with(&mut state, Some(&stored), None, 0, &mut out);
        let draft = state.draft.expect("a draft");
        assert!(!draft.is_dirty());
        assert!(draft.matches(&stored));
        assert!(state.saving.is_none() && state.error.is_none());
    }

    fn change(key: &str, value: &str, scope: GitScope) -> (String, String, String, GitScope) {
        (format!("git:{key}"), key.to_owned(), value.to_owned(), scope)
    }

    fn queue_of(changes: &[(String, String, String, GitScope)]) -> VecDeque<GitBatch> {
        let mut draft = GitDraft::default();
        for (key, git_key, value, scope) in changes {
            draft.set(key, git_key, value.clone(), *scope);
        }
        draft.batches().into()
    }

    /// Spec (`save`): the edits are written one after another; a newer config request replaces an older one still running, so a batch goes
    /// out only when the core has answered the one before. A batch that was sent is waited for, then looked at.
    #[test]
    fn the_batches_go_out_one_at_a_time_each_after_the_answer_to_the_one_before() {
        let mut queue = queue_of(&[
            change("user.name", "a", GitScope::Local),
            change("user.email", "b", GitScope::Global),
        ]);
        let mut in_flight = false;
        // 1. The first goes out at once.
        let GitStep::Send(first) = git_step(&mut queue, &mut in_flight, true, None, true) else {
            panic!("a batch is sent");
        };
        assert_eq!(first.scope, GitScope::Local);
        assert!(in_flight);
        // 2. Until the core answers, nothing else is sent.
        assert_eq!(
            git_step(&mut queue, &mut in_flight, false, None, true),
            GitStep::Waiting
        );
        assert!(in_flight);
        // 3. The answer arrived without an error: the next one goes out.
        let GitStep::Send(second) = git_step(&mut queue, &mut in_flight, true, None, true) else {
            panic!("the second batch is sent");
        };
        assert_eq!(second.scope, GitScope::Global);
        // 4. After the last answer the save is done.
        assert_eq!(
            git_step(&mut queue, &mut in_flight, true, None, true),
            GitStep::Done
        );
        assert!(!in_flight);
    }

    /// Spec (`throw new Error(...)` ends the loop): the first refusal stops the save and nothing after it is sent.
    #[test]
    fn the_first_refusal_stops_the_save() {
        let mut queue = queue_of(&[
            change("user.name", "a", GitScope::Local),
            change("user.email", "b", GitScope::Global),
        ]);
        let mut in_flight = false;
        assert!(matches!(
            git_step(&mut queue, &mut in_flight, true, None, true),
            GitStep::Send(_)
        ));
        assert_eq!(
            git_step(&mut queue, &mut in_flight, true, Some("git:user.name: no"), true),
            GitStep::Failed("git:user.name: no".to_owned())
        );
    }

    /// With no repository open the repository's own file cannot be written: the save fails and says which key it was.
    #[test]
    fn a_local_batch_without_a_repository_fails_before_anything_is_sent() {
        let mut queue = queue_of(&[change("user.name", "a", GitScope::Local)]);
        let mut in_flight = false;
        let step = git_step(&mut queue, &mut in_flight, true, None, false);
        assert!(
            matches!(&step, GitStep::Failed(words) if words.starts_with("git:user.name: ")),
            "{step:?}"
        );
        assert!(!in_flight);
        // The global file needs no repository.
        let mut global = queue_of(&[change("user.name", "a", GitScope::Global)]);
        assert!(matches!(
            git_step(&mut global, &mut in_flight, true, None, false),
            GitStep::Send(_)
        ));
    }

    /// Spec (`settings-source` in Chromium): the strip is 119.06 px high (a 16.88 label, 7, four rows of 17.55 with 4 between, 12 of padding
    /// and the 1 px rule).
    #[test]
    fn the_strip_is_as_high_as_chromium_makes_it() {
        assert!((strip_height() - 119.06).abs() < 0.05, "{}", strip_height());
    }

    /// The checklist wants the merged view; a git page wants the source chosen; the other pages want nothing from git.
    #[test]
    fn each_page_wants_its_own_source() {
        let mut state = SettingsDialogState::default();
        assert_eq!(wanted_source(&state), Some(GitScope::Effective));
        state.page = "gitconfig".to_owned();
        state.scope = GitScope::Global;
        assert_eq!(wanted_source(&state), Some(GitScope::Global));
        state.page = "gitadvanced".to_owned();
        state.scope = GitScope::Local;
        assert_eq!(wanted_source(&state), Some(GitScope::Local));
        for page in ["general", "appearance", "git", "hotkeys"] {
            state.page = page.to_owned();
            assert_eq!(wanted_source(&state), None, "{page}");
        }
    }

    fn view(scope: &str, revision: u64) -> ConfigView {
        ConfigView {
            scope: Some(scope.to_owned()),
            entries: Vec::new(),
            error: None,
            git_version: None,
            revision,
        }
    }

    /// Choosing a source the core does not hold asks for it once; the answer ends the wait; the one the core holds is not asked for again.
    #[test]
    fn a_source_the_core_does_not_hold_is_asked_for_once() {
        let mut state = SettingsDialogState {
            open: true,
            page: "gitconfig".to_owned(),
            scope: GitScope::Local,
            repo_path: Some("/work/demo".to_owned()),
            ..SettingsDialogState::default()
        };
        let mut out = Vec::new();
        ask_for_source(&mut state, &view("effective", 3), &mut out);
        assert_eq!(
            out,
            [Intent::run(
                "settings.loadConfig",
                json!({ "scope": "local", "repoPath": "/work/demo" })
            )]
        );
        assert_eq!(state.asked, Some(3));
        // 1. While the question is out nothing more is asked.
        ask_for_source(&mut state, &view("effective", 3), &mut out);
        assert_eq!(out.len(), 1);
        // 2. When the core holds the source there is nothing to ask.
        state.asked = None;
        ask_for_source(&mut state, &view("local", 4), &mut out);
        assert_eq!(out.len(), 1);
        // 3. A save that is writing asks nothing.
        state.saving = Some(Saving::Apply);
        ask_for_source(&mut state, &view("global", 5), &mut out);
        assert_eq!(out.len(), 1);
    }

    /// The repository's own file with no repository open is not asked for (the core would refuse), and the page shows it empty.
    #[test]
    fn the_local_source_without_a_repository_is_not_asked_for() {
        let mut state = SettingsDialogState {
            open: true,
            page: "gitconfig".to_owned(),
            scope: GitScope::Local,
            ..SettingsDialogState::default()
        };
        let mut out = Vec::new();
        ask_for_source(&mut state, &view("effective", 1), &mut out);
        assert!(out.is_empty() && state.asked.is_none());
    }

    /// Spec (`isDirty = draft !== saved || Object.keys(gitDraft).length > 0`): an edit of git config alone starts a save, and OK with
    /// nothing at all just closes.
    #[test]
    fn git_edits_alone_start_a_save_and_nothing_at_all_just_closes() {
        let mut state = SettingsDialogState {
            open: true,
            page: "gitconfig".to_owned(),
            scope: GitScope::Global,
            draft: Some(Draft::new(&gx_settings_model::default_app_settings())),
            ..SettingsDialogState::default()
        };
        let mut out = Vec::new();
        // 1. Nothing edited: Apply does nothing, OK closes.
        begin_save(&mut state, Saving::Apply, &mut out);
        assert!(state.open && state.saving.is_none() && out.is_empty());
        begin_save(&mut state, Saving::Ok, &mut out);
        assert!(!state.open);
        // 2. A git edit: the save begins in the git stage, with nothing sent yet (the next frame sends the batch).
        state.open = true;
        state
            .git
            .set("git:user.name", "user.name", "Dev".into(), GitScope::Global);
        begin_save(&mut state, Saving::Apply, &mut out);
        assert_eq!(state.saving, Some(Saving::Apply));
        assert!(out.is_empty() && state.git_queue.len() == 1 && !state.app_pending);
        // 3. A second press while it writes does nothing.
        begin_save(&mut state, Saving::Ok, &mut out);
        assert!(state.open && out.is_empty());
    }

    /// The app's answer to a Browse: the file waits for the page to draw it into the setting that asked; a cancelled picker changes
    /// nothing, and an answer nobody asked for is ignored.
    #[test]
    fn a_picked_file_is_kept_for_the_setting_that_asked_and_a_cancel_changes_nothing() {
        let ask = settings_pages::BrowseAsk {
            key: "git:core.editor".into(),
            tool: None,
        };
        let mut state = SettingsDialogState::default();
        state.pages.asking = Some(ask.clone());
        deliver_file(&mut state, Some("/usr/bin/vi".into()));
        assert_eq!(state.pages.picked, Some((ask.clone(), "/usr/bin/vi".to_owned())));
        assert_eq!(state.pages.asking, None);
        // A cancelled picker forgets the question and keeps nothing.
        let mut state = SettingsDialogState::default();
        state.pages.asking = Some(ask);
        deliver_file(&mut state, None);
        assert_eq!((state.pages.picked, state.pages.asking), (None, None));
        // An answer with no question is dropped.
        let mut state = SettingsDialogState::default();
        deliver_file(&mut state, Some("/x".into()));
        assert_eq!(state.pages.picked, None);
    }

    /// A save that fails says so, keeps the dialog and the edits, and ends the saving.
    #[test]
    fn a_failed_save_keeps_the_edits_and_the_dialog() {
        let mut state = SettingsDialogState {
            open: true,
            saving: Some(Saving::Ok),
            git_queue: queue_of(&[change("user.name", "a", GitScope::Global)]),
            ..SettingsDialogState::default()
        };
        state
            .git
            .set("git:user.name", "user.name", "a".into(), GitScope::Global);
        fail_save(&mut state, "git:user.name: error: could not lock config file");
        assert!(state.open && state.saving.is_none() && state.git_queue.is_empty());
        assert!(!state.git.is_empty());
        assert_eq!(
            state.error.as_deref(),
            Some("Failed to save all settings: git:user.name: error: could not lock config file")
        );
    }
}
