//! The Worktrees dialog and the Create worktree sheet (spec: `dialogs/repo-tools-dialogs.tsx` `WorktreesDialog` and `CreateWorktreeDialog`,
//! `browse/commands.tsx` `worktreesDialog` / `addWorktreeDialog` / `openWorktree`; the rules are `.push-grid`, `.inline-row` of
//! `styles.css` and `mac.css`, `.ui-groupbox`, `.ui-radio-group`, `.ui-form-row` of the sheet in `skins/mac.css`).
//!
//! The dialog is a 760 x 420 panel: a table of the repository's worktrees (path, "main" or "linked", branch or "(detached)", the first ten
//! characters of the commit), under it "Open selected" and "Delete selected", and in the footer "Create…" and "Prune deleted worktrees"
//! beside Close. Nothing is chosen when it opens. The first worktree git lists is the main one: it can be opened but not deleted. Delete asks
//! first; git's refusal stays in a red box under the buttons. A double click on a row opens it like "Open selected".
//!
//! "Create…" opens a 620 px sheet: a group "What to checkout:" with two radios (an existing branch, or a new branch from the current commit),
//! the boxes "Branch" and "New branch" (only the one of the chosen radio is enabled), and the box "New worktree directory" with a
//! "Browse" button. The button "Create the new worktree" waits for a directory and for the name the chosen radio needs.
//!
//! Every position comes from the original's own markup under its CSS, measured in headless Chromium (760 x 420 panel, 734 x 299 content;
//! 620 px sheet, 578 px body): there is no reference picture of either. The panel is the kit's modal one, fixed in size (the original's is
//! resizable); the original's sheet offers the existing branches in a `<datalist>`, here the name is typed.
//!
//! Not built (recorded in `parity/STATUS.md`): the skeleton rows while the list loads (the list shows what the overview already has), the
//! suggestions of the "Branch" box, a table wider than the body scrolling sideways (a cell is cut at its edge instead).

use egui::{Align2, Context, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};
use gx_feature_refs::RefsState;
use gx_git_model::models::Worktree;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{text_box, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{native_button_at, NativeButton, Tone, TEXT_NUDGE_Y};
use gx_ui_kit::widgets::panel::{show_panel_with_footer, PanelSpec};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::confirm_dialog::{Answer, Asking, ConfirmState, Confirmation};
use crate::operation_dialog::{
    caption, error_box, error_height, group_head, radio, Ended, Run, BODY_GAP, CAPTION_GAP, CAPTION_LINE,
    CHOICE_ROW, GROUP_HEAD,
};
use crate::rebase_dialog::width_of;
use crate::submodules_dialog::{action_spec, dialog_button};
use crate::{BrowseField, Intent};

/// The panel (`width={760} height={420}`), the body's 12 px padding and the content in it.
const WIDTH: f32 = 760.0;
const HEIGHT: f32 = 420.0;
const PAD: f32 = 12.0;
const CONTENT_WIDTH: f32 = 734.0;
const DIALOG_ID: &str = "worktrees-dialog";
/// The table (`.push-grid`): a 1 px frame with 8 px corners, a header 23.84 high and rows 25.88 high (the rule under each included).
const TABLE_EDGE: f32 = 0.5;
const HEADER_HEIGHT: f32 = 23.84;
/// A cell's line (`.push-grid td`: 12.5 px on the page's 1.35 line height); a row is its tallest cell's lines, 8 px of padding and the rule.
const LINE_HEIGHT: f32 = 16.875;
const ROW_EXTRA: f32 = 9.0;
const CELL_PAD_X: f32 = 8.0;
const TH_FONT: f32 = 11.0;
const TD_FONT: f32 = 12.5;
/// `.inline-row { margin: 4px 0 }` under the table, its rule, then the buttons 9 px below the rule.
const INLINE_GAP: f32 = 4.0;
const INLINE_HEIGHT: f32 = 41.0;
const INLINE_BUTTONS_DY: f32 = 9.0;
const BUTTON_HEIGHT: f32 = 32.0;
const BUTTON_GAP: f32 = 8.0;
/// The sheet (`width={620}`); the body is that less the borders and the 20 px sides.
const SHEET_WIDTH: f32 = 620.0;
const SHEET_BODY_WIDTH: f32 = SHEET_WIDTH - 42.0;
const SHEET_ID: &str = "create-worktree-dialog";
/// Names the question before Delete, to tell its answer from any other's.
const TOKEN: &str = "worktrees-dialog";

// ---------------------------------------------------------------------------------------------------------------------------------
// what the dialogs say and send
// ---------------------------------------------------------------------------------------------------------------------------------

/// The "Type" cell: the first worktree git lists is the main one.
pub fn type_text(index: usize) -> &'static str {
    if index == 0 {
        "main"
    } else {
        "linked"
    }
}

/// The "Branch" cell: the branch, or "(detached)" when the worktree is on no branch.
pub fn branch_text(branch: Option<&str>) -> &str {
    branch.unwrap_or("(detached)")
}

/// The "SHA-1" cell: the first ten characters of the commit (`shortId(objectId, 10)`), nothing when git named none.
pub fn short_head(head: Option<&str>) -> String {
    head.map(|h| h.chars().take(10).collect()).unwrap_or_default()
}

/// Whether "Delete selected" can be pressed: something is chosen, it is not the main worktree, and nothing is being deleted or pruned.
pub fn delete_enabled(chosen: Option<usize>, busy: bool) -> bool {
    matches!(chosen, Some(index) if index != 0) && !busy
}

/// The question before Delete (`ui.dialogs.confirm`); no setting turns it off.
pub fn delete_question(path: &str) -> Confirmation {
    Confirmation {
        question: "Delete this worktree?".to_owned(),
        message: format!("The worktree at {path} is removed. This cannot be undone."),
        ok_label: "Delete Worktree".to_owned(),
        cancel_label: "Cancel".to_owned(),
        danger: true,
        asking: Asking::Always,
        on_ok: Vec::new(),
        token: Some(TOKEN),
    }
}

/// `removeWorktree(path)`: no force (git refuses a tree with changes; the dialog never forces).
pub fn remove_params(path: &str) -> Value {
    json!({ "action": "removeWorktree", "path": path })
}

/// `pruneWorktrees()`.
pub fn prune_params() -> Value {
    json!({ "action": "pruneWorktrees" })
}

/// The pieces of a path a line may end after: each `/` and each `-` closes one (the places a browser breaks a long path at).
pub fn pieces_of(text: &str) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut start = 0;
    for (at, c) in text.char_indices() {
        if c == '/' || c == '-' {
            let end = at + c.len_utf8();
            pieces.push(&text[start..end]);
            start = end;
        }
    }
    if start < text.len() {
        pieces.push(&text[start..]);
    }
    pieces
}

/// How many pieces each line takes, filling a line as far as `width` allows (a piece wider than the cell stands on a line of its own).
pub fn line_breaks(widths: &[f32], width: f32) -> Vec<usize> {
    let mut lines = Vec::new();
    let (mut taken, mut used) = (0_usize, 0.0_f32);
    for piece in widths {
        if taken > 0 && used + piece > width {
            lines.push(taken);
            taken = 0;
            used = 0.0;
        }
        taken += 1;
        used += piece;
    }
    if taken > 0 {
        lines.push(taken);
    }
    lines
}

/// The widths of an auto-layout table's four columns (each `min` / `max` includes the cell padding) in `available` px: all at their
/// widest when they fit, the room left over shared in proportion to them; otherwise each between its narrowest and its widest, by how
/// much room there is (a column that cannot wrap, min = max, keeps its width and the others give way); never under their narrowest.
pub fn shrink_columns(min: [f32; 4], max: [f32; 4], available: f32) -> [f32; 4] {
    let max_total: f32 = max.iter().sum();
    let min_total: f32 = min.iter().sum();
    // 1. Room to spare: every column grows by its share of what is left.
    if max_total <= available {
        let extra = available - max_total;
        return max.map(|w| w + extra * w / max_total);
    }
    // 2. Too narrow even for the narrowest: they keep that, and the table is cut at the body's edge.
    if min_total >= available {
        return min;
    }
    // 3. In between: the wrapping columns take what the others leave, in proportion to how much each can give.
    let share = (available - min_total) / (max_total - min_total);
    let mut out = [0.0; 4];
    for i in 0..4 {
        out[i] = min[i] + (max[i] - min[i]) * share;
    }
    out
}

/// A row's height: its tallest cell's lines, the cell padding and the rule under it.
pub fn row_height(lines: usize) -> f32 {
    lines.max(1) as f32 * LINE_HEIGHT + ROW_EXTRA
}

/// What the sheet checks out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// "Checkout an existing branch:".
    Existing,
    /// "Create a new branch (from current commit):".
    New,
}

/// `okDisabled` of the sheet, negated: a directory, and the name the chosen radio needs (the existing branch as typed, the new one trimmed).
pub fn can_create(mode: Mode, branch: &str, new_branch: &str, directory: &str) -> bool {
    let name_given = match mode {
        Mode::Existing => !branch.is_empty(),
        Mode::New => !new_branch.trim().is_empty(),
    };
    !directory.trim().is_empty() && name_given
}

/// `addWorktree(directory.trim(), branch, mode === "new" ? newBranch.trim() : undefined)`: the branch box goes as typed in either mode.
pub fn create_params(mode: Mode, branch: &str, new_branch: &str, directory: &str) -> Value {
    let mut params = json!({
        "action": "addWorktree",
        "path": directory.trim(),
        "branch": branch,
    });
    if mode == Mode::New {
        params["newBranch"] = json!(new_branch.trim());
    }
    params
}

// ---------------------------------------------------------------------------------------------------------------------------------
// the Worktrees dialog
// ---------------------------------------------------------------------------------------------------------------------------------

/// What an operation of this dialog is (only a refused deletion shows git's words: the original ignores the prune's result).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Delete,
    Prune,
}

/// What the dialog keeps between frames.
#[derive(Clone, Debug, Default)]
pub struct WorktreesState {
    /// The chosen worktree's path; read against the list every frame (a path git no longer lists chooses nothing).
    selected: Option<String>,
    /// git's words after a refused deletion, kept until the next one.
    error: Option<String>,
    /// The operation a button started, and which one.
    run: Run,
    op: Option<Op>,
    /// The Delete question is open for this path.
    asking: Option<String>,
}

impl WorktreesState {
    /// A dialog just opened: nothing chosen.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether an operation of the dialog is going or its question is open (the buttons wait).
    fn busy(&self) -> bool {
        self.run.is_busy() || self.asking.is_some()
    }
}

/// A press in the dialog, applied once the panel was drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    Pick(String),
    OpenPath(String),
    Delete,
    Prune,
    Create,
}

/// The worktrees the overview lists, in git's order (the main one first).
fn read_list(view: &ReadView<'_>, session: SessionId) -> Vec<Worktree> {
    view.session::<RefsState>(session)
        .and_then(RefsState::overview)
        .map(|o| o.worktrees.clone())
        .unwrap_or_default()
}

/// Draws the dialog when it is open and applies what was done. Close, the close control, Escape and Enter close it (`onSubmit`).
/// Returns true when "Create…" was pressed: the host opens the sheet.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<WorktreesState>,
    confirm: &mut ConfirmState,
    covered_by_sheet: bool,
    out: &mut Vec<Intent>,
) -> bool {
    let Some(mut st) = slot.take() else {
        return false;
    };
    // 0. An operation of this dialog ended: git's refusal of a deletion shows. The list needs no read of its own: core reads the refs again
    //    when a command changed the repository (`RepoChanged`).
    if let Some(ended) = st.run.settle(view, session) {
        if let (Ended::Failed(words), Some(Op::Delete)) = (ended, st.op) {
            st.error = Some(words.trim().to_owned());
        }
        st.op = None;
    }
    let list = read_list(view, session);
    let chosen = st
        .selected
        .as_deref()
        .and_then(|path| list.iter().position(|w| w.path == path));
    // 1. The answer to the Delete question: yes removes the worktree that was asked about.
    match confirm.take_answer(TOKEN) {
        Some(Answer::Yes) => {
            if let Some(path) = st.asking.take() {
                st.error = None;
                out.push(Intent::Run {
                    id: "repoTools.git".to_owned(),
                    params: remove_params(&path),
                    repo: Some(session.0),
                });
                st.run.start(view, session);
                st.op = Some(Op::Delete);
            }
        }
        Some(Answer::No) => st.asking = None,
        None => {}
    }
    let busy = st.busy();
    // A question or the sheet opened from here lies above the dialog: it has the keys.
    let covered = st.asking.is_some() || covered_by_sheet;
    let buttons = [FooterButton {
        label: "Close",
        test_id: "dialog-ok",
        primary: true,
        enabled: true,
    }];
    let spec = PanelSpec {
        test_id: DIALOG_ID,
        title: "Manage worktrees",
        icon: "worktree",
        width: WIDTH,
        height: HEIGHT,
        buttons: &buttons,
        keys: !covered,
        plain_body: true,
        // The footer's own content is the two buttons at the left; the strip is as high as a button, as the footer is without one.
        footer_strip: Some(BUTTON_HEIGHT),
        over_dialog: false,
        covered,
    };
    let mut actions = Vec::new();
    let mut footer_actions = Vec::new();
    let error = st.error.clone();
    let outcome = show_panel_with_footer(
        ctx,
        &spec,
        |ui| draw_body(ui, &list, chosen, busy, error.as_deref(), &mut actions),
        |ui, strip| draw_footer(ui, strip, busy, &mut footer_actions),
    );
    if outcome.close || outcome.escape || outcome.enter || outcome.pressed.as_deref() == Some("dialog-ok") {
        return false;
    }
    // 2. The presses.
    let mut create = false;
    for action in actions.into_iter().chain(footer_actions) {
        match action {
            Action::Pick(path) => st.selected = Some(path),
            // `props.onOpen(path); props.onClose()`: the worktree opens as a repository and the dialog goes.
            Action::OpenPath(path) => {
                out.push(Intent::run("workspace.open", json!({ "path": path })));
                return false;
            }
            Action::Delete => {
                // `remove`: nothing chosen, the main worktree, or an operation still going does nothing; otherwise it asks first.
                if let Some(index) = chosen.filter(|index| delete_enabled(Some(*index), busy)) {
                    let path = list[index].path.clone();
                    st.asking = Some(path.clone());
                    confirm.ask(delete_question(&path));
                }
            }
            Action::Prune => {
                if !busy {
                    out.push(Intent::Run {
                        id: "repoTools.git".to_owned(),
                        params: prune_params(),
                        repo: Some(session.0),
                    });
                    st.run.start(view, session);
                    st.op = Some(Op::Prune);
                }
            }
            Action::Create => create = true,
        }
    }
    *slot = Some(st);
    create
}

/// The content: the table, the buttons under it and git's words. The body scrolls when they make it taller than the panel.
fn draw_body(
    ui: &mut Ui,
    list: &[Worktree],
    chosen: Option<usize>,
    busy: bool,
    error: Option<&str>,
    actions: &mut Vec<Action>,
) {
    // The table is laid out first: a long path wraps and makes its row taller, and everything under the table moves with it.
    let rows: Vec<[String; 4]> = list.iter().enumerate().map(|(i, w)| cells(i, w)).collect();
    let fit = fit_table(ui, &rows);
    let table_height = table_height(&fit.heights);
    let used = 2.0 * PAD
        + table_height
        + INLINE_GAP
        + INLINE_HEIGHT
        + INLINE_GAP
        + error_height(ui, CONTENT_WIDTH, error);
    egui::ScrollArea::vertical()
        .id_salt("worktrees-scroll")
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            let o = ui.cursor().min + Vec2::splat(PAD);
            draw_table(ui, o, list, &rows, &fit, chosen, actions);
            let inline_top = o.y + table_height + INLINE_GAP;
            draw_inline_row(ui, Pos2::new(o.x, inline_top), list, chosen, busy, actions);
            error_box(
                ui,
                Pos2::new(o.x, inline_top + INLINE_HEIGHT),
                CONTENT_WIDTH,
                error,
            );
            ui.allocate_space(Vec2::new(WIDTH - 2.0, used));
        });
}

/// The table's height: its frame's two half pixels, the header and the rows.
pub fn table_height(rows: &[f32]) -> f32 {
    2.0 * TABLE_EDGE + HEADER_HEIGHT + rows.iter().sum::<f32>()
}

/// The four cells of a worktree's row.
fn cells(index: usize, worktree: &Worktree) -> [String; 4] {
    [
        worktree.path.clone(),
        type_text(index).to_owned(),
        branch_text(worktree.branch.as_deref()).to_owned(),
        short_head(worktree.head_object_id.as_ref().map(|id| id.as_str())),
    ]
}

/// What the table needs to be drawn: its column widths, the lines of each row's path, and each row's height.
struct Fit {
    widths: [f32; 4],
    path_lines: Vec<Vec<String>>,
    heights: Vec<f32>,
}

/// Lays the table out the way an auto-layout table is: the widest and the narrowest each column can be, the columns shared out between
/// them, then the paths wrapped at the width their column got.
fn fit_table(ui: &Ui, rows: &[[String; 4]]) -> Fit {
    let td = FontId::new(TD_FONT, weight_family(400));
    let header = |text: &str| {
        width_of(
            ui,
            &text.to_uppercase(),
            FontId::new(TH_FONT, weight_family(600)),
            0.3,
        )
    };
    // 1. Widest: the longest cell on one line. Narrowest: the longest word, and for a path its longest piece.
    let mut widest = [header("Path"), header("Type"), header("Branch"), header("SHA-1")];
    let mut narrowest = widest;
    for row in rows {
        for (column, text) in row.iter().enumerate() {
            let whole = width_of(ui, text, td.clone(), 0.0);
            widest[column] = widest[column].max(whole);
            let least = if column == 0 {
                pieces_of(text)
                    .into_iter()
                    .map(|piece| width_of(ui, piece, td.clone(), 0.0))
                    .fold(0.0_f32, f32::max)
            } else {
                whole
            };
            narrowest[column] = narrowest[column].max(least);
        }
    }
    let pad = 2.0 * CELL_PAD_X;
    let widths = shrink_columns(
        narrowest.map(|w| w + pad),
        widest.map(|w| w + pad),
        CONTENT_WIDTH - 2.0 * TABLE_EDGE,
    );
    // 2. Each path breaks into lines at its column's width; the row is as tall as its lines.
    let mut path_lines = Vec::new();
    let mut heights = Vec::new();
    for row in rows {
        let pieces = pieces_of(&row[0]);
        let piece_widths: Vec<f32> = pieces
            .iter()
            .map(|piece| width_of(ui, piece, td.clone(), 0.0))
            .collect();
        let mut lines = Vec::new();
        let mut at = 0;
        for count in line_breaks(&piece_widths, widths[0] - pad) {
            lines.push(pieces[at..at + count].concat());
            at += count;
        }
        heights.push(row_height(lines.len()));
        path_lines.push(lines);
    }
    Fit {
        widths,
        path_lines,
        heights,
    }
}

/// The table: a rounded frame, the header in small capitals, a row per worktree (the chosen one on the selection colour).
fn draw_table(
    ui: &mut Ui,
    o: Pos2,
    list: &[Worktree],
    rows: &[[String; 4]],
    fit: &Fit,
    chosen: Option<usize>,
    actions: &mut Vec<Action>,
) {
    let d = Design::of(ui.visuals().dark_mode);
    let widths = fit.widths;
    let table = Rect::from_min_size(o, Vec2::new(CONTENT_WIDTH, table_height(&fit.heights)));
    let node = ui.interact(table, ui.id().with("worktree-grid"), egui::Sense::hover());
    tag(ui.ctx(), &node, Some("worktree-grid"));
    name(ui.ctx(), &node, "Worktrees");
    let left = table.min.x + TABLE_EDGE;
    let inner_width = CONTENT_WIDTH - 2.0 * TABLE_EDGE;
    let mut xs = [left; 5];
    for (i, w) in widths.iter().enumerate() {
        xs[i + 1] = xs[i] + w;
    }
    // 1. The header: a tinted band with its top corners rounded, the names in small capitals.
    let header = Rect::from_min_size(
        Pos2::new(left, table.min.y + TABLE_EDGE),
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
    for (i, title) in ["Path", "Type", "Branch", "SHA-1"].into_iter().enumerate() {
        let mut job = egui::text::LayoutJob::single_section(
            title.to_uppercase(),
            egui::TextFormat {
                font_id: FontId::new(TH_FONT, weight_family(600)),
                color: d.label_2,
                extra_letter_spacing: 0.3,
                ..egui::TextFormat::default()
            },
        );
        job.wrap.max_width = f32::INFINITY;
        let galley = ui.painter().layout_job(job);
        let top = header.min.y + 4.0 + TEXT_NUDGE_Y;
        ui.painter()
            .galley(Pos2::new(xs[i] + CELL_PAD_X, top), galley, d.label_2);
    }
    ui.painter().hline(
        left..=left + inner_width,
        header.max.y - 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    // 2. The rows: the pointer's row tinted, the chosen one on the selection colour; a rule under each but the last (the frame's).
    let last = list.len().saturating_sub(1);
    let mut row_top = header.max.y;
    for (index, cells) in rows.iter().enumerate() {
        let height = fit.heights[index];
        let band = Rect::from_min_size(Pos2::new(left, row_top), Vec2::new(inner_width, height));
        row_top += height;
        let response = ui.interact(band, ui.id().with(("worktree-row", index)), egui::Sense::click());
        gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::ListBoxOption);
        let selected = chosen == Some(index);
        let round = if index == last {
            CornerRadius {
                nw: 0,
                ne: 0,
                sw: 7,
                se: 7,
            }
        } else {
            CornerRadius::ZERO
        };
        if selected {
            ui.painter().rect_filled(band, round, d.selection);
        } else if response.hovered() {
            ui.painter().rect_filled(band, round, d.control_hover);
        }
        let ink = if selected { d.on_accent } else { d.label };
        // A cell's lines are centred in the row (`vertical-align: middle`): the path may take several, the others take one.
        let content = height - ROW_EXTRA;
        for (column, text) in cells.iter().enumerate() {
            let cell = Rect::from_min_max(
                Pos2::new(xs[column] + CELL_PAD_X, band.min.y),
                Pos2::new(xs[column + 1] - CELL_PAD_X, band.max.y),
            );
            let lines: Vec<&str> = if column == 0 {
                fit.path_lines[index].iter().map(String::as_str).collect()
            } else {
                vec![text.as_str()]
            };
            let block_top = band.min.y + 4.0 + (content - lines.len() as f32 * LINE_HEIGHT) / 2.0;
            for (n, line) in lines.iter().enumerate() {
                ui.painter().with_clip_rect(cell).text(
                    Pos2::new(
                        cell.min.x,
                        block_top + (n as f32 + 0.5) * LINE_HEIGHT + TEXT_NUDGE_Y,
                    ),
                    Align2::LEFT_CENTER,
                    line,
                    FontId::new(TD_FONT, weight_family(400)),
                    ink,
                );
            }
        }
        if index != last {
            ui.painter().hline(
                band.min.x..=band.max.x,
                band.max.y - 0.5,
                Stroke::new(1.0_f32, d.separator),
            );
        }
        let path = &list[index].path;
        tag(ui.ctx(), &response, Some(&format!("worktree-row:{path}")));
        name(ui.ctx(), &response, &cells.join(" "));
        if response.clicked() {
            actions.push(Action::Pick(path.clone()));
        }
        if gx_ui_kit::widgets::click::double_clicked_here(&response) {
            actions.push(Action::OpenPath(path.clone()));
        }
    }
    // 3. The frame over the rows.
    ui.painter().rect_stroke(
        table,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, d.separator),
        StrokeKind::Inside,
    );
}

/// The row under the table: a rule, then "Open selected" and "Delete selected" 8 px apart.
fn draw_inline_row(
    ui: &mut Ui,
    top_left: Pos2,
    list: &[Worktree],
    chosen: Option<usize>,
    busy: bool,
    actions: &mut Vec<Action>,
) {
    let d = Design::of(ui.visuals().dark_mode);
    ui.painter().hline(
        top_left.x..=top_left.x + CONTENT_WIDTH,
        top_left.y + 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    let buttons: [(&str, &str, Tone, bool, &str, Action); 2] = [
        (
            "Open selected",
            "folder-search",
            Tone::Default,
            chosen.is_some(),
            "worktree-open",
            Action::OpenPath(chosen.map(|i| list[i].path.clone()).unwrap_or_default()),
        ),
        (
            "Delete selected",
            "delete-file",
            Tone::Danger,
            delete_enabled(chosen, busy),
            "worktree-delete",
            Action::Delete,
        ),
    ];
    let mut left = top_left.x;
    for (label, icon, tone, enabled, id, action) in buttons {
        let spec = action_spec(label, Some(icon), tone, enabled, id);
        let width = gx_ui_kit::widgets::native::button_auto_width(ui, &spec);
        let rect = Rect::from_min_size(
            Pos2::new(left, top_left.y + INLINE_BUTTONS_DY),
            Vec2::new(width, BUTTON_HEIGHT),
        );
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
            actions.push(action);
        }
        left += width + BUTTON_GAP;
    }
}

/// The footer's leading buttons: "Create…" and "Prune deleted worktrees" (`DialogButtons leading`), 8 px apart from the footer's left.
fn draw_footer(ui: &mut Ui, strip: Rect, busy: bool, actions: &mut Vec<Action>) {
    let buttons: [(&str, Option<&str>, bool, &str, Action); 2] = [
        (
            "Create…",
            Some("file-status-added"),
            true,
            "worktree-create",
            Action::Create,
        ),
        (
            "Prune deleted worktrees",
            None,
            !busy,
            "worktree-prune",
            Action::Prune,
        ),
    ];
    let mut left = strip.min.x;
    for (label, icon, enabled, id, action) in buttons {
        let spec = action_spec(label, icon, Tone::Default, enabled, id);
        let width = gx_ui_kit::widgets::native::button_auto_width(ui, &spec);
        let rect = Rect::from_min_size(Pos2::new(left, strip.min.y), Vec2::new(width, BUTTON_HEIGHT));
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
            actions.push(action);
        }
        left += width + BUTTON_GAP;
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// the Create worktree sheet
// ---------------------------------------------------------------------------------------------------------------------------------

/// The sheet's fields and what is going on.
#[derive(Clone, Debug)]
pub struct CreateState {
    mode: Mode,
    branch: String,
    new_branch: String,
    directory: String,
    run: Run,
    /// Git's words, in the red box.
    error: Option<String>,
    /// The first frames: the first enabled box asks for the keyboard until it has it (`autoFocus`).
    opening: bool,
}

impl Default for CreateState {
    fn default() -> Self {
        Self::new()
    }
}

impl CreateState {
    /// A sheet just opened: an existing branch, the boxes empty, the first one asking for the keyboard.
    pub fn new() -> Self {
        Self {
            mode: Mode::Existing,
            branch: String::new(),
            new_branch: String::new(),
            directory: String::new(),
            run: Run::default(),
            error: None,
            opening: true,
        }
    }

    /// The folder the "Browse" button picked goes into the directory box (`None`: the picker was cancelled, nothing changes).
    pub fn deliver_folder(&mut self, path: Option<String>) {
        if let Some(path) = path {
            self.directory = path;
        }
    }
}

/// Draws the Create worktree sheet (if open) and sends what it was asked to do. The sheet closes by Cancel, Escape, the close control or a
/// successful creation.
pub fn show_create(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<CreateState>,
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
    let can = can_create(st.mode, &st.branch, &st.new_branch, &st.directory) && !busy;
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Create the new worktree",
            test_id: "dialog-ok",
            primary: true,
            enabled: can,
        },
    ];
    let spec = SheetSpec {
        test_id: SHEET_ID,
        title: "Create worktree",
        icon: "worktree",
        tint: Tint::Accent,
        width: SHEET_WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: true,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw_create(ui, &mut st, out));
    // 2. Cancel, Escape and the close control close it; Create and Enter send it.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return;
    }
    if (pressed == Some("dialog-ok") || outcome.enter) && can {
        st.error = None;
        out.push(Intent::Run {
            id: "repoTools.git".to_owned(),
            params: create_params(st.mode, &st.branch, &st.new_branch, &st.directory),
            repo: Some(session.0),
        });
        st.run.start(view, session);
    }
    *slot = Some(st);
}

/// The group, the two named boxes, the directory row and git's words.
fn draw_create(ui: &mut Ui, st: &mut CreateState, out: &mut Vec<Intent>) {
    let origin = ui.cursor().min;
    let at = |y: f32| Pos2::new(origin.x, origin.y + y);
    let wide = SHEET_BODY_WIDTH;
    // 1. The group: its rule and legend, then the two radios 4 px apart.
    group_head(ui, at(0.0), wide, "What to checkout:", "worktree-group");
    let mut y = GROUP_HEAD;
    let modes = [
        (
            Mode::Existing,
            "Checkout an existing branch:",
            "worktree-mode-existing",
        ),
        (
            Mode::New,
            "Create a new branch (from current commit):",
            "worktree-mode-new",
        ),
    ];
    for (mode, label, id) in modes {
        let (pressed, _) = radio(ui, at(y), label, st.mode == mode, id);
        if pressed {
            st.mode = mode;
            // The box of the radio chosen takes the keyboard (the original leaves it where it was; a disabled box cannot keep it).
            st.opening = true;
        }
        y += CHOICE_ROW + 4.0;
    }
    y -= 4.0;
    // 2. "Branch" and "New branch": a caption above a 24 px box, the one of the other radio disabled.
    let existing = st.mode == Mode::Existing;
    let named: [(&str, &str, bool, bool); 2] = [
        ("Branch", "worktree-branch", existing, true),
        ("New branch", "worktree-new-branch", !existing, false),
    ];
    for (label, id, enabled, first) in named {
        caption(ui, at(y), wide, label);
        let rect = Rect::from_min_size(at(y + CAPTION_LINE + CAPTION_GAP), Vec2::new(wide, FIELD_HEIGHT));
        let text = if first { &mut st.branch } else { &mut st.new_branch };
        let response = text_box(ui, rect, text, enabled, Some(id));
        // The box of the chosen radio asks for the keyboard until it has it (`autoFocus` of the first enabled box).
        if enabled && st.opening {
            if response.has_focus() {
                st.opening = false;
            } else {
                response.request_focus();
            }
        }
        y += CAPTION_LINE + CAPTION_GAP + FIELD_HEIGHT;
    }
    // 3. The group ends; the directory row follows 4 px of margin and the body's 12 px gap later.
    y += 4.0 + BODY_GAP;
    caption(ui, at(y), wide, "New worktree directory");
    let row_top = y + CAPTION_LINE + CAPTION_GAP;
    // "Browse" is as wide as its label and padding; the box takes the rest of the row less 6 px.
    let browse_spec = action_spec("Browse", None, Tone::Default, true, "worktree-browse");
    let browse_width = gx_ui_kit::widgets::native::button_auto_width(ui, &browse_spec);
    let box_rect = Rect::from_min_size(
        at(row_top + (BROWSE_HEIGHT - FIELD_HEIGHT) / 2.0),
        Vec2::new(wide - 6.0 - browse_width, FIELD_HEIGHT),
    );
    text_box(ui, box_rect, &mut st.directory, true, Some("worktree-directory"));
    let browse = Rect::from_min_size(
        Pos2::new(origin.x + wide - browse_width, origin.y + row_top),
        Vec2::new(browse_width, BROWSE_HEIGHT),
    );
    if dialog_button(ui, browse, "Browse", None, Tone::Default, true, "worktree-browse") {
        out.push(Intent::Browse {
            field: BrowseField::WorktreeDirectory,
        });
    }
    y = row_top + BROWSE_HEIGHT;
    // 4. The operation's words (`OperationDialog`'s `ErrorBox`).
    let height = error_box(ui, at(y + BODY_GAP), wide, st.error.as_deref());
    if height > 0.0 {
        y += BODY_GAP + height;
    }
    ui.allocate_space(Vec2::new(wide, y));
}

/// The directory row is as high as its button.
const BROWSE_HEIGHT: f32 = 32.0;

#[cfg(test)]
mod tests {
    use super::*;

    /// `pick(index === 0, "main", "linked")`: the first worktree git lists is the main one, whatever else is true of it.
    #[test]
    fn the_first_worktree_is_main_and_the_others_linked() {
        assert_eq!(type_text(0), "main");
        assert_eq!(type_text(1), "linked");
        assert_eq!(type_text(7), "linked");
    }

    /// `orElse(worktree.branch, "(detached)")`: no branch reads "(detached)"; a branch name is shown as it is.
    #[test]
    fn a_worktree_on_no_branch_reads_detached() {
        assert_eq!(branch_text(None), "(detached)");
        assert_eq!(branch_text(Some("early")), "early");
    }

    /// `shortId(objectId, 10)`: ten characters of the commit; a worktree git gave no commit for shows nothing.
    #[test]
    fn the_commit_is_cut_to_ten_characters() {
        assert_eq!(short_head(Some("0123456789abcdef0123")), "0123456789");
        assert_eq!(short_head(Some("abc")), "abc");
        assert_eq!(short_head(None), "");
    }

    /// `anyOf(current === undefined, isMain, busy.isBusy)` disables Delete: nothing chosen, the main worktree, or an operation going.
    #[test]
    fn delete_waits_for_a_linked_worktree_and_an_idle_dialog() {
        assert!(!delete_enabled(None, false));
        assert!(!delete_enabled(Some(0), false));
        assert!(delete_enabled(Some(1), false));
        assert!(delete_enabled(Some(3), false));
        assert!(!delete_enabled(Some(1), true));
    }

    /// The question names the worktree's path and its OK button the action; the dialog never forces the removal.
    #[test]
    fn delete_asks_first_and_never_forces() {
        let q = delete_question("/work/early-wt");
        assert_eq!(q.question, "Delete this worktree?");
        assert_eq!(
            q.message,
            "The worktree at /work/early-wt is removed. This cannot be undone."
        );
        assert_eq!(q.ok_label, "Delete Worktree");
        assert!(q.danger);
        assert_eq!(
            remove_params("/work/early-wt"),
            json!({ "action": "removeWorktree", "path": "/work/early-wt" })
        );
        assert_eq!(prune_params(), json!({ "action": "pruneWorktrees" }));
    }

    /// `okDisabled`: a directory is always needed; then the existing branch as typed, or the new one trimmed, by the radio chosen.
    #[test]
    fn create_waits_for_a_directory_and_the_name_of_the_chosen_radio() {
        // 1. Nothing typed.
        assert!(!can_create(Mode::Existing, "", "", ""));
        // 2. An existing branch needs the Branch box (not trimmed: blanks count as typed), not the New branch one.
        assert!(can_create(Mode::Existing, "early", "", "/work/wt"));
        assert!(!can_create(Mode::Existing, "", "fresh", "/work/wt"));
        assert!(can_create(Mode::Existing, " ", "", "/work/wt"));
        // 3. A new branch needs the New branch box, trimmed, not the Branch one.
        assert!(can_create(Mode::New, "", "fresh", "/work/wt"));
        assert!(!can_create(Mode::New, "early", "  ", "/work/wt"));
        // 4. The directory is trimmed too.
        assert!(!can_create(Mode::Existing, "early", "", "   "));
    }

    /// `addWorktree(directory.trim(), branch, newBranch)`: the branch box goes as typed in both modes; the new branch only in its own.
    #[test]
    fn the_command_carries_the_branch_as_typed_and_the_new_branch_in_its_mode_only() {
        assert_eq!(
            create_params(Mode::Existing, "early", "ignored", " /work/wt "),
            json!({ "action": "addWorktree", "path": "/work/wt", "branch": "early" })
        );
        assert_eq!(
            create_params(Mode::New, "", " fresh ", "/work/wt"),
            json!({ "action": "addWorktree", "path": "/work/wt", "branch": "", "newBranch": "fresh" })
        );
    }

    /// The table is as high as its frame, the header and its rows: Chromium gave 102.47 for three one-line rows and 153.09 for three rows
    /// whose paths wrap onto two lines (42.75 each).
    #[test]
    fn the_table_is_as_high_as_chromium_measured() {
        let one = row_height(1);
        let two = row_height(2);
        assert!((one - 25.88).abs() < 0.01 && (two - 42.75).abs() < 0.01);
        assert!((table_height(&[one; 3]) - 102.47).abs() < 0.02);
        assert!((table_height(&[two; 3]) - 153.09).abs() < 0.02);
        assert!((table_height(&[]) - 24.84).abs() < 0.02);
    }

    /// A path may break after a `/` or a `-` and nowhere else; the pieces put back together are the path.
    #[test]
    fn a_path_breaks_after_a_slash_or_a_hyphen() {
        assert_eq!(pieces_of("/work/early-wt"), ["/", "work/", "early-", "wt"]);
        assert_eq!(pieces_of("plain"), ["plain"]);
        assert!(pieces_of("").is_empty());
        let path = "/private/var/x4/gitext-e2e-14803-0/loose-wt/";
        assert_eq!(pieces_of(path).concat(), path);
    }

    /// Lines are filled as far as the width allows; a piece wider than the cell has a line of its own.
    #[test]
    fn lines_are_filled_greedily() {
        assert_eq!(line_breaks(&[30.0, 30.0, 30.0], 100.0), [3]);
        assert_eq!(line_breaks(&[30.0, 30.0, 30.0, 30.0], 100.0), [3, 1]);
        assert_eq!(line_breaks(&[60.0, 60.0, 60.0], 100.0), [1, 1, 1]);
        assert_eq!(line_breaks(&[150.0, 10.0], 100.0), [1, 1]);
        assert!(line_breaks(&[], 100.0).is_empty());
    }

    /// The columns as Chromium laid out three rows whose paths are long (path 510.08, type 50.64, branch 80.48, SHA-1 91.8 in 733 px): the
    /// columns that cannot wrap keep their width and the path takes the rest; with room to spare everything grows in proportion.
    #[test]
    fn columns_that_cannot_wrap_keep_their_width_and_the_path_takes_the_rest() {
        let widths = shrink_columns([140.0, 50.64, 80.48, 91.8], [690.0, 50.64, 80.48, 91.8], 733.0);
        assert!((widths[1] - 50.64).abs() < 0.01);
        assert!((widths[2] - 80.48).abs() < 0.01);
        assert!((widths[3] - 91.8).abs() < 0.01);
        assert!((widths.iter().sum::<f32>() - 733.0).abs() < 0.01);
        assert!((widths[0] - 510.08).abs() < 0.01);
        // Room to spare: the widths of the measured short table (201 + 56 + 81 + 92 wide) grow by the same share to fill 733.
        let wide = shrink_columns([100.0, 56.0, 81.0, 92.0], [201.0, 56.0, 81.0, 92.0], 733.0);
        assert!((wide.iter().sum::<f32>() - 733.0).abs() < 0.01);
        assert!((wide[0] / wide[1] - 201.0 / 56.0).abs() < 0.001);
        // Too narrow for the narrowest: they keep their narrowest widths (the table is cut at the body's edge).
        let cut = shrink_columns([400.0, 100.0, 100.0, 100.0], [900.0, 100.0, 100.0, 100.0], 600.0);
        assert_eq!(cut, [400.0, 100.0, 100.0, 100.0]);
    }
}
