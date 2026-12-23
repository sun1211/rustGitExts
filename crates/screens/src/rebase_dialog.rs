//! The Rebase dialog (spec: `dialogs/rebase-dialogs.tsx` `RebaseDialog`, `renderRebaseOptions`, `renderTodoStatus`, `renderSubject`,
//! `dialogs/pickers.tsx` `BranchSelector`, `dialogs/dialog-kit.tsx` `OperationDialog`, `styles.css` / `mac.css` `.push-grid`,
//! `.push-options`, `.rebase-todo`, `.rebase-move`, `skins/mac.css` `.ui-form-row`, `.ui-button`, `.ui-select`): a resizable 860 x 620
//! panel "Rebase" with the branch the current one is rebased onto, "Show options" (preserve merges, autosquash, auto stash, ignore date,
//! update dependent refs), the switch "Interactive rebase" and the table of the commits that will be re-applied, in which each commit has
//! an action (pick, reword, edit, squash, fixup, drop), a message box when it is reworded, and the arrows that move it. "Rebase" closes the
//! dialog at once and runs `history.rebase` in the process window, which stays up with git's output (`showOutput: true`); a rebase that
//! stops on conflicts leaves the banner (P7-01c) behind that window.
//!
//! Not built: the skeleton rows while the commits load (the table is blank meanwhile), "Retry" on the error that the commits could not
//! be listed, the window's resize corner (the panel is a fixed 860 x 620), the title icon is the Pull menu's rebase glyph (the same
//! drawing as the original's `Rebase`).

use egui::{Align2, Context, CornerRadius, FontFamily, FontId, Pos2, Rect, Stroke, Ui, Vec2};
use gx_feature_revisions::RevisionsState;
use gx_feature_settings::SettingsState;
use gx_kernel::{ReadView, SessionId};
use gx_repo_model::rebase_todo::{validate_rebase_todo, RebaseAction, RebaseTodoEntry};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice_enabled, select_box, text_area, CHOICE_SIZE, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{native_button_at, NativeButton, Tone, TEXT_NUDGE_Y};
use gx_ui_kit::widgets::panel::{show_panel, PanelSpec};
use gx_ui_kit::widgets::popover_menu::{self, Entry, Lead, Row};
use gx_ui_kit::widgets::sheet::{hold_keys, FooterButton};
use serde_json::{json, Value};

use crate::branch_dialogs::{lookup_answer, Card, Lookup};
use crate::checkout_dialog::{Selector, Source};
use crate::merge_dialog::{facts, Facts};
use crate::operation_dialog::{error_box, error_height, CHOICE_ROW};
use crate::process_sheet::{self, SheetState};
use crate::Intent;

/// The actions of the select, in the original's order (`ACTION_OPTIONS`).
pub const ACTIONS: [RebaseAction; 6] = [
    RebaseAction::Pick,
    RebaseAction::Reword,
    RebaseAction::Edit,
    RebaseAction::Squash,
    RebaseAction::Fixup,
    RebaseAction::Drop,
];

/// The switches of the dialog (the original's `useState`s).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Form {
    pub interactive: bool,
    pub auto_squash: bool,
    pub auto_stash: bool,
    pub preserve_merges: bool,
    pub ignore_date: bool,
    pub update_refs: bool,
    /// "Show options": whether the panel of five switches shows.
    pub show_options: bool,
}

/// The label of the button that shows and hides the options.
pub fn options_label(shown: bool) -> &'static str {
    if shown {
        "Hide options"
    } else {
        "Show options"
    }
}

/// ` (n)` after "Commits to re-apply", nothing for none (`countSuffix`).
pub fn count_suffix(count: usize) -> String {
    // 1. No commits: nothing follows the heading.
    if count == 0 {
        return String::new();
    }
    format!(" ({count})")
}

/// Whether Rebase can be pressed: a branch typed that git cannot read as an option or as several lines (core refuses those without
/// starting git, and the shell shows nothing of a refusal), and the commit list not still being read.
pub fn can_rebase(onto: &str, pending: bool) -> bool {
    // 1. The list is still being read, or nothing is typed.
    if pending || onto.trim().is_empty() {
        return false;
    }
    // 2. A name that starts with a dash is an option to git, and a line break would start another line: core refuses both.
    !onto.starts_with('-') && !onto.contains(['\n', '\r', '\0'])
}

/// `isTodoPending`: the typed revision is being resolved, the commits are being listed, or (for an interactive rebase) they could not be
/// listed, so the todo would be incomplete.
pub fn is_pending(resolving: bool, listing: bool, interactive: bool, list_failed: bool) -> bool {
    resolving || listing || (interactive && list_failed)
}

/// `todoError`: what `validateRebaseTodo` says about the arranged list, only while the rebase is interactive.
pub fn todo_error(interactive: bool, entries: &[RebaseTodoEntry]) -> Option<String> {
    if interactive {
        validate_rebase_todo(entries)
    } else {
        None
    }
}

/// What pressing Rebase (or Enter) does (`submit`).
#[derive(Clone, Debug, PartialEq)]
pub enum Submit {
    /// Nothing: the commit list is not ready.
    Wait,
    /// A sentence in the red box.
    Refuse(String),
    /// Close the dialog and run this operation.
    Send { label: String, params: Value },
}

/// The label of the operation (`Rebase onto ${onto}`: the text as typed).
pub fn run_label(onto: &str) -> String {
    format!("Rebase onto {onto}")
}

/// The parameters of `history.rebase` for what was typed (`desktopServices.rebase(options, todo)`).
pub fn rebase_params(onto: &str, form: &Form, entries: &[RebaseTodoEntry]) -> Value {
    // 1. The six values the original always sends.
    let mut params = json!({
        "branchName": onto.trim(),
        "interactive": form.interactive,
        "autoSquash": form.auto_squash,
        "autoStash": form.auto_stash,
        "preserveMerges": form.preserve_merges,
        "ignoreDate": form.ignore_date,
        "updateRefs": form.update_refs,
    });
    // 2. The arranged list goes along only for an interactive rebase (core writes it for git's sequence editor).
    if form.interactive {
        params["todo"] = json!(entries);
    }
    params
}

/// `submit`: wait while the list is pending, refuse an empty branch and an invalid todo, else send.
pub fn submit(onto: &str, form: &Form, entries: &[RebaseTodoEntry], pending: bool) -> Submit {
    // 1. The commit list is not ready yet: nothing happens (a second Enter must not start a second rebase either).
    if pending {
        return Submit::Wait;
    }
    // 2. Enter reaches here with the button off.
    if onto.trim().is_empty() {
        return Submit::Refuse("Choose the branch to rebase onto.".to_owned());
    }
    // 3. A list git would refuse.
    if let Some(problem) = todo_error(form.interactive, entries) {
        return Submit::Refuse(problem);
    }
    Submit::Send {
        label: run_label(onto),
        params: rebase_params(onto, form, entries),
    }
}

/// `move`: the entry at `index` goes `delta` places on; one that would leave the list stays.
pub fn move_entry(entries: &mut [RebaseTodoEntry], index: usize, delta: isize) {
    // 1. Where it would land; off either end the entry stays.
    let Some(target) = index.checked_add_signed(delta) else {
        return;
    };
    if target >= entries.len() || index >= entries.len() {
        return;
    }
    entries.swap(index, target);
}

/// The three switches git's `rebase.*` configuration sets: autosquash, autostash and update-refs. Each is on only when the last entry
/// that sets it says `true` (like git; the Settings checkboxes mean the same).
pub fn configured(entries: &[(String, String)]) -> (bool, bool, bool) {
    // `[...entries].reverse().find(key)`: the last entry that sets the key.
    let read = |key: &str| {
        entries
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .is_some_and(|(_, v)| v == "true")
    };
    (
        read("rebase.autosquash"),
        read("rebase.autostash"),
        read("rebase.updaterefs"),
    )
}

// ---------------------------------------------------------------------------------------------------------------
// geometry: the CSS arithmetic of the panel's body (a flow of blocks from the content's top-left corner)
// ---------------------------------------------------------------------------------------------------------------

/// `<OperationDialog width={860} height={620} resizable>`.
const WIDTH: f32 = 860.0;
const HEIGHT: f32 = 620.0;
/// The dialog's 13 px text on the page's 1.35 line height.
const FONT: f32 = 13.0;
const LINE: f32 = 17.55;
/// `p { margin: 4px 0 }` and `.ui-form-row { margin: 3px 0 }`: adjoining margins collapse to the larger.
const P_MARGIN: f32 = 4.0;
const ROW_MARGIN: f32 = 3.0;
/// `.ui-button`: 32 px high, 14 px / 500, 14 px of padding; the flat variant has no frame until hovered.
const BUTTON: f32 = 32.0;
/// `.push-options` on the mac skin: `gap: 6px; padding: 6px 0 4px 4px` around five check boxes.
const OPTIONS_GAP: f32 = 6.0;
const OPTIONS_PAD_TOP: f32 = 6.0;
const OPTIONS_PAD_BOTTOM: f32 = 4.0;
const OPTIONS_PAD_LEFT: f32 = 4.0;
const OPTIONS: usize = 5;
/// `.rebase-todo { margin-top: 4px }`.
const TABLE_MARGIN: f32 = 4.0;
/// `.push-grid th, td { padding: 4px 8px; border-bottom: 1px }`; headers 11 px, cells 12.5 px, both on the 1.35 line height.
const CELL_PAD_X: f32 = 8.0;
const CELL_PAD_Y: f32 = 4.0;
const RULE: f32 = 1.0;
const TH_FONT: f32 = 11.0;
const TH_LINE: f32 = 14.85;
const TD_FONT: f32 = 12.5;
/// `rows={3}` of a `.ui-textarea` (13 px on a 1.4 line height, 5 px of padding above and below, a 1 px border).
const TEXTAREA: f32 = 3.0 * 18.2 + 2.0 * 5.0 + 2.0;
/// `.rebase-todo select { min-width: 90px }` and `.rebase-move .ui-button { min-width: 22px; padding: 0 4px }` 2 px apart.
const SELECT_MIN: f32 = 90.0;
const MOVE_WIDTH: f32 = 22.0;
const MOVE_GAP: f32 = 2.0;
/// `.ui-form-row`: `minmax(90px, 32%) minmax(0, 1fr)` with a 10 px gap.
const LABEL_FRACTION: f32 = 0.32;
const LABEL_MIN: f32 = 90.0;
const LABEL_GAP: f32 = 10.0;
/// `.ui-select`: 8 px of padding, 26 px for the chevron, a 1 px border each side.
const SELECT_EXTRA: f32 = 8.0 + 26.0 + 2.0;

/// Where each block starts, from the top of the body's content.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// "Rebase current branch on top of another branch".
    pub intro: f32,
    /// The rows "Current branch" and "Rebase on".
    pub current_row: f32,
    pub onto_row: f32,
    pub onto_height: f32,
    /// The "Show options" button, and the panel under it when it shows.
    pub options_button: f32,
    pub options: Option<f32>,
    pub interactive: f32,
    pub heading: f32,
    /// The table's top.
    pub table: f32,
}

/// The blocks' positions for a selector `selector_height` high, with the options shown or not.
pub fn layout(show_options: bool, selector_height: f32) -> Layout {
    // 1. The first paragraph sits 4 px below the body's padding; its margin and the next row's collapse to 4 (the larger).
    let intro = P_MARGIN;
    let current_row = intro + LINE + P_MARGIN.max(ROW_MARGIN);
    // 2. Two form rows 3 px apart; the second is as high as its selector.
    let onto_row = current_row + LINE + ROW_MARGIN;
    let onto_height = LINE.max(selector_height);
    // 3. The button follows the second row's margin; it is a line box of its own, 32 px high.
    let options_button = onto_row + onto_height + ROW_MARGIN;
    let after_button = options_button + BUTTON;
    let (options, after_options) = if show_options {
        (Some(after_button), after_button + options_height())
    } else {
        (None, after_button)
    };
    // 4. A check box directly in the body has 3 px above and below; the muted paragraph's 4 px win under it; the table's 4 px merge with
    //    the paragraph's.
    let interactive = after_options + ROW_MARGIN;
    let heading = interactive + CHOICE_ROW + P_MARGIN.max(ROW_MARGIN);
    let table = heading + LINE + P_MARGIN.max(TABLE_MARGIN);
    Layout {
        intro,
        current_row,
        onto_row,
        onto_height,
        options_button,
        options,
        interactive,
        heading,
        table,
    }
}

/// The options panel's height: its padding around five check boxes 6 px apart.
pub fn options_height() -> f32 {
    OPTIONS_PAD_TOP + OPTIONS as f32 * CHOICE_ROW + (OPTIONS - 1) as f32 * OPTIONS_GAP + OPTIONS_PAD_BOTTOM
}

/// The label column's width and the field column's left edge, for a content `width` wide (`minmax(90px, 32%)`, then a 10 px gap).
pub fn form_columns(width: f32) -> (f32, f32) {
    let label = (width * LABEL_FRACTION).max(LABEL_MIN);
    (label, label + LABEL_GAP)
}

/// The four columns of the table, from their widest content (an auto-layout table: when it is wider than its content, the room is
/// shared in proportion to the content; when it is narrower, the subject wraps and takes what the others leave).
pub fn columns(width: f32, content: [f32; 4]) -> [f32; 4] {
    let wanted: [f32; 4] = content.map(|c| c + 2.0 * CELL_PAD_X);
    let total: f32 = wanted.iter().sum();
    // 1. Room to spare: every column grows by its share.
    if total <= width {
        let extra = width - total;
        return wanted.map(|w| w + extra * w / total);
    }
    // 2. Too narrow: the select, the id and the arrows keep their size, the subject gets the rest (at least its padding).
    let others = wanted[0] + wanted[1] + wanted[3];
    [
        wanted[0],
        wanted[1],
        (width - others).max(2.0 * CELL_PAD_X + 1.0),
        wanted[3],
    ]
}

/// A row's height: its tallest cell, the padding and the rule under it.
pub fn row_height(content: f32) -> f32 {
    content + 2.0 * CELL_PAD_Y + RULE
}

/// The header row's height (its rule included).
pub fn header_height() -> f32 {
    row_height(TH_LINE)
}

/// The table's height: the frame's two half pixels, the header and the rows.
pub fn table_height(rows: &[f32]) -> f32 {
    RULE + header_height() + rows.iter().sum::<f32>()
}

/// What a row looks like for its action (`.rebase-todo-row-drop`: half transparent and struck through).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowLook {
    pub dim: bool,
    pub strike: bool,
}

pub fn row_look(action: RebaseAction) -> RowLook {
    let dropped = action == RebaseAction::Drop;
    RowLook {
        dim: dropped,
        strike: dropped,
    }
}

/// Whether the subject cell holds a message box (`renderSubject`: only a reworded commit of an interactive rebase).
pub fn edits_message(interactive: bool, action: RebaseAction) -> bool {
    interactive && action == RebaseAction::Reword
}

// ---------------------------------------------------------------------------------------------------------------
// state
// ---------------------------------------------------------------------------------------------------------------

/// The dialog's fields and what it is waiting for.
#[derive(Clone, Debug)]
pub struct RebaseState {
    selector: Selector,
    form: Form,
    lookup: Lookup,
    /// The commit the list was last asked for, and the one `entries` were read from.
    asked: Option<String>,
    seeded: Option<String>,
    /// The editable copy of the list (`entries`), oldest first.
    entries: Vec<RebaseTodoEntry>,
    /// The configuration was asked for; and the person set one of the three switches it presets (it no longer follows it).
    config_asked: bool,
    touched: bool,
    /// The red box under the table (`operation.error`).
    error: Option<String>,
    /// The action list of this row is showing, and where each row's select was drawn last frame.
    listing: Option<usize>,
    anchors: Vec<Option<Rect>>,
    /// A message box had the keyboard last frame: Enter is a line break there, not OK.
    typing: bool,
}

impl RebaseState {
    /// The fields as the original starts them: local branches, `onto` typed, nothing switched on.
    pub fn new(onto: String) -> Self {
        Self {
            selector: Selector::new(Source::Local, onto),
            form: Form::default(),
            lookup: Lookup::default(),
            asked: None,
            seeded: None,
            entries: Vec::new(),
            config_asked: false,
            touched: false,
            error: None,
            listing: None,
            anchors: Vec::new(),
            typing: false,
        }
    }
}

const DIALOG_ID: &str = "rebase-dialog";

/// What the repository has said about the commits to re-apply, for the commit the typed branch names.
struct Todo {
    /// The typed text is still being resolved to a commit.
    resolving: bool,
    /// The commits are being read.
    loading: bool,
    /// Why they could not be read.
    failed: Option<String>,
}

/// One frame of the dialog's data: the configuration, the typed branch's commit, the commits to re-apply.
fn advance(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    st: &mut RebaseState,
    out: &mut Vec<Intent>,
) -> Todo {
    // 1. git's merged configuration presets autosquash, autostash and update-refs until the person sets one of them.
    if !st.config_asked {
        st.config_asked = true;
        let mut params = json!({ "scope": "effective" });
        if let Some(path) = gx_feature_workspace::current_path(view) {
            params["repoPath"] = json!(path);
        }
        out.push(Intent::run("settings.loadConfig", params));
    }
    if !st.touched {
        let config = view
            .slice::<SettingsState>()
            .map(SettingsState::config)
            .filter(|c| c.scope.as_deref() == Some("effective") && c.error.is_none());
        if let Some(config) = config {
            let pairs: Vec<(String, String)> = config
                .entries
                .iter()
                .map(|e| (e.key.clone(), e.value.clone()))
                .collect();
            (st.form.auto_squash, st.form.auto_stash, st.form.update_refs) = configured(&pairs);
        }
    }
    // 2. The typed text is resolved to a commit 150 ms after the last key.
    let onto = st.selector.branch.clone();
    st.lookup.step(ctx, session, &onto, out);
    let (card, id) = lookup_answer(view, session, &onto);
    let resolving = matches!(card, Card::Empty("Resolving…"));
    let Some(id) = id else {
        // 3. No commit: no list (the original's query is disabled).
        st.asked = None;
        st.seeded = None;
        st.entries.clear();
        return Todo {
            resolving,
            loading: false,
            failed: None,
        };
    };
    // 4. A list asked for earlier in this dialog is read when it has come; the answer of an earlier dialog was dropped when this one
    //    asked, so what is read here is fresh. The first frame for a commit only asks.
    let revisions = view.session::<RevisionsState>(session);
    let answer = if st.asked.as_deref() == Some(id.as_str()) {
        revisions
            .and_then(RevisionsState::ranged)
            .filter(|a| a.onto == id)
    } else {
        None
    };
    if st.asked.as_deref() != Some(id.as_str()) {
        st.asked = Some(id.clone());
        st.seeded = None;
        st.entries.clear();
        out.push(Intent::Run {
            id: "revisions.range".to_owned(),
            params: json!({ "onto": id }),
            repo: Some(session.0),
        });
    }
    let Some(answer) = answer else {
        return Todo {
            resolving,
            loading: true,
            failed: None,
        };
    };
    // 5. The loaded list seeds the editable copy once per commit; what the person arranges after that is theirs.
    if st.seeded.as_deref() != Some(id.as_str()) {
        st.seeded = Some(id);
        st.entries = answer
            .entries
            .iter()
            .map(|e| RebaseTodoEntry {
                action: RebaseAction::Pick,
                object_id: e.object_id.clone(),
                subject: e.subject.clone(),
                message: Some(e.message.clone()),
            })
            .collect();
    }
    Todo {
        resolving,
        loading: false,
        failed: answer.error.clone(),
    }
}

/// Draws the dialog (if open) and sends what it was asked to do.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<RebaseState>,
    sheet: &mut SheetState,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    let todo = advance(ctx, view, session, &mut st, out);
    let pending = is_pending(
        todo.resolving,
        todo.loading,
        st.form.interactive,
        todo.failed.is_some(),
    );
    let facts = facts(view, session);
    // 1. The lists under the name box and the action select, drawn first so that they take Escape before the dialog does.
    st.selector.show_suggestions(ctx, &facts.local, &facts.remote);
    show_action_list(ctx, &mut st);
    // 2. The panel. Enter is a line break while a message box has the keyboard.
    hold_keys(ctx, DIALOG_ID, st.typing);
    let can = can_rebase(&st.selector.branch, pending);
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Rebase",
            test_id: "dialog-ok",
            primary: true,
            enabled: can,
        },
    ];
    let spec = PanelSpec {
        test_id: DIALOG_ID,
        title: "Rebase",
        icon: "pull-rebase",
        width: WIDTH,
        height: HEIGHT,
        buttons: &buttons,
        keys: true,
        plain_body: false,
        footer_strip: None,
        over_dialog: false,
        covered: false,
    };
    let mut typing = false;
    let outcome = show_panel(ctx, &spec, |ui| {
        draw_body(ui, &mut st, &facts, &todo, &mut typing)
    });
    st.typing = typing;
    // 3. Cancel, Escape and the close control close it (Escape also reaches a message box that has the keyboard).
    let escape = outcome.escape || (st.typing && ctx.input(|i| i.key_pressed(egui::Key::Escape)));
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || escape || outcome.close {
        return;
    }
    // 4. Rebase and Enter: the sheet closes at once and the operation runs in the process window with git's output.
    if pressed == Some("dialog-ok") || outcome.enter {
        match submit(&st.selector.branch, &st.form, &st.entries, pending) {
            Submit::Wait => {}
            Submit::Refuse(words) => st.error = Some(words),
            Submit::Send { label, params } => {
                if can {
                    process_sheet::begin(sheet, view, session, &label);
                    out.push(Intent::Run {
                        id: "history.rebase".to_owned(),
                        params,
                        repo: Some(session.0),
                    });
                    return;
                }
            }
        }
    }
    *slot = Some(st);
}

/// The list of the row whose select was pressed: the six actions, the chosen one checked.
fn show_action_list(ctx: &Context, st: &mut RebaseState) {
    let Some(row) = st.listing else {
        return;
    };
    let (Some(Some(anchor)), Some(current)) = (
        st.anchors.get(row).copied(),
        st.entries.get(row).map(|e| e.action),
    ) else {
        st.listing = None;
        return;
    };
    let rows: Vec<Entry> = ACTIONS
        .iter()
        .map(|action| {
            Entry::Row(Row {
                id: action.word().to_owned(),
                test_id: "rebase-action-option".to_owned(),
                label: action.word().to_owned(),
                lead: Lead::Check(*action == current),
                shortcut: None,
                enabled: true,
                tooltip: None,
            })
        })
        .collect();
    let width = anchor.width().max(crate::commit_dialog::menu_width(ctx, &rows));
    let outcome = popover_menu::show_ordered(
        ctx,
        "rebase-action-list",
        anchor,
        width,
        &rows,
        &mut [],
        false,
        egui::Order::Debug,
    );
    if let Some(chosen) = outcome.chosen {
        if let Some(action) = ACTIONS.iter().find(|a| a.word() == chosen) {
            st.entries[row].action = *action;
        }
        st.listing = None;
    } else if outcome.close {
        st.listing = None;
    }
}

// ---------------------------------------------------------------------------------------------------------------
// drawing
// ---------------------------------------------------------------------------------------------------------------

/// The width of `text` in the font given, on one line.
pub(crate) fn width_of(ui: &Ui, text: &str, font: FontId, extra_spacing: f32) -> f32 {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat {
            font_id: font,
            extra_letter_spacing: extra_spacing,
            ..egui::TextFormat::default()
        },
    );
    job.wrap.max_width = f32::INFINITY;
    ui.painter().layout_job(job).size().x
}

/// A cell's subject, laid out to wrap at `width`.
fn subject_galley(ui: &Ui, text: &str, width: f32, colour: egui::Color32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat {
            font_id: FontId::new(TD_FONT, weight_family(400)),
            color: colour,
            line_height: Some(TD_FONT * 1.35),
            ..egui::TextFormat::default()
        },
    );
    job.wrap.max_width = width.max(1.0);
    ui.painter().layout_job(job)
}

/// The text of a 13 px line whose box starts at `at`, centred in `height`.
fn text_line(ui: &Ui, at: Pos2, height: f32, text: &str, weight: u16, colour: egui::Color32, align: Align2) {
    ui.painter().text(
        Pos2::new(at.x, at.y + height / 2.0 + TEXT_NUDGE_Y),
        align,
        text,
        FontId::new(FONT, weight_family(weight)),
        colour,
    );
}

/// What the table needs of the commits before it is drawn: its columns and each row's height.
struct TableFit {
    columns: [f32; 4],
    rows: Vec<f32>,
}

fn fit_table(ui: &Ui, st: &RebaseState, width: f32) -> TableFit {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let inner = width - 2.0 * RULE;
    // 1. Each column's widest content: the headers (small capitals with their spacing), the select, the id, the subject, the arrows.
    let header = |text: &str| {
        width_of(
            ui,
            &text.to_uppercase(),
            FontId::new(TH_FONT, weight_family(600)),
            0.3,
        )
    };
    let mono = FontId::new(TD_FONT, FontFamily::Monospace);
    // The select is as wide as its widest action and its padding, but not under 90 px.
    let select = ACTIONS
        .iter()
        .map(|a| width_of(ui, a.word(), FontId::new(FONT, weight_family(400)), 0.0))
        .fold(0.0_f32, f32::max)
        + SELECT_EXTRA;
    let mut widest = [
        header("Action").max(select.max(SELECT_MIN)),
        header("Commit"),
        header("Subject"),
        2.0 * MOVE_WIDTH + MOVE_GAP,
    ];
    for entry in &st.entries {
        widest[1] = widest[1].max(width_of(ui, &short_id(&entry.object_id), mono.clone(), 0.0));
        widest[2] = widest[2].max(width_of(
            ui,
            &entry.subject,
            FontId::new(TD_FONT, weight_family(400)),
            0.0,
        ));
    }
    let columns = columns(inner, widest);
    // 2. Each row is as high as its tallest cell: the select, the arrows, the wrapped subject or the message box.
    let rows = st
        .entries
        .iter()
        .map(|entry| {
            let subject = if edits_message(st.form.interactive, entry.action) {
                TEXTAREA
            } else {
                subject_galley(ui, &entry.subject, columns[2] - 2.0 * CELL_PAD_X, d.label)
                    .size()
                    .y
            };
            row_height(subject.max(FIELD_HEIGHT).max(BUTTON))
        })
        .collect();
    TableFit { columns, rows }
}

/// What a row says: its action, its short id and its subject (the name of the row's node).
pub fn row_name(entry: &RebaseTodoEntry) -> String {
    format!(
        "{} {} {}",
        entry.action.word(),
        short_id(&entry.object_id),
        entry.subject
    )
}

/// The short id (`shortId`: seven characters).
fn short_id(id: &str) -> String {
    id.chars().take(7).collect()
}

/// The body: the paragraph, the two rows, the options, the switch, the heading, the table and the red boxes.
fn draw_body(ui: &mut Ui, st: &mut RebaseState, facts: &Facts, todo: &Todo, typing: &mut bool) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let width = ui.available_width();
    let origin = ui.cursor().min;
    let at = |x: f32, y: f32| Pos2::new(origin.x + x, origin.y + y);
    let l = layout(st.form.show_options, Selector::HEIGHT);
    let fit = fit_table(ui, st, width);
    let table_h = table_height(&fit.rows);
    // 1. The red boxes under the table: the list's own problem, the failure to read it, and what pressing Rebase refused.
    let list_error = crate::rebase_dialog::todo_error(st.form.interactive, &st.entries);
    let read_error = todo
        .failed
        .as_ref()
        .map(|e| format!("Could not list the commits to re-apply: {e}"));
    let boxes: Vec<String> = [read_error, list_error, st.error.clone()]
        .into_iter()
        .flatten()
        .collect();
    let boxes_h: f32 = boxes
        .iter()
        .map(|m| error_height(ui, width, Some(m.as_str())))
        .sum();
    // The body's content is as tall as everything down to the last box (the scroll area measures what is allocated).
    ui.allocate_space(Vec2::new(width, l.table + table_h + boxes_h));
    // 2. The paragraph and the two rows.
    text_line(
        ui,
        at(0.0, l.intro),
        LINE,
        "Rebase current branch on top of another branch",
        400,
        d.label,
        Align2::LEFT_CENTER,
    );
    let (label_w, field_x) = form_columns(width);
    let field_w = width - field_x;
    text_line(
        ui,
        at(label_w, l.current_row),
        LINE,
        "Current branch",
        400,
        d.label,
        Align2::RIGHT_CENTER,
    );
    text_line(
        ui,
        at(field_x, l.current_row),
        LINE,
        &facts.current,
        600,
        d.label,
        Align2::LEFT_CENTER,
    );
    let current_node = ui.interact(
        Rect::from_min_size(at(field_x, l.current_row), Vec2::new(field_w, LINE)),
        ui.id().with("rebase-current"),
        egui::Sense::hover(),
    );
    tag(ui.ctx(), &current_node, Some("rebase-current"));
    name(ui.ctx(), &current_node, &facts.current);
    text_line(
        ui,
        at(label_w, l.onto_row),
        l.onto_height,
        "Rebase on",
        400,
        d.label,
        Align2::RIGHT_CENTER,
    );
    let selector_top = l.onto_row + (l.onto_height - Selector::HEIGHT) / 2.0;
    st.selector.draw(
        ui,
        at(field_x, selector_top),
        field_w,
        ["rebase-source-local", "rebase-source-remote"],
    );
    // 3. "Show options" and the five switches under it.
    let shown = options_label(st.form.show_options);
    let toggle = native_button_at(
        ui,
        Rect::from_min_size(
            at(0.0, l.options_button),
            Vec2::new(button_width(ui, shown), BUTTON),
        ),
        &NativeButton {
            label: Some(shown),
            tone: Tone::Ghost,
            width: Some(button_width(ui, shown)),
            height: BUTTON,
            font_size: 14.0,
            padding_x: 14.0,
            test_id: Some("rebase-show-options"),
            ..NativeButton::default()
        },
    );
    if toggle.clicked() {
        st.form.show_options = !st.form.show_options;
    }
    let box_dy = (CHOICE_ROW - CHOICE_SIZE) / 2.0;
    let switch = |ui: &mut Ui, x: f32, y: f32, label: &str, on: &mut bool, id: &str, enabled: bool| -> bool {
        let response = choice_enabled(ui, at(x, y + box_dy), label, *on, id, enabled);
        let pressed = response.clicked() && enabled;
        if pressed {
            *on = !*on;
        }
        pressed
    };
    if let Some(top) = l.options {
        let panel = Rect::from_min_size(at(0.0, top), Vec2::new(width, options_height()));
        let node = ui.interact(panel, ui.id().with("rebase-options"), egui::Sense::hover());
        tag(ui.ctx(), &node, Some("rebase-options"));
        let row = |i: usize| top + OPTIONS_PAD_TOP + i as f32 * (CHOICE_ROW + OPTIONS_GAP);
        let x = OPTIONS_PAD_LEFT;
        let interactive = st.form.interactive;
        switch(
            ui,
            x,
            row(0),
            "Preserve merges",
            &mut st.form.preserve_merges,
            "rebase-preserve-merges",
            true,
        );
        let touched = [
            switch(
                ui,
                x,
                row(1),
                "Autosquash",
                &mut st.form.auto_squash,
                "rebase-autosquash",
                interactive,
            ),
            switch(
                ui,
                x,
                row(2),
                "Auto stash",
                &mut st.form.auto_stash,
                "rebase-autostash",
                true,
            ),
        ];
        switch(
            ui,
            x,
            row(3),
            "Ignore date",
            &mut st.form.ignore_date,
            "rebase-ignore-date",
            true,
        );
        let refs = switch(
            ui,
            x,
            row(4),
            "Update dependent refs",
            &mut st.form.update_refs,
            "rebase-update-refs",
            true,
        );
        st.touched |= touched[0] || touched[1] || refs;
    }
    // 4. "Interactive rebase", the heading and the table.
    switch(
        ui,
        0.0,
        l.interactive,
        "Interactive rebase",
        &mut st.form.interactive,
        "rebase-interactive",
        true,
    );
    let heading = format!("Commits to re-apply{}:", count_suffix(st.entries.len()));
    text_line(
        ui,
        at(0.0, l.heading),
        LINE,
        &heading,
        400,
        d.label_2,
        Align2::LEFT_CENTER,
    );
    draw_table(ui, st, &fit, at(0.0, l.table), width, typing);
    // 5. The red boxes.
    let mut y = l.table + table_h;
    // Each box has an id of its own (two boxes in one `Ui` would share the id `dialog-error` and be told apart by nobody).
    for (i, message) in boxes.iter().enumerate() {
        ui.push_id(("rebase-error", i), |ui| {
            error_box(ui, at(0.0, y), width, Some(message.as_str()));
        });
        y += error_height(ui, width, Some(message.as_str()));
    }
}

/// The width a button takes for its label (14 px / 500 text and 14 px of padding each side).
fn button_width(ui: &Ui, label: &str) -> f32 {
    width_of(ui, label, FontId::new(14.0, weight_family(500)), 0.0) + 2.0 * 14.0 + 2.0
}

/// The table: a frame with rounded corners, the header, and a row per commit.
fn draw_table(
    ui: &mut Ui,
    st: &mut RebaseState,
    fit: &TableFit,
    top_left: Pos2,
    width: f32,
    typing: &mut bool,
) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let table = Rect::from_min_size(top_left, Vec2::new(width, table_height(&fit.rows)));
    let node = ui.interact(table, ui.id().with("rebase-todo"), egui::Sense::hover());
    tag(ui.ctx(), &node, Some("rebase-todo"));
    let left = table.min.x + RULE / 2.0;
    let inner_w = width - RULE;
    let mut xs = [left; 5];
    for (i, w) in fit.columns.iter().enumerate() {
        xs[i + 1] = xs[i] + w;
    }
    // 1. The header: a tinted band with its top corners rounded, the names in small capitals.
    let header = Rect::from_min_size(
        Pos2::new(left, table.min.y + RULE / 2.0),
        Vec2::new(inner_w, header_height()),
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
    for (i, title) in ["Action", "Commit", "Subject", ""].into_iter().enumerate() {
        let mut job = egui::text::LayoutJob::single_section(
            title.to_uppercase(),
            egui::TextFormat {
                font_id: FontId::new(TH_FONT, weight_family(600)),
                color: d.label_2,
                extra_letter_spacing: 0.3,
                ..egui::TextFormat::default()
            },
        );
        job.wrap.max_width = fit.columns[i] - 2.0 * CELL_PAD_X;
        let galley = ui.painter().layout_job(job);
        let top = header.min.y + CELL_PAD_Y + TEXT_NUDGE_Y;
        ui.painter()
            .galley(Pos2::new(xs[i] + CELL_PAD_X, top), galley, d.label_2);
    }
    let mut y = header.max.y;
    ui.painter().hline(
        left..=left + inner_w,
        y - RULE / 2.0,
        Stroke::new(1.0_f32, d.separator),
    );
    // 2. The rows.
    st.anchors.resize(st.entries.len(), None);
    let count = st.entries.len();
    let mut rows = Rows {
        xs,
        moves: Vec::new(),
        typing: false,
    };
    for index in 0..count {
        let height = fit.rows[index];
        let band = Rect::from_min_size(Pos2::new(left, y), Vec2::new(inner_w, height));
        draw_row(ui, st, fit, band, index, &mut rows);
        // The rule under the row (the last row's is the frame's).
        if index + 1 < count {
            ui.painter().hline(
                left..=left + inner_w,
                band.max.y - RULE / 2.0,
                Stroke::new(1.0_f32, d.separator),
            );
        }
        y += height;
    }
    for (index, delta) in rows.moves {
        move_entry(&mut st.entries, index, delta);
    }
    *typing |= rows.typing;
    // 3. The frame over the rows.
    ui.painter().rect_stroke(
        table,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, d.separator),
        egui::StrokeKind::Inside,
    );
}

/// What the rows of a frame share with the table: where the columns start (given), the arrows pressed and whether a message box has the
/// keyboard (handed back).
struct Rows {
    xs: [f32; 5],
    moves: Vec<(usize, isize)>,
    typing: bool,
}

/// One row (number `index`, drawn in `band`): the action, the short id, the subject (or the message box) and the two arrows.
fn draw_row(ui: &mut Ui, st: &mut RebaseState, fit: &TableFit, band: Rect, index: usize, rows: &mut Rows) {
    let xs = rows.xs;
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let interactive = st.form.interactive;
    let look = row_look(st.entries[index].action);
    // 1. The row under the pointer is tinted (`tr:hover`); it is a node of its own named by what it says (action, id, subject).
    if ui.rect_contains_pointer(band) {
        ui.painter().rect_filled(band, 0.0, d.control_hover);
    }
    let row_node = ui.interact(band, ui.id().with(("rebase-row", index)), egui::Sense::hover());
    tag(ui.ctx(), &row_node, Some(&format!("rebase-row-{index}")));
    name(ui.ctx(), &row_node, &row_name(&st.entries[index]));
    let middle = band.min.y + (band.height() - RULE) / 2.0;
    ui.scope(|ui| {
        if look.dim {
            ui.set_opacity(0.5);
        }
        // 2. The action: a select that only works in an interactive rebase.
        let action = st.entries[index].action;
        let select = Rect::from_center_size(
            Pos2::new(xs[0] + CELL_PAD_X + SELECT_MIN / 2.0, middle),
            Vec2::new(SELECT_MIN, FIELD_HEIGHT),
        );
        let response = select_box(
            ui,
            select,
            action.word(),
            interactive,
            &format!("rebase-action-{index}"),
        );
        st.anchors[index] = Some(select);
        if response.clicked() && interactive {
            st.listing = if st.listing == Some(index) {
                None
            } else {
                Some(index)
            };
        }
        // 3. The short id in the monospace face.
        let id = short_id(&st.entries[index].object_id);
        let id_pos = Pos2::new(xs[1] + CELL_PAD_X, middle);
        let id_width = width_of(ui, &id, FontId::new(TD_FONT, FontFamily::Monospace), 0.0);
        ui.painter().text(
            Pos2::new(id_pos.x, id_pos.y + TEXT_NUDGE_Y),
            Align2::LEFT_CENTER,
            &id,
            FontId::new(TD_FONT, FontFamily::Monospace),
            d.label,
        );
        if look.strike {
            ui.painter().hline(
                id_pos.x..=id_pos.x + id_width,
                middle,
                Stroke::new(1.0_f32, d.label),
            );
        }
        // 4. The subject, wrapped; a reworded commit of an interactive rebase has its message in a box instead.
        let cell_w = fit.columns[2] - 2.0 * CELL_PAD_X;
        if edits_message(interactive, action) {
            let rect = Rect::from_center_size(
                Pos2::new(xs[2] + CELL_PAD_X + cell_w / 2.0, middle),
                Vec2::new(cell_w, TEXTAREA),
            );
            let mut message = st.entries[index].message.clone().unwrap_or_default();
            let edit = text_area(
                ui,
                rect,
                &mut message,
                true,
                Some(&format!("rebase-message-{index}")),
            );
            name(
                ui.ctx(),
                &edit,
                &format!("New message for {}", st.entries[index].subject),
            );
            rows.typing |= edit.has_focus();
            st.entries[index].message = Some(message);
        } else {
            let galley = subject_galley(ui, &st.entries[index].subject, cell_w, d.label);
            let top = middle - galley.size().y / 2.0 + TEXT_NUDGE_Y;
            let lines = galley.rows.len();
            ui.painter()
                .galley(Pos2::new(xs[2] + CELL_PAD_X, top), galley, d.label);
            if look.strike && lines == 1 {
                let w = width_of(
                    ui,
                    &st.entries[index].subject,
                    FontId::new(TD_FONT, weight_family(400)),
                    0.0,
                );
                ui.painter().hline(
                    xs[2] + CELL_PAD_X..=xs[2] + CELL_PAD_X + w.min(cell_w),
                    middle,
                    Stroke::new(1.0_f32, d.label),
                );
            }
        }
        // 5. The arrows: the first cannot go up and the last cannot go down; both are off outside an interactive rebase.
        let last = st.entries.len() - 1;
        for (n, (glyph, delta, enabled, id)) in [
            (
                "\u{2191}",
                -1_isize,
                interactive && index > 0,
                format!("rebase-up-{index}"),
            ),
            (
                "\u{2193}",
                1_isize,
                interactive && index < last,
                format!("rebase-down-{index}"),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let x = xs[3] + CELL_PAD_X + n as f32 * (MOVE_WIDTH + MOVE_GAP);
            let rect =
                Rect::from_min_size(Pos2::new(x, middle - BUTTON / 2.0), Vec2::new(MOVE_WIDTH, BUTTON));
            let pressed = native_button_at(
                ui,
                rect,
                &NativeButton {
                    label: Some(glyph),
                    tone: Tone::Ghost,
                    width: Some(MOVE_WIDTH),
                    height: BUTTON,
                    font_size: 14.0,
                    padding_x: 4.0,
                    enabled,
                    test_id: Some(&id),
                    ..NativeButton::default()
                },
            )
            .clicked();
            if pressed && enabled {
                rows.moves.push((index, delta));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(action: RebaseAction, id: &str, subject: &str) -> RebaseTodoEntry {
        RebaseTodoEntry {
            action,
            object_id: id.to_owned(),
            subject: subject.to_owned(),
            message: Some(format!("{subject}\n\nbody")),
        }
    }

    fn three() -> Vec<RebaseTodoEntry> {
        vec![
            entry(RebaseAction::Pick, "aaaa1111", "one"),
            entry(RebaseAction::Pick, "bbbb2222", "two"),
            entry(RebaseAction::Pick, "cccc3333", "three"),
        ]
    }

    /// Spec: `pick(showOptions, "Hide options", "Show options")`.
    #[test]
    fn the_options_button_says_what_it_will_do() {
        assert_eq!(options_label(false), "Show options");
        assert_eq!(options_label(true), "Hide options");
    }

    /// Spec: `countSuffix`: nothing for none, ` (n)` otherwise.
    #[test]
    fn the_count_follows_the_heading_only_when_there_are_commits() {
        assert_eq!(count_suffix(0), "");
        assert_eq!(count_suffix(3), " (3)");
    }

    /// Spec: `okDisabled={anyOf(onto.trim().length === 0, isTodoPending)}`; and a name git would read as an option is refused here
    /// because core refuses it and the shell shows nothing of a refusal.
    #[test]
    fn rebase_needs_a_branch_git_can_read_and_a_commit_list_that_is_ready() {
        assert!(can_rebase("main", false));
        assert!(can_rebase("  origin/main  ", false));
        assert!(!can_rebase("", false));
        assert!(!can_rebase("   ", false));
        assert!(!can_rebase("main", true));
        assert!(!can_rebase("-i", false));
        assert!(!can_rebase("main\nexec x", false));
    }

    /// Spec: `anyOf(resolved.isResolving, todo.isLoading, interactive && todo.error !== undefined)`.
    #[test]
    fn the_list_is_pending_while_resolving_loading_or_failed_for_an_interactive_rebase() {
        assert!(is_pending(true, false, false, false));
        assert!(is_pending(false, true, false, false));
        assert!(is_pending(false, false, true, true));
        assert!(
            !is_pending(false, false, false, true),
            "a plain rebase needs no list"
        );
        assert!(!is_pending(false, false, true, false));
    }

    /// Spec: `interactive ? validateRebaseTodo(entries) : undefined`.
    #[test]
    fn the_todo_is_judged_only_for_an_interactive_rebase() {
        let mut entries = three();
        assert_eq!(todo_error(true, &entries), None);
        entries[0].action = RebaseAction::Squash;
        assert!(todo_error(true, &entries).is_some_and(|m| m.contains("cannot be \"squash\"")));
        assert_eq!(todo_error(false, &entries), None);
        // Nothing left to apply is a problem too (an empty list is "every commit dropped").
        assert!(todo_error(true, &[]).is_some());
    }

    /// Spec: `Rebase onto ${onto}` (as typed, not trimmed).
    #[test]
    fn the_operation_is_named_after_the_branch_as_typed() {
        assert_eq!(run_label("main"), "Rebase onto main");
        assert_eq!(run_label(" main "), "Rebase onto  main ");
    }

    /// Spec: `rebase({ branchName: onto.trim(), interactive, autoSquash, autoStash, preserveMerges, ignoreDate, updateRefs },
    /// interactive ? entries : undefined)`: the six switches always go, the list only for an interactive rebase.
    #[test]
    fn the_parameters_carry_the_switches_and_the_list_only_when_interactive() {
        let form = Form {
            auto_squash: true,
            update_refs: true,
            ..Form::default()
        };
        assert_eq!(
            rebase_params(" main ", &form, &three()),
            json!({
                "branchName": "main",
                "interactive": false,
                "autoSquash": true,
                "autoStash": false,
                "preserveMerges": false,
                "ignoreDate": false,
                "updateRefs": true,
            })
        );
        let interactive = Form {
            interactive: true,
            ignore_date: true,
            ..Form::default()
        };
        let mut entries = three();
        entries[1].action = RebaseAction::Drop;
        entries[2].action = RebaseAction::Reword;
        let params = rebase_params("main", &interactive, &entries);
        assert_eq!(params["interactive"], json!(true));
        assert_eq!(params["ignoreDate"], json!(true));
        assert_eq!(
            params["todo"],
            json!([
                { "action": "pick", "objectId": "aaaa1111", "subject": "one", "message": "one\n\nbody" },
                { "action": "drop", "objectId": "bbbb2222", "subject": "two", "message": "two\n\nbody" },
                { "action": "reword", "objectId": "cccc3333", "subject": "three", "message": "three\n\nbody" },
            ])
        );
    }

    /// Spec (`submit`): nothing while the list is pending; "Choose the branch to rebase onto." for an empty branch (Enter reaches
    /// `submit` though the button is off); the todo's own problem for an invalid list; else the operation.
    #[test]
    fn pressing_rebase_waits_refuses_or_sends() {
        let plain = Form::default();
        assert_eq!(submit("main", &plain, &[], true), Submit::Wait);
        assert_eq!(
            submit("  ", &plain, &[], false),
            Submit::Refuse("Choose the branch to rebase onto.".to_owned())
        );
        let interactive = Form {
            interactive: true,
            ..Form::default()
        };
        let mut entries = three();
        entries[0].action = RebaseAction::Fixup;
        let refused = submit("main", &interactive, &entries, false);
        assert!(
            matches!(&refused, Submit::Refuse(m) if m.contains("fixup")),
            "{refused:?}"
        );
        match submit("main", &plain, &[], false) {
            Submit::Send { label, params } => {
                assert_eq!(label, "Rebase onto main");
                assert_eq!(params["branchName"], json!("main"));
            }
            other => panic!("{other:?}"),
        }
    }

    /// Spec (`move`): an arrow swaps with the neighbour; the first cannot go up and the last cannot go down.
    #[test]
    fn an_arrow_swaps_with_the_neighbour_and_stops_at_the_ends() {
        let ids = |entries: &[RebaseTodoEntry]| entries.iter().map(|e| e.subject.clone()).collect::<Vec<_>>();
        let mut entries = three();
        move_entry(&mut entries, 0, -1);
        assert_eq!(ids(&entries), ["one", "two", "three"]);
        move_entry(&mut entries, 2, 1);
        assert_eq!(ids(&entries), ["one", "two", "three"]);
        move_entry(&mut entries, 1, 1);
        assert_eq!(ids(&entries), ["one", "three", "two"]);
        move_entry(&mut entries, 1, -1);
        assert_eq!(ids(&entries), ["three", "one", "two"]);
    }

    /// Spec (`read("rebase.autosquash") === "true"`): the last entry that sets a key decides, and only the word `true` is on.
    #[test]
    fn the_configuration_presets_the_switches_like_git() {
        let kv = |pairs: &[(&str, &str)]| {
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect::<Vec<_>>()
        };
        assert_eq!(configured(&kv(&[])), (false, false, false));
        assert_eq!(
            configured(&kv(&[
                ("rebase.autosquash", "true"),
                ("rebase.autostash", "true"),
                ("rebase.updaterefs", "true"),
            ])),
            (true, true, true)
        );
        // A later entry wins; "yes" and "1" are not the word git's checkbox writes.
        assert_eq!(
            configured(&kv(&[
                ("rebase.autosquash", "true"),
                ("rebase.autosquash", "false"),
                ("rebase.autostash", "yes"),
                ("rebase.updaterefs", "1"),
            ])),
            (false, false, false)
        );
    }

    /// Spec (`autosquash` ← `rebase.autosquash`, `autostash` ← `rebase.autostash`, `updateRefs` ← `rebase.updaterefs`): a key sets its own switch and
    /// no other one.
    #[test]
    fn each_configuration_key_sets_its_own_switch_only() {
        let one = |key: &str| configured(&[(key.to_owned(), "true".to_owned())]);
        assert_eq!(one("rebase.autosquash"), (true, false, false));
        assert_eq!(one("rebase.autostash"), (false, true, false));
        assert_eq!(one("rebase.updaterefs"), (false, false, true));
        // A key of another name sets nothing (git's names are not case-folded by the dialog's reading either: the list holds them lowered).
        assert_eq!(one("rebase.autosquashed"), (false, false, false));
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.001
    }

    /// Spec (CSS): the first paragraph is 4 px under the body's padding, adjoining margins collapse to the larger (4 between a paragraph and a
    /// row, 3 between rows and around a check box), the button is 32 px high, the table starts 4 px under the heading.
    #[test]
    fn the_blocks_follow_each_other_with_collapsed_margins() {
        let selector = Selector::HEIGHT;
        let l = layout(false, selector);
        assert!(close(l.intro, 4.0));
        assert!(close(l.current_row, 4.0 + 17.55 + 4.0));
        assert!(close(l.onto_row, l.current_row + 17.55 + 3.0));
        assert!(close(l.onto_height, selector));
        assert!(close(l.options_button, l.onto_row + selector + 3.0));
        assert_eq!(l.options, None);
        assert!(close(l.interactive, l.options_button + 32.0 + 3.0));
        assert!(close(l.heading, l.interactive + 17.55 + 4.0));
        assert!(close(l.table, l.heading + 17.55 + 4.0));
    }

    /// Spec (`.push-options`: 6 px above, five rows 6 px apart, 4 px below): the options push everything under them down by their height.
    #[test]
    fn the_options_take_their_padding_and_five_rows() {
        let hidden = layout(false, Selector::HEIGHT);
        let shown = layout(true, Selector::HEIGHT);
        assert!(close(options_height(), 6.0 + 5.0 * 17.55 + 4.0 * 6.0 + 4.0));
        assert_eq!(shown.options, Some(hidden.options_button + 32.0));
        assert!(close(shown.table - hidden.table, options_height()));
        assert!(close(shown.interactive - hidden.interactive, options_height()));
    }

    /// Spec (`minmax(90px, 32%)` and a 10 px gap).
    #[test]
    fn the_label_column_is_a_third_of_the_width_and_never_under_ninety() {
        let (label, field) = form_columns(822.0);
        assert!(close(label, 822.0 * 0.32));
        assert!(close(field, label + 10.0));
        assert!(close(form_columns(200.0).0, 90.0));
    }

    /// Spec (auto table layout): room to spare is shared in proportion to the content; a table too narrow for it keeps the select, the id
    /// and the arrows and squeezes the subject.
    #[test]
    fn the_columns_share_the_room_or_squeeze_the_subject() {
        let wide = columns(800.0, [90.0, 50.0, 100.0, 46.0]);
        assert!(close(wide.iter().sum::<f32>(), 800.0));
        // Wanted widths 106, 66, 116, 62 (content and 8 px each side), 350 in all: each grows by its share of the other 450.
        assert!(close(wide[0], 106.0 + 450.0 * 106.0 / 350.0));
        assert!(close(wide[2], 116.0 + 450.0 * 116.0 / 350.0));
        let narrow = columns(300.0, [90.0, 50.0, 100.0, 46.0]);
        assert!(close(narrow[0], 106.0) && close(narrow[1], 66.0) && close(narrow[3], 62.0));
        assert!(close(narrow[2], 300.0 - 106.0 - 66.0 - 62.0));
    }

    /// Spec (CSS): a row is its tallest cell, 4 px above and below and its 1 px rule; the table adds the header's row and its frame.
    #[test]
    fn a_row_is_its_tallest_cell_with_the_padding_and_the_rule() {
        assert!(
            close(row_height(32.0), 41.0),
            "the arrows are 32 px high, taller than the select"
        );
        assert!(close(row_height(TEXTAREA), 66.6 + 9.0));
        assert!(close(header_height(), 14.85 + 9.0));
        assert!(close(table_height(&[41.0, 41.0]), 1.0 + 14.85 + 9.0 + 82.0));
        assert!(close(table_height(&[]), 1.0 + 14.85 + 9.0));
    }

    /// Spec (`.rebase-todo-row-drop`: half transparent, struck through) and `renderSubject` (a message box only for a reworded commit of an
    /// interactive rebase).
    #[test]
    fn a_dropped_row_fades_and_only_a_reworded_one_has_a_message_box() {
        assert_eq!(
            row_look(RebaseAction::Drop),
            RowLook {
                dim: true,
                strike: true
            }
        );
        for action in [
            RebaseAction::Pick,
            RebaseAction::Reword,
            RebaseAction::Edit,
            RebaseAction::Squash,
            RebaseAction::Fixup,
        ] {
            assert_eq!(
                row_look(action),
                RowLook {
                    dim: false,
                    strike: false
                },
                "{action:?}"
            );
        }
        assert!(edits_message(true, RebaseAction::Reword));
        assert!(!edits_message(false, RebaseAction::Reword));
        assert!(!edits_message(true, RebaseAction::Pick));
    }

    /// A row is named by its action, its seven-character id and its subject.
    #[test]
    fn a_row_is_named_by_its_action_id_and_subject() {
        let mut e = entry(RebaseAction::Squash, "0123456789abcdef", "Tidy up");
        assert_eq!(row_name(&e), "squash 0123456 Tidy up");
        e.action = RebaseAction::Drop;
        assert_eq!(row_name(&e), "drop 0123456 Tidy up");
    }

    /// The list that goes to git is the one the arrows arranged: `validate_rebase_todo` sees the new first commit.
    #[test]
    fn moving_the_first_commit_changes_what_the_check_sees() {
        let mut entries = three();
        entries[1].action = RebaseAction::Fixup;
        assert_eq!(validate_rebase_todo(&entries), None);
        move_entry(&mut entries, 1, -1);
        assert!(todo_error(true, &entries).is_some(), "the fixup is first now");
    }
}
