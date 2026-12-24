//! The Compare dialog (spec: `dialogs/history-dialogs.tsx` `CompareDialog` / `resolveBase`, `styles.css` and `mac.css` `.compare-header`,
//! `.compare-side*`): a 1040 × 680 panel "Diff" (the diff glyph). Its header holds two sides, "BASE" tinted like a removed line and
//! "COMPARE" tinted like an added one, each a box for a commit hash, branch or tag and the commit's summary card with "Choose…";
//! between them a "⇄" button swaps the two boxes. Under the header the files that differ sit in a list on the left and the chosen
//! file's diff on the right, with a splitter between them (`minFirst` 160, `minSecond` 240; the width is remembered as
//! `compare.listWidth`, 300 at first). The footer has "Compare to merge base" on the left and "Close" on the right; Enter and Escape
//! close it too (`onSubmit={props.onClose}`).
//!
//! The files are the ones that differ between BASE and COMPARE as commits (`getFilesBetween(base, to)`): each box is resolved by core
//! (`revisions.resolve`, one answer slot per box so two lookups never replace each other) and nothing is asked until both name a
//! commit. With "Compare to merge base" ticked BASE is replaced by the merge base of the two (`getMergeBase(from, to) ?? from`).
//!
//! Entry: the grid menu's Compare ▸ "Compare selected commits", "Compare with current branch" and "Compare to working directory"
//! (HEAD, as the original), and the Compare to branch sheet's "Compare" (P7-03d).
//!
//! Deviations (recorded in `parity/STATUS.md`): the original is resizable and not modal (`resizable`, `modal={false}`), the kit's
//! panel is modal and fixed in size; while the list is loading the original draws skeleton rows, here the list is blank; the viewer
//! shows the unified diff only and does not remember the context count (`diff.options`).

use egui::{Align2, Context, CornerRadius, FontId, Pos2, Rect, Sense, Ui, Vec2};
use gx_feature_files::{FilesState, Output, Request};
use gx_feature_revisions::{MergeBaseAnswer, RevisionsState};
use gx_feature_ui_prefs::UiPrefsState;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice, text_box_hinted, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{button_auto_width, native_button_at, NativeButton, Tone, DIALOG_LABEL_DY};
use gx_ui_kit::widgets::panel::{show_panel_with_footer, PanelSpec};
use gx_ui_kit::widgets::sheet::{FooterButton, BUTTON_HEIGHT};
use serde_json::{json, Value};

use crate::branch_dialogs::{card_metrics, draw_card_as, lookup_answer_in, CardIds, Lookup};
use crate::choose_commit_dialog::{self, Chooser};
use crate::commit_model::patch_summary;
use crate::diff_tab::{
    file_list, prepare_list, put, viewer_toolbar, DiffState, Entry, ListIds, HINT_SIZE, TOOLBAR_HEIGHT,
    TOOLBAR_PAD,
};
use crate::file_rows::Stats;
use crate::splits::{clamp_first, column_splitter};
use crate::Intent;

/// The panel's size (`width={1040} height={680}`).
pub const WIDTH: f32 = 1040.0;
pub const HEIGHT: f32 = 680.0;
/// `.ui-dialog-body { padding: 12px }`.
const PAD: f32 = 12.0;
/// `.compare-header { gap: 10px; margin-bottom: 6px }`.
const HEADER_GAP: f32 = 10.0;
const HEADER_MARGIN: f32 = 6.0;
/// `.compare-side { padding: 4px 6px; border-radius: 2px }`.
const SIDE_PAD_X: f32 = 6.0;
const SIDE_PAD_Y: f32 = 4.0;
const SIDE_RADIUS: u8 = 2;
/// The label's line: the 13 px body text's `line-height: 1.35`.
const LABEL_LINE: f32 = 17.55;
/// `.compare-side strong { font-size: 11px }`.
const LABEL_FONT: f32 = 11.0;
/// The list column's limits (`minFirst={160} minSecond={240}`) and the width before anything was remembered
/// (`usePersistedState("compare.listWidth", 300)`).
const LIST_MIN: f32 = 160.0;
const VIEWER_MIN: f32 = 240.0;
const LIST_DEFAULT: f32 = 300.0;
/// What the boxes say while they are empty.
const BOX_HINT: &str = "Commit hash, branch or tag";
/// The swap button's name (the original's label is the text "⇄"; the bundled font has no such glyph, so the two arrows are drawn) and
/// its width: the glyph, the 15 px padding at each side and the border.
const SWAP: &str = "⇄";
const SWAP_WIDTH: f32 = 44.0;
/// The two arrows: half the shaft's length, their distance from the middle line, the head's length and half-height, the stroke.
const ARROW_HALF: f32 = 6.5;
const ARROW_GAP: f32 = 3.0;
const ARROW_HEAD: f32 = 3.0;
const ARROW_FLARE: f32 = 2.5;
const ARROW_STROKE: f32 = 1.4;
/// The node ids of the file list's parts.
const FILE_LIST: ListIds = ListIds {
    list: "compare-files",
    tree: "compare-files-tree",
    filter: "compare-file-filter",
    row: "compare-file-row",
    folder: "compare-folder-row",
    stat: "compare-file-stat",
    empty: "compare-files-empty",
    summary: "compare-files-summary",
    group_by: "compare-files-group-by",
    group_menu: "compare-group-menu",
    salt: "compare-filter",
    pref: "compare.files",
};
/// The node ids of each side's card.
const BASE_CARD: CardIds = CardIds {
    summary: "compare-first-summary",
    meta: "compare-first-summary-meta",
    choose: "compare-first-choose",
};
const COMPARE_CARD: CardIds = CardIds {
    summary: "compare-second-summary",
    meta: "compare-second-summary-meta",
    choose: "compare-second-choose",
};

/// The two sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The first box: what the second is compared against.
    Base,
    /// The second box.
    Compare,
}

impl Side {
    /// The core resolve slot of the side's box.
    fn slot(self) -> &'static str {
        match self {
            Side::Base => "base",
            Side::Compare => "compare",
        }
    }
}

/// The revision the diff starts from (`resolveBase`): BASE as it is, or with the box ticked the merge base of the two, which is BASE
/// again when they have none. `None` while the merge base is still being looked up (`answer` is the last one core gave).
pub fn base_of(
    from: &str,
    to: &str,
    use_merge_base: bool,
    answer: Option<&MergeBaseAnswer>,
) -> Option<String> {
    // 1. Without the box nothing is looked up.
    if !use_merge_base {
        return Some(from.to_owned());
    }
    // 2. Only an answer for exactly these two revisions counts; the box's own pair is looked up again when it changes.
    let answer = answer.filter(|a| a.first == from && a.second == to)?;
    Some(answer.object_id.clone().unwrap_or_else(|| from.to_owned()))
}

/// The `files.read` request for the files that differ between two revisions.
pub fn files_request(base: &str, to: &str) -> Value {
    json!({ "kind": "filesBetween", "from": base, "to": to })
}

/// The `files.read` request for one file's diff between two revisions.
pub fn diff_request(base: &str, to: &str, path: &str, context: u32) -> Value {
    json!({ "kind": "diffBetween", "from": base, "to": to, "path": path, "contextLines": context })
}

/// The sentence for a list with no rows: blank while a side is still resolving or the files are on their way (the original draws
/// skeleton rows, never "No differences." for a list that has not come), the reason when git refused, else "No differences.".
pub fn empty_words(waiting: bool, answer: Option<Result<(), &str>>) -> String {
    match (waiting, answer) {
        (true, _) | (false, None) => String::new(),
        (false, Some(Err(error))) => format!("Couldn't list the files: {error}"),
        (false, Some(Ok(()))) => "No differences.".to_owned(),
    }
}

/// The list column's width kept inside its limits.
pub fn clamp_list_width(size: f32, total: f32) -> f32 {
    clamp_first(size, total, LIST_MIN, VIEWER_MIN)
}

/// The width the list column was remembered at (`compare.listWidth`): a positive number, rounded; anything else is the default.
pub fn remembered_width(stored: Option<&Value>) -> f32 {
    stored
        .and_then(Value::as_f64)
        .filter(|n| *n > 0.0 && n.is_finite())
        .map_or(LIST_DEFAULT, |n| (n as f32).round())
}

/// The dialog's own state: the two boxes, the merge-base box, the list and the viewer, and what has been asked of core.
#[derive(Clone, Debug)]
pub struct CompareState {
    first: String,
    second: String,
    merge_base: bool,
    /// The file list's filter, the chosen file and the context count.
    files: DiffState,
    list_width: f32,
    resize: Option<f32>,
    base_lookup: Lookup,
    compare_lookup: Lookup,
    /// The "Choose…" panel, and the box it fills.
    chooser: Option<Chooser>,
    chooser_side: Side,
    /// The first frame reads what was remembered.
    started: bool,
    /// What was last asked: the merge base of a pair, the files of a base and a commit, and one file's diff.
    merge_base_key: Option<String>,
    files_key: Option<String>,
    patch_key: Option<String>,
}

impl CompareState {
    /// The dialog for two revisions, BASE first (`first`, `second`), the merge-base box unticked.
    pub fn new(first: String, second: String) -> Self {
        Self {
            base_lookup: Lookup::in_slot(&first, Side::Base.slot()),
            compare_lookup: Lookup::in_slot(&second, Side::Compare.slot()),
            first,
            second,
            merge_base: false,
            files: DiffState::default(),
            list_width: LIST_DEFAULT,
            resize: None,
            chooser: None,
            chooser_side: Side::Base,
            started: false,
            merge_base_key: None,
            files_key: None,
            patch_key: None,
        }
    }

    /// The swap button: each box takes the other's text (`setFirst(second); setSecond(first)`).
    pub fn swap(&mut self) {
        std::mem::swap(&mut self.first, &mut self.second);
    }

    /// The text of a side's box.
    pub fn text(&self, side: Side) -> &str {
        match side {
            Side::Base => &self.first,
            Side::Compare => &self.second,
        }
    }

    /// Whether "Compare to merge base" is ticked.
    pub fn merge_base_ticked(&self) -> bool {
        self.merge_base
    }
}

/// A `files.read` intent.
fn read(session: SessionId, request: Value) -> Intent {
    Intent::Run {
        id: "files.read".into(),
        params: json!({ "request": request }),
        repo: Some(session.0),
    }
}

/// What the repository has told the dialog this frame.
struct Facts {
    base_card: crate::branch_dialogs::Card,
    compare_card: crate::branch_dialogs::Card,
    entries: Vec<Entry>,
    empty: String,
    patch: Option<String>,
}

/// The files the last `filesBetween` answered for exactly this pair: the rows, and the list's sentence for when there are none.
fn files_of(
    view: &ReadView<'_>,
    session: SessionId,
    pair: Option<(&str, &str)>,
    waiting: bool,
) -> (Vec<Entry>, String) {
    let answer = pair.and_then(|(from, to)| {
        view.session::<FilesState>(session)
            .and_then(|s| s.answer("filesBetween"))
            .filter(
                |a| matches!(&a.request, Request::FilesBetween { from: f, to: t } if f == from && t == to),
            )
    });
    match answer.map(|a| &a.result) {
        Some(Ok(Output::Files(files))) => (
            files.iter().map(Entry::of).collect(),
            empty_words(waiting, Some(Ok(()))),
        ),
        Some(Err(error)) => (Vec::new(), empty_words(waiting, Some(Err(error.as_str())))),
        _ => (Vec::new(), empty_words(waiting, None)),
    }
}

/// The chosen file's patch, when the answer is the one for this pair and file.
fn patch_of(
    view: &ReadView<'_>,
    session: SessionId,
    pair: Option<(&str, &str)>,
    path: Option<&str>,
) -> Option<String> {
    let ((from, to), path) = (pair?, path?);
    let answer = view
        .session::<FilesState>(session)
        .and_then(|s| s.answer("diffBetween"))?;
    let current = matches!(
        &answer.request,
        Request::DiffBetween { from: f, to: t, path: p, .. } if f == from && t == to && p == path
    );
    match (&answer.result, current) {
        (Ok(Output::Patch(text)), true) => Some(text.text.clone()),
        _ => None,
    }
}

/// Draws the dialog (if open) and sends what it was asked to do.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<CompareState>,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    // 1. The first frame: the width the list was left at.
    if !st.started {
        st.started = true;
        let prefs = view.slice::<UiPrefsState>();
        st.list_width = remembered_width(prefs.and_then(|p| p.get("compare.listWidth")));
    }
    // 2. The chooser, when it is open, is drawn first so that it takes Escape and Enter before the panel does; a pick fills its box.
    if let Some(id) = choose_commit_dialog::show(ctx, view, session, &mut st.chooser, out) {
        match st.chooser_side {
            Side::Base => st.first = id,
            Side::Compare => st.second = id,
        }
    }
    // 3. Each box's text is resolved 150 ms after the last keystroke, in the box's own slot.
    let (first, second) = (st.first.clone(), st.second.clone());
    st.base_lookup.step(ctx, session, &first, out);
    st.compare_lookup.step(ctx, session, &second, out);
    let (base_card, from) = lookup_answer_in(view, session, Side::Base.slot(), &first);
    let (compare_card, to) = lookup_answer_in(view, session, Side::Compare.slot(), &second);
    // 4. With the merge-base box ticked, the merge base of the pair is asked for once per pair; the diff starts from it.
    let revisions = view.session::<RevisionsState>(session);
    let pair = from.as_deref().zip(to.as_deref());
    if let (true, Some((f, t))) = (st.merge_base, pair) {
        let key = format!("{f}|{t}");
        if st.merge_base_key.as_deref() != Some(&key) {
            st.merge_base_key = Some(key);
            out.push(Intent::Run {
                id: "revisions.mergeBase".to_owned(),
                params: json!({ "first": f, "second": t }),
                repo: Some(session.0),
            });
        }
    }
    let base = pair.and_then(|(f, t)| {
        base_of(
            f,
            t,
            st.merge_base,
            revisions.and_then(RevisionsState::merge_base),
        )
    });
    // 5. The files between the base and the commit are asked for once per pair, the diff once per file and context count.
    let range = base.as_deref().zip(to.as_deref());
    let files_key = range.map(|(b, t)| format!("{b}|{t}"));
    if st.files_key != files_key {
        st.files_key = files_key;
        st.patch_key = None;
        if let Some((b, t)) = range {
            out.push(read(session, files_request(b, t)));
        }
    }
    let waiting = range.is_none() || from.is_none() || to.is_none();
    let (entries, empty) = files_of(view, session, range, waiting);
    // 5b. A chosen file that the new list does not hold is let go (`items.find(selectedKeys.has)`): only once the list has come.
    if !entries.is_empty()
        && st
            .files
            .selected
            .as_ref()
            .is_some_and(|s| !entries.iter().any(|e| &e.name == s))
    {
        st.files.selected = None;
    }
    if let (Some((b, t)), Some(path)) = (range, st.files.selected.clone()) {
        let wanted = format!("{b}|{t}|{path}|{}", st.files.context);
        if st.patch_key.as_deref() != Some(&wanted) {
            st.patch_key = Some(wanted);
            out.push(read(session, diff_request(b, t, &path, st.files.context)));
        }
    }
    let facts = Facts {
        base_card,
        compare_card,
        patch: patch_of(view, session, range, st.files.selected.as_deref()),
        entries,
        empty,
    };
    // 6. The panel: only a Close button, which Enter and Escape press too; the footer's leading box is "Compare to merge base".
    let buttons = [FooterButton {
        label: "Close",
        test_id: "dialog-ok",
        primary: true,
        enabled: true,
    }];
    let spec = PanelSpec {
        test_id: "compare-dialog",
        title: "Diff",
        icon: "diff",
        width: WIDTH,
        height: HEIGHT,
        buttons: &buttons,
        // The chooser was drawn first above: while it is open it has taken Escape and Enter, so the panel finds none this frame.
        keys: true,
        plain_body: true,
        footer_strip: Some(BUTTON_HEIGHT),
        over_dialog: false,
        covered: false,
    };
    prepare_list(ctx, view, &mut st.files, &FILE_LIST, out);
    let ticked = st.merge_base;
    let mut toggled = false;
    let outcome = show_panel_with_footer(
        ctx,
        &spec,
        |ui| draw(ui, &mut st, &facts, out),
        |ui, rect| {
            // The strip is the button row's height; the box is centred in it, 16 px from the panel's inner edge.
            let top = rect.min.y + (rect.height() - crate::operation_dialog::CHOICE_ROW) / 2.0;
            toggled = choice(
                ui,
                Pos2::new(rect.min.x, top),
                "Compare to merge base",
                ticked,
                false,
                "compare-merge-base",
            )
            .clicked();
        },
    );
    if toggled {
        st.merge_base = !st.merge_base;
    }
    // 7. Close, Escape, Enter and the close control close it.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-ok") || outcome.escape || outcome.enter || outcome.close {
        return;
    }
    *slot = Some(st);
}

/// The body: the header, then the list and the viewer under it.
fn draw(ui: &mut Ui, st: &mut CompareState, facts: &Facts, out: &mut Vec<Intent>) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let page = ui.max_rect().shrink(PAD);
    // 1. The header: BASE, the swap button, COMPARE; the sides are as wide as each other and the button takes what it needs.
    let swap_spec = NativeButton {
        label: None,
        width: Some(SWAP_WIDTH),
        tone: Tone::Default,
        height: BUTTON_HEIGHT,
        font_size: 14.0,
        padding_x: 15.0,
        label_dy: DIALOG_LABEL_DY,
        test_id: Some("compare-swap"),
        ..NativeButton::default()
    };
    let swap_width = button_auto_width(ui, &swap_spec);
    let side_width = (page.width() - 2.0 * HEADER_GAP - swap_width) / 2.0;
    let base_rect = Rect::from_min_size(page.min, Vec2::new(side_width, side_height(&facts.base_card)));
    let swap_rect = Rect::from_min_size(
        Pos2::new(base_rect.max.x + HEADER_GAP, page.min.y),
        Vec2::new(swap_width, BUTTON_HEIGHT),
    );
    let compare_rect = Rect::from_min_size(
        Pos2::new(swap_rect.max.x + HEADER_GAP, page.min.y),
        Vec2::new(side_width, side_height(&facts.compare_card)),
    );
    draw_side(ui, &d, st, Side::Base, base_rect, &facts.base_card);
    draw_side(ui, &d, st, Side::Compare, compare_rect, &facts.compare_card);
    let swap = native_button_at(ui, swap_rect, &swap_spec);
    name(ui.ctx(), &swap, SWAP);
    paint_swap_arrows(ui, swap_rect, d.label);
    if swap.clicked() {
        st.swap();
    }
    // 2. The split under the header.
    let header = base_rect.height().max(compare_rect.height()).max(BUTTON_HEIGHT);
    let split = Rect::from_min_max(
        Pos2::new(page.min.x, page.min.y + header + HEADER_MARGIN),
        page.max,
    );
    let width = clamp_list_width(st.resize.unwrap_or(st.list_width), split.width());
    let list = Rect::from_min_size(split.min, Vec2::new(width, split.height()));
    let line = Rect::from_min_size(list.right_top(), Vec2::new(1.0, split.height()));
    let viewer = Rect::from_min_max(line.right_top(), split.max);
    ui.painter().rect_filled(line, 0.0, d.separator);
    column_splitter(
        ui,
        &d,
        "compare-split",
        line,
        split,
        &mut st.list_width,
        &mut st.resize,
        (LIST_MIN, VIEWER_MIN),
        "compare.listWidth",
        out,
    );
    file_list(
        ui,
        &d,
        list,
        &facts.entries,
        // No counts here (the original asks for them in the Diff tab only).
        &Stats::new(),
        &facts.empty,
        &mut st.files,
        &FILE_LIST,
    );
    draw_viewer(ui, &d, st, viewer, facts);
}

/// The glyph of the swap button: an arrow to the right above an arrow to the left, centred in `rect`.
fn paint_swap_arrows(ui: &Ui, rect: Rect, colour: egui::Color32) {
    let stroke = egui::Stroke::new(ARROW_STROKE, colour);
    let middle = rect.center();
    // `direction` 1 points right, -1 points left; `dy` puts the arrow above or below the middle line.
    for (direction, dy) in [(1.0_f32, -ARROW_GAP), (-1.0, ARROW_GAP)] {
        let y = middle.y + dy;
        let tip = Pos2::new(middle.x + direction * ARROW_HALF, y);
        let tail = Pos2::new(middle.x - direction * ARROW_HALF, y);
        let back = tip.x - direction * ARROW_HEAD;
        ui.painter().line_segment([tail, tip], stroke);
        ui.painter()
            .line_segment([tip, Pos2::new(back, y - ARROW_FLARE)], stroke);
        ui.painter()
            .line_segment([tip, Pos2::new(back, y + ARROW_FLARE)], stroke);
    }
}

/// A side's height: padding, the label's line, the box and the card (which has the "Choose…" button).
fn side_height(card: &crate::branch_dialogs::Card) -> f32 {
    2.0 * SIDE_PAD_Y + LABEL_LINE + FIELD_HEIGHT + card_metrics(card, true).0
}

/// One side: its tint, the label, the box and the card.
fn draw_side(
    ui: &mut Ui,
    d: &Design,
    st: &mut CompareState,
    side: Side,
    rect: Rect,
    card: &crate::branch_dialogs::Card,
) {
    let (tint, label, id, card_ids, node) = match side {
        Side::Base => (
            d.danger_tint,
            "BASE",
            "compare-first",
            &BASE_CARD,
            "compare-side-base",
        ),
        Side::Compare => (
            d.success_tint,
            "COMPARE",
            "compare-second",
            &COMPARE_CARD,
            "compare-side-compare",
        ),
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(SIDE_RADIUS), tint);
    let side_node = ui.interact(rect, ui.id().with(node), Sense::hover());
    tag(ui.ctx(), &side_node, Some(node));
    name(ui.ctx(), &side_node, label);
    // 1. The label: 11 px, upper case, the secondary colour.
    let inner_x = rect.min.x + SIDE_PAD_X;
    let inner_width = rect.width() - 2.0 * SIDE_PAD_X;
    ui.painter().text(
        Pos2::new(inner_x, rect.min.y + SIDE_PAD_Y + LABEL_LINE / 2.0),
        Align2::LEFT_CENTER,
        label,
        FontId::new(LABEL_FONT, weight_family(700)),
        d.label_2,
    );
    // 2. The box, under the label's line; the text it holds is what the side compares.
    let box_top = rect.min.y + SIDE_PAD_Y + LABEL_LINE;
    let text = match side {
        Side::Base => &mut st.first,
        Side::Compare => &mut st.second,
    };
    text_box_hinted(
        ui,
        Rect::from_min_size(Pos2::new(inner_x, box_top), Vec2::new(inner_width, FIELD_HEIGHT)),
        text,
        true,
        Some(id),
        BOX_HINT,
    );
    // 3. The card, right under the box (`.commit-summary-card { margin: 0 }`); "Choose…" opens the chooser for this box.
    let (_, choose) = draw_card_as(
        ui,
        Pos2::new(inner_x, box_top + FIELD_HEIGHT),
        inner_width,
        card,
        true,
        card_ids,
    );
    if choose {
        st.chooser = Some(Chooser::new());
        st.chooser_side = side;
    }
}

/// The viewer: its toolbar, then the chosen file's diff or the hint.
fn draw_viewer(ui: &mut Ui, d: &Design, st: &mut CompareState, viewer: Rect, facts: &Facts) {
    let node = ui.interact(viewer, ui.id().with("compare-viewer"), Sense::hover());
    tag(ui.ctx(), &node, Some("compare-viewer"));
    viewer_toolbar(ui, d, viewer, TOOLBAR_PAD, 0.0, &mut st.files, None);
    let body = Rect::from_min_max(Pos2::new(viewer.min.x, viewer.min.y + TOOLBAR_HEIGHT), viewer.max);
    let hint = |ui: &Ui, text: &str| {
        put(
            ui,
            body.min.x + 12.0,
            body.min.y + 20.0,
            text,
            FontId::new(HINT_SIZE, weight_family(400)),
            d.label_2,
        );
    };
    match (&st.files.selected, &facts.patch) {
        (None, _) => hint(ui, "Select a file to see its diff."),
        (Some(_), None) => hint(ui, "Loading…"),
        (Some(path), Some(patch)) => {
            crate::file_viewer::draw(
                ui,
                d,
                body,
                &crate::file_viewer::Shown {
                    path,
                    status: None,
                    patch,
                    mode: crate::commit_patch::Mode::ReadOnly,
                    file_box: false,
                    discard: false,
                    busy: false,
                },
                &mut st.files.shown,
            );
            // The diff is a node that names the file and counts its lines, so a test and a screen reader can tell which one is shown.
            let node = ui.interact(body, ui.id().with("compare-patch"), Sense::hover());
            tag(ui.ctx(), &node, Some("compare-patch"));
            name(ui.ctx(), &node, &patch_summary(path, patch));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(first: &str, second: &str, found: Option<&str>) -> MergeBaseAnswer {
        MergeBaseAnswer {
            first: first.to_owned(),
            second: second.to_owned(),
            object_id: found.map(str::to_owned),
        }
    }

    /// `resolveBase`: without the box the diff starts from BASE as it is, whatever core last said about merge bases.
    #[test]
    fn without_the_box_the_base_is_the_first_commit() {
        assert_eq!(base_of("aaa", "bbb", false, None).as_deref(), Some("aaa"));
        let other = answer("aaa", "bbb", Some("ccc"));
        assert_eq!(base_of("aaa", "bbb", false, Some(&other)).as_deref(), Some("aaa"));
    }

    /// `getMergeBase(from, to) ?? from`: with the box the merge base replaces BASE, and BASE stays when the two share no history.
    #[test]
    fn with_the_box_the_base_is_the_merge_base_or_else_the_first_commit() {
        let found = answer("aaa", "bbb", Some("ccc"));
        assert_eq!(base_of("aaa", "bbb", true, Some(&found)).as_deref(), Some("ccc"));
        let none = answer("aaa", "bbb", None);
        assert_eq!(base_of("aaa", "bbb", true, Some(&none)).as_deref(), Some("aaa"));
    }

    /// The merge base is the answer for exactly this pair: before it comes, or when it is for another pair (the boxes were swapped), the
    /// diff waits instead of starting from a wrong base.
    #[test]
    fn the_diff_waits_for_the_merge_base_of_this_pair() {
        assert_eq!(base_of("aaa", "bbb", true, None), None);
        let swapped = answer("bbb", "aaa", Some("ccc"));
        assert_eq!(base_of("aaa", "bbb", true, Some(&swapped)), None);
    }

    /// `getFilesBetween(base, to)` and `getDiffBetween(base, to, path, options)`: the requests name the base first.
    #[test]
    fn the_requests_name_the_base_then_the_commit() {
        assert_eq!(
            files_request("aaa", "bbb"),
            json!({ "kind": "filesBetween", "from": "aaa", "to": "bbb" })
        );
        assert_eq!(
            diff_request("aaa", "bbb", "src/a.rs", 3),
            json!({ "kind": "diffBetween", "from": "aaa", "to": "bbb", "path": "src/a.rs", "contextLines": 3 })
        );
    }

    /// "Never 'No files.' while the list is still on its way": while a side resolves or the files are being read the list says nothing;
    /// "No differences." only for a list that came back empty; a refusal says why.
    #[test]
    fn the_list_says_no_differences_only_for_a_list_that_came_back_empty() {
        assert_eq!(empty_words(true, Some(Ok(()))), "");
        assert_eq!(empty_words(true, None), "");
        assert_eq!(empty_words(false, None), "");
        assert_eq!(empty_words(false, Some(Ok(()))), "No differences.");
        assert_eq!(
            empty_words(false, Some(Err("bad object"))),
            "Couldn't list the files: bad object"
        );
    }

    /// `minFirst={160} minSecond={240}`: the list keeps 160 px, the viewer 240 px and the splitter its 5; 300 px is where it starts.
    #[test]
    fn the_list_width_keeps_the_limits_and_starts_at_300() {
        assert_eq!(clamp_list_width(300.0, 1016.0), 300.0);
        assert_eq!(clamp_list_width(100.0, 1016.0), 160.0, "the list keeps 160 px");
        assert_eq!(
            clamp_list_width(900.0, 1016.0),
            1016.0 - 240.0 - 5.0,
            "the viewer keeps 240 px"
        );
        assert_eq!(
            clamp_list_width(300.0, 380.0),
            160.0,
            "a container too small for both keeps the list's minimum"
        );
        assert_eq!(remembered_width(None), 300.0);
        assert_eq!(remembered_width(Some(&json!(412.4))), 412.0);
        assert_eq!(
            remembered_width(Some(&json!(-3))),
            300.0,
            "a stored width must be positive"
        );
        assert_eq!(
            remembered_width(Some(&json!("wide"))),
            300.0,
            "a stored width must be a number"
        );
    }

    /// `setFirst(second); setSecond(first)`: the swap exchanges the two boxes and nothing else.
    #[test]
    fn swap_exchanges_the_two_boxes() {
        let mut st = CompareState::new("aaa".to_owned(), "bbb".to_owned());
        st.merge_base = true;
        st.swap();
        assert_eq!(st.text(Side::Base), "bbb");
        assert_eq!(st.text(Side::Compare), "aaa");
        assert!(st.merge_base_ticked(), "the merge-base box is not touched");
        st.swap();
        assert_eq!(st.text(Side::Base), "aaa");
    }

    /// The two boxes ask in their own slots, so neither lookup replaces the other's answer.
    #[test]
    fn each_side_asks_in_its_own_resolve_slot() {
        assert_ne!(Side::Base.slot(), Side::Compare.slot());
        assert!(!Side::Base.slot().is_empty() && !Side::Compare.slot().is_empty());
    }
}
