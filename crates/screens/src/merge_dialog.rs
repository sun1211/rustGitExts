//! The Merge branches dialog (spec: `dialogs/revision-dialogs.tsx` `MergeBranchDialog` / `renderAdvanced` / `getCurrentBranchLabel`,
//! `dialogs/pickers.tsx` `BranchSelector`, `dialogs/dialog-kit.tsx` `OperationDialog`, `styles.css` `.merge-advanced` / `.inline-row`,
//! `mac.css` `.merge-advanced` / `.inline-row`, `skins/mac.css` `.ui-groupbox`): a 560 px sheet "Merge branches" with a group "Merge" that
//! holds the branch selector, the current branch, the choice between a fast forward and a new merge commit, "Do not commit" and "Show
//! advanced options" with its panel (strategy, squash, unrelated histories, log messages, a message). "Merge" sends `history.merge`.
//!
//! Not built: the title icon is the pull menu's merge glyph (the original's `Merge` glyph is not in the icon set); the number box of
//! "Add log messages" is a text box that keeps digits only (no spinner arrows); while the operation runs the button is disabled instead of
//! showing a spinner; the toast "Stopped with conflicts…" that goes with the hand-over to the banner (there are no toasts yet).

use egui::{Context, FontId, Pos2, Rect, Ui, Vec2};
use gx_feature_refs::{Overview, RefsState};
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::tag;
use gx_ui_kit::widgets::form::{
    choice_enabled, choice_width, select_box, text_area, text_box_hinted, CHOICE_SIZE, FIELD_HEIGHT,
};
use gx_ui_kit::widgets::native::TEXT_NUDGE_Y;
use gx_ui_kit::widgets::popover_menu::{self, Entry, Lead, Row};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};
use serde_json::{json, Map, Value};

use crate::checkout_dialog::{Selector, Source};
use crate::operation_dialog::{
    caption, error_box, group_head, radio, Ended, Handing, Handover, Run, BODY_GAP, CAPTION_GAP,
    CAPTION_LINE, CHOICE_ROW, GROUP_HEAD, GROUP_MARGIN_BOTTOM, RADIO_GAP_Y,
};
use crate::Intent;

/// `MERGE_STRATEGIES`, in the original's order.
pub const STRATEGIES: [&str; 5] = ["resolve", "recursive", "octopus", "ours", "subtree"];
/// The strategy the select starts on (`useState("recursive")`).
const DEFAULT_STRATEGY: usize = 1;
/// The number box starts at 20 (`useState(20)`).
const DEFAULT_LOG_COUNT: &str = "20";

/// The sheet's width (`width={560}`) and the body inside its borders and 20 px sides.
const WIDTH: f32 = 560.0;
const BODY_WIDTH: f32 = WIDTH - 42.0;

/// `.ui-groupbox > .ui-checkbox { margin: 3px 0 }`: a checkbox directly in the group has 3 px above and below, which collapse between two.
const CHECK_MARGIN: f32 = 3.0;
/// `.merge-advanced`: `padding-left: 14px`, a 2 px rule and `margin-left: 2px` put the panel's content 18 px in; `gap: 4px` between its items.
const PANEL_INDENT: f32 = 2.0 + 2.0 + 14.0;
const PANEL_GAP: f32 = 4.0;
/// `.inline-row` on the mac skin: `margin: 4px 0` (the skin's `margin-top: 4px` is the same), a 1 px rule, 8 px of padding above its
/// 24 px content and 8 px between its items.
const INLINE_MARGIN: f32 = 4.0;
const INLINE_RULE: f32 = 1.0;
const INLINE_PAD: f32 = 8.0;
const INLINE_GAP: f32 = 8.0;
/// What an inline row takes in the panel: margin, rule, padding, the 24 px content and the margin under it.
const INLINE_ROW: f32 = INLINE_MARGIN + INLINE_RULE + INLINE_PAD + FIELD_HEIGHT + INLINE_MARGIN;
/// `rows={3}` of a `.ui-textarea` (13 px on a 1.4 line height = 18.2 px, 5 px of padding above and below, a 1 px border).
const MESSAGE_HEIGHT: f32 = 3.0 * 18.2 + 2.0 * 5.0 + 2.0;
/// `.ui-numberbox { width: 70px }`.
const NUMBER_WIDTH: f32 = 70.0;
/// `.ui-select { padding: 0 26px 0 8px }` and the 1 px borders: what a select adds to its widest option.
const SELECT_EXTRA: f32 = 8.0 + 26.0 + 2.0;

/// What the sheet sends: the original's `mergeBranch(branch, options)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    /// "Always create a new merge commit" (`noFastForward`).
    pub no_fast_forward: bool,
    pub no_commit: bool,
    /// "Show advanced options": only whether the panel shows; what it holds is sent either way, as the original does.
    pub advanced: bool,
    pub use_strategy: bool,
    /// Index into [`STRATEGIES`].
    pub strategy: usize,
    pub squash: bool,
    pub unrelated: bool,
    pub add_log: bool,
    /// The digits of the number box.
    pub log_count: String,
    pub use_message: bool,
    pub message: String,
}

impl Default for Form {
    /// The fields as the original starts them.
    fn default() -> Self {
        Self {
            no_fast_forward: false,
            no_commit: false,
            advanced: false,
            use_strategy: false,
            strategy: DEFAULT_STRATEGY,
            squash: false,
            unrelated: false,
            add_log: false,
            log_count: DEFAULT_LOG_COUNT.to_owned(),
            use_message: false,
            message: String::new(),
        }
    }
}

impl Form {
    /// The number the box holds: at least 1 (`min={1}`), 20 when it holds no number.
    pub fn log_number(&self) -> i64 {
        self.log_count.trim().parse::<i64>().map_or(20, |n| n.max(1))
    }
}

/// Whether the Merge button can be pressed: a branch typed that git cannot read as an option or a line break (core refuses those without
/// starting git, and the shell shows nothing of a refusal).
pub fn can_merge(branch: &str) -> bool {
    let name = branch.trim();
    !name.is_empty() && !branch.starts_with('-') && !branch.contains(['\n', '\r', '\0'])
}

/// The parameters of `history.merge` for what was typed (`submit`).
pub fn merge_params(branch: &str, form: &Form) -> Value {
    // 1. The four switches the original always sends.
    let mut options = Map::new();
    options.insert("allowFastForward".to_owned(), json!(!form.no_fast_forward));
    options.insert("squash".to_owned(), json!(form.squash));
    options.insert("noCommit".to_owned(), json!(form.no_commit));
    options.insert("allowUnrelatedHistories".to_owned(), json!(form.unrelated));
    // 2. The three it sends only when asked for: a strategy, a message with words in it, a log of n lines.
    if form.use_strategy {
        options.insert("strategy".to_owned(), json!(STRATEGIES[form.strategy]));
    }
    if form.use_message && !form.message.trim().is_empty() {
        options.insert("message".to_owned(), json!(form.message));
    }
    if form.add_log {
        options.insert("logCount".to_owned(), json!(form.log_number()));
    }
    json!({ "branch": branch.trim(), "options": options })
}

/// `getCurrentBranchLabel`: "…" until the overview is read, the branch, or "(detached HEAD)".
pub fn current_label(overview: Option<&Overview>) -> String {
    let Some(overview) = overview else {
        return "…".to_owned();
    };
    overview
        .current_branch
        .clone()
        .unwrap_or_else(|| "(detached HEAD)".to_owned())
}

/// Where each part of the group box sits, from the top of the sheet's body.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// The "Merge branch" caption and the selector under it.
    pub branch_caption: f32,
    pub selector: f32,
    /// The "Into current branch" caption and the name under it.
    pub current_caption: f32,
    pub current: f32,
    /// The two radios.
    pub radios: [f32; 2],
    pub no_commit: f32,
    pub advanced: f32,
    /// The panel, when it shows.
    pub panel: Option<Panel>,
    /// The bottom of the group box with its margin; the error box comes 12 px under it.
    pub end: f32,
}

/// The advanced options' panel; the y of each item is from the top of the body, x starts [`PANEL_INDENT`] in.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    /// The top of the strategy row's rule; its content (the box and the select) is [`INLINE_MARGIN`] + 1 + 8 px lower.
    pub strategy_row: f32,
    pub squash: f32,
    pub unrelated: f32,
    pub log_row: f32,
    pub message_check: f32,
    pub message_box: f32,
}

impl Panel {
    /// The top of an inline row's 24 px content.
    pub fn content_of(row: f32) -> f32 {
        row + INLINE_MARGIN + INLINE_RULE + INLINE_PAD
    }
}

/// The geometry of the group box with the panel shown or not.
pub fn layout(advanced: bool) -> Layout {
    // 1. The legend and rule come first; the content starts under them.
    let top = GROUP_HEAD;
    // 2. "Merge branch": a caption over the selector. "Into current branch": a caption over one line of text. Form rows have no margin.
    let branch_caption = top;
    let selector = branch_caption + CAPTION_LINE + CAPTION_GAP;
    let current_caption = selector + Selector::HEIGHT;
    let current = current_caption + CAPTION_LINE + CAPTION_GAP;
    // 3. The radio group has no margin; its rows are 4 px apart.
    let radio_0 = current + CHOICE_ROW;
    let radio_1 = radio_0 + CHOICE_ROW + RADIO_GAP_Y;
    // 4. The two checkboxes each have 3 px above and below (the margins between them collapse).
    let no_commit = radio_1 + CHOICE_ROW + CHECK_MARGIN;
    let advanced_check = no_commit + CHOICE_ROW + CHECK_MARGIN;
    let after_checks = advanced_check + CHOICE_ROW;
    // 5. The panel follows the second checkbox's margin; its items are 4 px apart and the inline rows carry their own margins.
    if !advanced {
        return Layout {
            branch_caption,
            selector,
            current_caption,
            current,
            radios: [radio_0, radio_1],
            no_commit,
            advanced: advanced_check,
            panel: None,
            // The last checkbox's own 3 px stay inside the group box (a fieldset keeps its children's margins), then the box's 4 px.
            end: after_checks + CHECK_MARGIN + GROUP_MARGIN_BOTTOM,
        };
    }
    let strategy_row = after_checks + CHECK_MARGIN;
    let squash = strategy_row + INLINE_ROW + PANEL_GAP;
    let unrelated = squash + CHOICE_ROW + PANEL_GAP;
    let log_row = unrelated + CHOICE_ROW + PANEL_GAP;
    let message_check = log_row + INLINE_ROW + PANEL_GAP;
    let message_box = message_check + CHOICE_ROW + PANEL_GAP;
    Layout {
        branch_caption,
        selector,
        current_caption,
        current,
        radios: [radio_0, radio_1],
        no_commit,
        advanced: advanced_check,
        panel: Some(Panel {
            strategy_row,
            squash,
            unrelated,
            log_row,
            message_check,
            message_box,
        }),
        end: message_box + MESSAGE_HEIGHT + GROUP_MARGIN_BOTTOM,
    }
}

/// The sheet's fields and what is going on.
#[derive(Clone, Debug)]
pub struct MergeState {
    selector: Selector,
    form: Form,
    run: Run,
    error: Option<String>,
    /// The operation failed and the sheet waits to learn whether git stopped on conflicts (then the banner takes over).
    handing: Option<Handing>,
    /// The strategy select's list is showing.
    listing: bool,
    /// Where the select was drawn last frame (its list opens under it).
    select_anchor: Option<Rect>,
}

impl MergeState {
    /// The fields as the original starts them: local branches, `branch` typed, a fast forward when possible.
    pub fn new(branch: String) -> Self {
        Self {
            selector: Selector::new(Source::Local, branch),
            form: Form::default(),
            run: Run::default(),
            error: None,
            handing: None,
            listing: false,
            select_anchor: None,
        }
    }
}

/// What the repository tells the sheet.
pub(crate) struct Facts {
    pub(crate) local: Vec<String>,
    pub(crate) remote: Vec<String>,
    pub(crate) current: String,
}

pub(crate) fn facts(view: &ReadView<'_>, session: SessionId) -> Facts {
    let refs = view.session::<RefsState>(session);
    let names = |list: Vec<&gx_git_model::GitRef>| {
        let mut names: Vec<String> = list.iter().map(|r| r.name.clone()).collect();
        names.sort();
        names
    };
    Facts {
        local: refs.map(|r| names(r.branches())).unwrap_or_default(),
        // `origin/HEAD` is a symbolic pointer, not a branch (`useRefLists`).
        remote: refs
            .map(|r| {
                names(
                    r.remote_branches()
                        .into_iter()
                        .filter(|b| !b.name.ends_with("/HEAD"))
                        .collect(),
                )
            })
            .unwrap_or_default(),
        current: current_label(refs.and_then(RefsState::overview)),
    }
}

/// Draws the sheet (if open) and sends what it was asked to do.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<MergeState>,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    let now = ctx.input(|i| i.time);
    // 1. The operation it sent ended: success closes the sheet; a failure waits for the repository to be read again.
    match st.run.settle(view, session) {
        Some(Ended::Succeeded) => return,
        Some(Ended::Failed(words)) => st.handing = Some(Handing::begin(view, session, words, now, out)),
        None => {}
    }
    // 1b. A merge that stopped on conflicts is not a failed dialog: the repository is in the middle of the merge, so the sheet closes and
    //     the banner takes over; any other refusal stays in the red box with the fields kept (`useDialogOperation`).
    if let Some(handing) = &st.handing {
        match handing.step(view, session, now) {
            Handover::HandOver => return,
            Handover::ShowError => {
                st.error = Some(handing.words.clone());
                st.handing = None;
            }
            Handover::Wait => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
        }
    }
    let facts = facts(view, session);
    // 2. The lists under the name box and the select, drawn first so that they take Escape before the sheet does.
    st.selector.show_suggestions(ctx, &facts.local, &facts.remote);
    show_strategy_list(ctx, &mut st);
    // 3. The sheet.
    let can = can_merge(&st.selector.branch) && !st.run.is_busy() && st.handing.is_none();
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Merge",
            test_id: "dialog-ok",
            primary: true,
            enabled: can,
        },
    ];
    let spec = SheetSpec {
        test_id: "merge-dialog",
        title: "Merge branches",
        icon: "pull-merge",
        tint: Tint::Accent,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: false,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw(ui, &mut st, &facts));
    // 4. Cancel, Escape and the close control close it; Merge and Enter send it.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return;
    }
    if (pressed == Some("dialog-ok") || outcome.enter) && can {
        st.error = None;
        st.selector.close_list();
        out.push(Intent::Run {
            id: "history.merge".to_owned(),
            params: merge_params(&st.selector.branch, &st.form),
            repo: Some(session.0),
        });
        st.run.start(view, session);
    }
    *slot = Some(st);
}

/// The list of the strategy select: the five strategies, the chosen one checked.
fn show_strategy_list(ctx: &Context, st: &mut MergeState) {
    if !st.listing {
        return;
    }
    let Some(anchor) = st.select_anchor else {
        return;
    };
    let rows: Vec<Entry> = STRATEGIES
        .iter()
        .enumerate()
        .map(|(i, name)| {
            Entry::Row(Row {
                id: i.to_string(),
                test_id: "merge-strategy-option".to_owned(),
                label: (*name).to_owned(),
                lead: Lead::Check(i == st.form.strategy),
                shortcut: None,
                enabled: true,
                tooltip: None,
            })
        })
        .collect();
    // The list is as wide as the select or, when its names need more, as its widest name (a `<select>`'s list shows every name whole).
    let width = anchor.width().max(crate::commit_dialog::menu_width(ctx, &rows));
    let outcome = popover_menu::show_ordered(
        ctx,
        "merge-strategy-list",
        anchor,
        width,
        &rows,
        &mut [],
        false,
        egui::Order::Debug,
    );
    if let Some(chosen) = outcome.chosen {
        st.form.strategy = chosen.parse().unwrap_or(DEFAULT_STRATEGY);
        st.listing = false;
    } else if outcome.close {
        st.listing = false;
    }
}

/// The text of a 13 px line, at `top_left`'s row of [`CHOICE_ROW`], in the weight and colour given.
fn line_of(ui: &Ui, at: Pos2, text: &str, weight: u16, colour: egui::Color32) {
    ui.painter().text(
        Pos2::new(at.x, at.y + CHOICE_ROW / 2.0 + TEXT_NUDGE_Y),
        egui::Align2::LEFT_CENTER,
        text,
        FontId::new(13.0, weight_family(weight)),
        colour,
    );
}

/// The width a select takes: its widest option and the padding (`<select>` is as wide as its longest `<option>`).
fn select_width(ui: &Ui) -> f32 {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let widest = STRATEGIES
        .iter()
        .map(|name| {
            ui.painter()
                .layout_no_wrap((*name).to_owned(), FontId::new(13.0, weight_family(400)), d.label)
                .size()
                .x
        })
        .fold(0.0_f32, f32::max);
    widest + SELECT_EXTRA
}

/// The fields of the group "Merge" and the red box under it.
fn draw(ui: &mut Ui, st: &mut MergeState, facts: &Facts) {
    let origin = ui.cursor().min;
    let at = |y: f32| Pos2::new(origin.x, origin.y + y);
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let l = layout(st.form.advanced);
    group_head(ui, at(0.0), BODY_WIDTH, "Merge", "merge-group");
    // 1. "Merge branch": the selector (the local or remote names and the name box).
    caption(ui, at(l.branch_caption), BODY_WIDTH, "Merge branch");
    st.selector.draw(
        ui,
        at(l.selector),
        BODY_WIDTH,
        ["merge-source-local", "merge-source-remote"],
    );
    // 2. "Into current branch": the branch HEAD is on, in bold.
    caption(ui, at(l.current_caption), BODY_WIDTH, "Into current branch");
    line_of(ui, at(l.current), &facts.current, 600, d.label);
    let current_node = ui.interact(
        Rect::from_min_size(at(l.current), Vec2::new(BODY_WIDTH, CHOICE_ROW)),
        ui.id().with("merge-current-branch"),
        egui::Sense::hover(),
    );
    tag(ui.ctx(), &current_node, Some("merge-current-branch"));
    gx_ui_kit::widgets::a11y::name(ui.ctx(), &current_node, &facts.current);
    // 3. The choice between a fast forward and a merge commit.
    for (i, (label, no_ff, id)) in [
        (
            "Keep a single branch line if possible (fast forward)",
            false,
            "merge-fast-forward",
        ),
        ("Always create a new merge commit", true, "merge-no-fast-forward"),
    ]
    .into_iter()
    .enumerate()
    {
        if radio(ui, at(l.radios[i]), label, st.form.no_fast_forward == no_ff, id).0 {
            st.form.no_fast_forward = no_ff;
        }
    }
    // 4. "Do not commit" and "Show advanced options".
    let box_dy = (CHOICE_ROW - CHOICE_SIZE) / 2.0;
    let mut check = |ui: &mut Ui, y: f32, x: f32, label: &str, on: &mut bool, id: &str, enabled: bool| {
        let response = choice_enabled(
            ui,
            Pos2::new(origin.x + x, origin.y + y + box_dy),
            label,
            *on,
            id,
            enabled,
        );
        if response.clicked() && enabled {
            *on = !*on;
        }
    };
    check(
        ui,
        l.no_commit,
        0.0,
        "Do not commit",
        &mut st.form.no_commit,
        "merge-no-commit",
        true,
    );
    check(
        ui,
        l.advanced,
        0.0,
        "Show advanced options",
        &mut st.form.advanced,
        "merge-advanced",
        true,
    );
    // 5. The panel.
    if let Some(p) = &l.panel {
        draw_panel(ui, st, &l, p, origin, &mut check);
    }
    // 6. git's words, 12 px under the group.
    let error_top = l.end + BODY_GAP;
    let error_height = error_box(ui, at(error_top), BODY_WIDTH, st.error.as_deref());
    let total = if error_height > 0.0 {
        error_top + error_height
    } else {
        l.end
    };
    ui.allocate_space(Vec2::new(BODY_WIDTH, total));
}

/// The advanced options: a rule of its own on the left, then the strategy row, three checkboxes, the log row and the message.
fn draw_panel(
    ui: &mut Ui,
    st: &mut MergeState,
    l: &Layout,
    p: &Panel,
    origin: Pos2,
    check: &mut impl FnMut(&mut Ui, f32, f32, &str, &mut bool, &str, bool),
) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let x0 = PANEL_INDENT;
    let width = BODY_WIDTH - x0;
    // 1. The 2 px rule at the panel's left edge (`border-left: 2px solid separator`, `margin-left: 2px`), as high as the panel.
    let panel_top = p.strategy_row;
    let panel_bottom = l.end - GROUP_MARGIN_BOTTOM;
    ui.painter().rect_filled(
        Rect::from_min_max(
            Pos2::new(origin.x + 2.0, origin.y + panel_top),
            Pos2::new(origin.x + 4.0, origin.y + panel_bottom),
        ),
        0.0,
        d.separator,
    );
    let node = ui.interact(
        Rect::from_min_max(
            Pos2::new(origin.x + 2.0, origin.y + panel_top),
            Pos2::new(origin.x + BODY_WIDTH, origin.y + panel_bottom),
        ),
        ui.id().with("merge-advanced-panel"),
        egui::Sense::hover(),
    );
    tag(ui.ctx(), &node, Some("merge-advanced-panel"));
    // 2. The rule that opens an inline row (`border-top: 1px`), as wide as the panel's content.
    let rule = |ui: &Ui, row: f32| {
        let y = origin.y + row + INLINE_MARGIN + INLINE_RULE / 2.0;
        ui.painter().line_segment(
            [Pos2::new(origin.x + x0, y), Pos2::new(origin.x + x0 + width, y)],
            egui::Stroke::new(INLINE_RULE, d.separator),
        );
    };
    // 3. "Use non-default merge strategy" and the select, 8 px apart.
    rule(ui, p.strategy_row);
    let content = Panel::content_of(p.strategy_row);
    let label = "Use non-default merge strategy";
    let mut use_strategy = st.form.use_strategy;
    check(
        ui,
        content + (FIELD_HEIGHT - CHOICE_ROW) / 2.0,
        x0,
        label,
        &mut use_strategy,
        "merge-use-strategy",
        true,
    );
    st.form.use_strategy = use_strategy;
    let select_rect = Rect::from_min_size(
        Pos2::new(
            origin.x + x0 + choice_width(ui, label) + INLINE_GAP,
            origin.y + content,
        ),
        Vec2::new(select_width(ui), FIELD_HEIGHT),
    );
    st.select_anchor = Some(select_rect);
    let select = select_box(
        ui,
        select_rect,
        STRATEGIES[st.form.strategy],
        st.form.use_strategy,
        "merge-strategy",
    );
    if select.clicked() && st.form.use_strategy {
        st.listing = true;
    }
    // 4. "Squash commits" and "Allow unrelated histories".
    check(
        ui,
        p.squash,
        x0,
        "Squash commits",
        &mut st.form.squash,
        "merge-squash",
        true,
    );
    check(
        ui,
        p.unrelated,
        x0,
        "Allow unrelated histories",
        &mut st.form.unrelated,
        "merge-unrelated",
        true,
    );
    // 5. "Add log messages" and the number box.
    rule(ui, p.log_row);
    let content = Panel::content_of(p.log_row);
    let label = "Add log messages";
    let mut add_log = st.form.add_log;
    check(
        ui,
        content + (FIELD_HEIGHT - CHOICE_ROW) / 2.0,
        x0,
        label,
        &mut add_log,
        "merge-add-log",
        true,
    );
    st.form.add_log = add_log;
    let number_rect = Rect::from_min_size(
        Pos2::new(
            origin.x + x0 + choice_width(ui, label) + INLINE_GAP,
            origin.y + content,
        ),
        Vec2::new(NUMBER_WIDTH, FIELD_HEIGHT),
    );
    text_box_hinted(
        ui,
        number_rect,
        &mut st.form.log_count,
        st.form.add_log,
        Some("merge-log-count"),
        "",
    );
    // The box keeps digits only: the number of log lines is one.
    st.form.log_count.retain(|c| c.is_ascii_digit());
    // 6. "Specify merge message" and the three-line box under it.
    check(
        ui,
        p.message_check,
        x0,
        "Specify merge message",
        &mut st.form.use_message,
        "merge-use-message",
        true,
    );
    text_area(
        ui,
        Rect::from_min_size(
            Pos2::new(origin.x + x0, origin.y + p.message_box),
            Vec2::new(width, MESSAGE_HEIGHT),
        ),
        &mut st.form.message,
        st.form.use_message,
        Some("merge-message"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overview(branch: Option<&str>) -> Overview {
        Overview {
            current_branch: branch.map(str::to_owned),
            tracking: Vec::new(),
            remotes: Vec::new(),
            stashes: Vec::new(),
            submodules: Vec::new(),
            worktrees: Vec::new(),
            user_email: None,
        }
    }

    #[test]
    fn the_untouched_form_sends_a_fast_forward_merge_of_the_trimmed_branch() {
        assert_eq!(
            merge_params("  feature/login ", &Form::default()),
            json!({ "branch": "feature/login", "options": {
                "allowFastForward": true, "squash": false, "noCommit": false, "allowUnrelatedHistories": false } })
        );
    }

    #[test]
    fn every_switch_is_sent_as_ticked_and_the_three_optional_ones_only_when_asked_for() {
        let form = Form {
            no_fast_forward: true,
            no_commit: true,
            use_strategy: true,
            strategy: 3,
            squash: true,
            unrelated: true,
            add_log: true,
            log_count: "7".to_owned(),
            use_message: true,
            message: "Bring it in\n\nbody".to_owned(),
            ..Form::default()
        };
        assert_eq!(
            merge_params("side", &form),
            json!({ "branch": "side", "options": {
                "allowFastForward": false, "squash": true, "noCommit": true, "allowUnrelatedHistories": true,
                "strategy": "ours", "message": "Bring it in\n\nbody", "logCount": 7 } })
        );
        // What the panel holds counts while the panel is folded, as in the original (`advanced` only shows it).
        let folded = Form {
            advanced: false,
            ..form
        };
        assert_eq!(merge_params("side", &folded)["options"]["squash"], json!(true));
    }

    #[test]
    fn a_strategy_message_or_log_that_is_not_ticked_or_has_no_words_is_not_sent() {
        let form = Form {
            use_strategy: false,
            strategy: 4,
            use_message: true,
            message: "   \n".to_owned(),
            add_log: false,
            log_count: "9".to_owned(),
            ..Form::default()
        };
        let options = &merge_params("side", &form)["options"];
        assert!(options.get("strategy").is_none(), "{options}");
        assert!(
            options.get("message").is_none(),
            "a blank message says nothing: {options}"
        );
        assert!(options.get("logCount").is_none(), "{options}");
        let unticked_message = Form {
            use_message: false,
            message: "words".to_owned(),
            ..Form::default()
        };
        assert!(merge_params("side", &unticked_message)["options"]
            .get("message")
            .is_none());
    }

    #[test]
    fn the_log_number_is_at_least_one_and_twenty_when_the_box_holds_no_number() {
        let with = |text: &str| Form {
            log_count: text.to_owned(),
            ..Form::default()
        };
        assert_eq!(with("5").log_number(), 5);
        assert_eq!(with("0").log_number(), 1, "`min={{1}}`");
        assert_eq!(with("").log_number(), 20, "an empty box is the starting 20");
        assert_eq!(Form::default().log_number(), 20);
    }

    #[test]
    fn the_button_waits_for_a_name_core_would_not_refuse() {
        assert!(can_merge("feature/login"));
        assert!(can_merge("  main "));
        assert!(!can_merge(""));
        assert!(!can_merge("   "));
        assert!(!can_merge("-f"), "git would read an option");
        assert!(!can_merge("a\nb"), "a line break");
    }

    #[test]
    fn the_current_branch_reads_dots_while_unknown_and_detached_head_without_a_branch() {
        assert_eq!(current_label(None), "…");
        assert_eq!(current_label(Some(&overview(Some("main")))), "main");
        assert_eq!(current_label(Some(&overview(None))), "(detached HEAD)");
    }

    #[test]
    fn the_strategies_are_the_originals_in_its_order_and_recursive_is_the_start() {
        assert_eq!(STRATEGIES, ["resolve", "recursive", "octopus", "ours", "subtree"]);
        assert_eq!(STRATEGIES[Form::default().strategy], "recursive");
    }

    #[test]
    fn the_folded_group_stacks_its_rows_as_the_css_does() {
        let l = layout(false);
        // Under the legend: a 14.85 caption and 4 px, then the selector (17.55 + 8 + 24), the next caption and its line.
        assert!((l.selector - (GROUP_HEAD + 18.85)).abs() < 0.01, "{l:?}");
        assert!((l.current_caption - (l.selector + 49.55)).abs() < 0.01, "{l:?}");
        assert!((l.current - (l.current_caption + 18.85)).abs() < 0.01, "{l:?}");
        // The radios touch the line above and are 4 px apart; the checkboxes are 3 px under them and 3 px apart.
        assert!((l.radios[0] - (l.current + 17.55)).abs() < 0.01, "{l:?}");
        assert!((l.radios[1] - l.radios[0] - 21.55).abs() < 0.01, "{l:?}");
        assert!((l.no_commit - (l.radios[1] + 17.55 + 3.0)).abs() < 0.01, "{l:?}");
        assert!((l.advanced - l.no_commit - 20.55).abs() < 0.01, "{l:?}");
        // The group closes 3 px (the checkbox's margin) and 4 px (its own) under the last checkbox.
        assert!((l.end - (l.advanced + 17.55 + 3.0 + 4.0)).abs() < 0.01, "{l:?}");
        assert!(l.panel.is_none());
    }

    #[test]
    fn the_panel_hangs_under_the_second_checkbox_and_its_items_are_four_pixels_apart() {
        let folded = layout(false);
        let open = layout(true);
        let p = open.panel.clone().unwrap();
        // Everything above the panel is where it was.
        assert_eq!(
            (
                open.selector,
                open.current,
                open.radios,
                open.no_commit,
                open.advanced
            ),
            (
                folded.selector,
                folded.current,
                folded.radios,
                folded.no_commit,
                folded.advanced
            )
        );
        // 3 px under "Show advanced options", the strategy row (4 + 1 + 8 + 24 + 4 = 41), a gap, then the checkboxes.
        assert!(
            (p.strategy_row - (open.advanced + 17.55 + 3.0)).abs() < 0.01,
            "{p:?}"
        );
        assert!((p.squash - (p.strategy_row + 41.0 + 4.0)).abs() < 0.01, "{p:?}");
        assert!((p.unrelated - (p.squash + 17.55 + 4.0)).abs() < 0.01, "{p:?}");
        assert!((p.log_row - (p.unrelated + 17.55 + 4.0)).abs() < 0.01, "{p:?}");
        assert!((p.message_check - (p.log_row + 41.0 + 4.0)).abs() < 0.01, "{p:?}");
        assert!(
            (p.message_box - (p.message_check + 17.55 + 4.0)).abs() < 0.01,
            "{p:?}"
        );
        // The three-line box is 3 x 18.2 + 10 + 2 high, and the group closes 4 px under it.
        assert!((open.end - (p.message_box + 66.6 + 4.0)).abs() < 0.01, "{open:?}");
        assert!((Panel::content_of(p.strategy_row) - (p.strategy_row + 13.0)).abs() < 0.01);
    }
}
