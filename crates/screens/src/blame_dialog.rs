//! The Blame dialog (spec: `BlameDialog` and `BlameView` of `dialogs/history-dialogs.tsx`; the rules are the `.blame-*` ones of
//! `styles.css` and `mac.css`). Every line of a file with the commit that last changed it: a coloured gutter (the author and the day on the
//! first line of a run from one commit, tinted by age), the line number and the line. A right click on a line offers to blame that line's
//! revision or the one before it, or to copy its hash or message.
//!
//! The panel is the kit's modal one (the original's is a resizable window that does not block the app): the deviation every panel of
//! this app has. "Loading blame…" is plain text (the original adds a spinner). Tabs in a line are drawn as the font draws them, like
//! the File tree tab's text. The shown lines stop at 5000 (`MAX_RENDERED_LINES`) with a note of how many were left out.

use chrono::DateTime;
use egui::{Color32, Context, CornerRadius, FontId, Pos2, Rect, ScrollArea, Sense, Ui, UiBuilder, Vec2};
use gx_feature_files::{FilesState, Output, Request};
use gx_feature_ui_prefs::UiPrefsState;
use gx_git_model::BlameLine;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice, choice_width};
use gx_ui_kit::widgets::panel::{show_panel, PanelSpec};
use gx_ui_kit::widgets::popover_menu::{self, Entry, Lead, Row};
use gx_ui_kit::widgets::sheet::FooterButton;
use serde_json::json;

use crate::lower_model::{format_full_date, local_offset_seconds};
use crate::operation_dialog::CHOICE_ROW;
use crate::Intent;

/// The panel's size (`width={980} height={680}`).
pub const WIDTH: f32 = 980.0;
pub const HEIGHT: f32 = 680.0;
/// `.ui-dialog-body { padding: 12px }`.
const PAD: f32 = 12.0;
/// `.blame-toolbar { padding: 6px 10px; gap: 12px }` and its 1 px rule under it.
const TOOLBAR_PAD_X: f32 = 10.0;
const TOOLBAR_PAD_Y: f32 = 6.0;
const TOOLBAR_GAP: f32 = 12.0;
const TOOLBAR_HEIGHT: f32 = 2.0 * TOOLBAR_PAD_Y + CHOICE_ROW + 1.0;
/// `.blame-row { line-height: 19px }`, `.blame-gutter { width: 230px; padding: 0 6px }`, `.blame-line-number { width: 36px;
/// padding-right: 8px }`.
const ROW_HEIGHT: f32 = 19.0;
const GUTTER_WIDTH: f32 = 230.0;
const GUTTER_PAD: f32 = 6.0;
const NUMBER_WIDTH: f32 = 36.0;
const NUMBER_PAD: f32 = 8.0;
/// `.blame-lines { font-size: 12px }`.
const FONT_SIZE: f32 = 12.0;
/// The gutter's ink is fixed (`.blame-gutter { color: #1a1a1a }`): its tint is light in either theme.
const GUTTER_INK: Color32 = Color32::from_rgb(0x1a, 0x1a, 0x1a);
/// A file's lines past this many are not drawn (`MAX_RENDERED_LINES`).
pub const MAX_RENDERED_LINES: usize = 5000;
/// The remembered switches (`usePersistedState("blame.showAuthor", true)` and `"blame.showDate"`).
const AUTHOR_KEY: &str = "blame.showAuthor";
const DATE_KEY: &str = "blame.showDate";

/// The seven-step recency ramp (ColorBrewer greens): newest lightest, oldest darkest (`AGE_COLORS`).
const AGE_COLORS: [Color32; 7] = [
    Color32::from_rgb(0xf7, 0xfc, 0xf5),
    Color32::from_rgb(0xe5, 0xf5, 0xe0),
    Color32::from_rgb(0xc7, 0xe9, 0xc0),
    Color32::from_rgb(0xa1, 0xd9, 0x9b),
    Color32::from_rgb(0x74, 0xc4, 0x76),
    Color32::from_rgb(0x41, 0xab, 0x5d),
    Color32::from_rgb(0x23, 0x8b, 0x45),
];

/// The oldest and the newest author time of `lines` (`ageBounds`: the newest starts at 0, the oldest at the largest number).
pub fn age_bounds(lines: &[BlameLine]) -> (i64, i64) {
    lines.iter().fold((i64::MAX, 0), |(oldest, newest), line| {
        (oldest.min(line.author_time), newest.max(line.author_time))
    })
}

/// The step of the ramp for a line written at `author_time` (`ageColor`): the share of the span from the newest to the oldest time that
/// the line is behind the newest, in sevenths; a span of nothing counts as 1 second.
pub fn age_index(author_time: i64, oldest: i64, newest: i64) -> usize {
    let span = (newest - oldest).max(1);
    let age = (newest - author_time) as f64 / span as f64;
    // The float is never negative or beyond 1 for a time inside the bounds; the clamp is the original's `Math.min`.
    ((age * AGE_COLORS.len() as f64).floor().max(0.0) as usize).min(AGE_COLORS.len() - 1)
}

/// The gutter's tint for a line.
fn age_colour(author_time: i64, oldest: i64, newest: i64) -> Color32 {
    AGE_COLORS[age_index(author_time, oldest, newest)]
}

/// The day of a unix time in UTC as `YYYY-MM-DD` (`formatDate(…, "iso").slice(0, 10)`); an unset time (0) shows nothing.
pub fn utc_date(unix_seconds: i64) -> String {
    if unix_seconds == 0 {
        return String::new();
    }
    DateTime::from_timestamp(unix_seconds, 0)
        .map_or_else(String::new, |time| time.format("%Y-%m-%d").to_string())
}

/// What the gutter says on line `index` (`renderGutter`): nothing unless it is the first line of a run from one commit; then the author
/// and the day, as the switches say, joined by two spaces.
pub fn gutter_label(lines: &[BlameLine], index: usize, show_author: bool, show_date: bool) -> String {
    let Some(line) = lines.get(index) else {
        return String::new();
    };
    // 1. A line that continues the run of the line above carries no label.
    if index > 0 && lines[index - 1].object_id == line.object_id {
        return String::new();
    }
    // 2. The parts the switches leave on.
    let mut parts: Vec<String> = Vec::new();
    if show_author {
        parts.push(line.author.clone());
    }
    if show_date {
        parts.push(utc_date(line.author_time));
    }
    parts.join("  ")
}

/// The note under a capped listing (`renderMoreLines`), or nothing when every line is shown.
pub fn more_lines_note(total: usize) -> Option<String> {
    (total > MAX_RENDERED_LINES).then(|| format!("… {} more lines not shown", total - MAX_RENDERED_LINES))
}

/// "Blame previous revision" blames the commit's parent: `<id>^`.
pub fn parent_revision(object_id: &str) -> String {
    format!("{object_id}^")
}

/// A switch's remembered value: only a stored boolean counts, everything else is the default (on).
pub fn remembered_switch(stored: Option<&serde_json::Value>) -> bool {
    stored.and_then(serde_json::Value::as_bool).unwrap_or(true)
}

/// What a row of the line menu does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    BlameThis,
    BlameParent,
    CopyHash,
    CopyMessage,
}

/// The rows of a line's menu (`blameMenu`): the two ways to blame again, a rule, the two copies.
fn menu_entries() -> Vec<Entry> {
    let row = |id: &str, label: &str| {
        Entry::Row(Row {
            id: id.to_owned(),
            test_id: format!("blame-menu-{id}"),
            label: label.to_owned(),
            lead: Lead::Check(false),
            shortcut: None,
            enabled: true,
            tooltip: None,
        })
    };
    vec![
        row("blame-this", "Blame this revision"),
        row("blame-parent", "Blame previous revision"),
        Entry::Rule,
        row("copy-hash", "Copy commit hash"),
        row("copy-message", "Copy commit message"),
    ]
}

/// The row a menu id names.
fn pick_of(id: &str) -> Option<Pick> {
    match id {
        "blame-this" => Some(Pick::BlameThis),
        "blame-parent" => Some(Pick::BlameParent),
        "copy-hash" => Some(Pick::CopyHash),
        "copy-message" => Some(Pick::CopyMessage),
        _ => None,
    }
}

/// The line a menu was opened on.
#[derive(Clone, Debug)]
struct MenuLine {
    object_id: String,
    summary: String,
}

/// The dialog's own state.
#[derive(Clone, Debug)]
pub struct BlameState {
    /// The file, and the revision whose version is blamed (`None` is the current one).
    path: String,
    revision: Option<String>,
    /// The revision last asked of core.
    asked: Option<Option<String>>,
    show_author: bool,
    show_date: bool,
    /// The first frame reads the remembered switches.
    started: bool,
    /// The commit the pointer last rested on: every line of it is highlighted (`onMouseEnter` sets it, nothing clears it).
    hovered: Option<String>,
    /// The line menu: where it opened and for which line.
    menu: Option<(Rect, MenuLine)>,
    /// The revision the File history dialog last handed to the embedded view (`None` before it did).
    followed: Option<String>,
}

impl BlameState {
    /// The dialog for `path` as it is in `revision`.
    pub fn new(path: &str, revision: Option<&str>) -> Self {
        Self {
            path: path.to_owned(),
            revision: revision.map(str::to_owned),
            asked: None,
            show_author: true,
            show_date: true,
            started: false,
            hovered: None,
            menu: None,
            followed: None,
        }
    }
}

/// What the dialog has to show for the revision it asks about.
enum Body<'a> {
    Loading,
    Failed(&'a str),
    Lines(&'a [BlameLine]),
}

/// The newest `blame` answer when it is for this file and revision.
fn answer_of<'a>(
    view: &'a ReadView<'_>,
    session: SessionId,
    path: &str,
    revision: Option<&str>,
) -> Option<&'a Result<Output, String>> {
    let answer = view.session::<FilesState>(session)?.answer("blame")?;
    match &answer.request {
        Request::Blame {
            path: asked,
            revision: of,
        } if asked == path && of.as_deref() == revision => Some(&answer.result),
        _ => None,
    }
}

/// The first frame reads the two remembered switches; a revision that was not asked yet is asked for.
fn prepare(st: &mut BlameState, view: &ReadView<'_>, session: SessionId, out: &mut Vec<Intent>) {
    // 1. The first frame reads the two remembered switches.
    if !st.started {
        st.started = true;
        let prefs = view.slice::<UiPrefsState>();
        st.show_author = remembered_switch(prefs.and_then(|p| p.get(AUTHOR_KEY)));
        st.show_date = remembered_switch(prefs.and_then(|p| p.get(DATE_KEY)));
    }
    // 2. A revision that was not asked yet is asked for; the answer is the one for this file and revision.
    if st.asked.as_ref() != Some(&st.revision) {
        st.asked = Some(st.revision.clone());
        out.push(crate::file_tree_tab::read_request(
            session,
            json!({ "kind": "blame", "path": st.path, "revision": st.revision }),
        ));
    }
}

/// What the view shows now: the answer for the file and revision it asked about.
fn body_of<'a>(st: &BlameState, view: &'a ReadView<'_>, session: SessionId) -> Body<'a> {
    match answer_of(view, session, &st.path, st.revision.as_deref()) {
        None => Body::Loading,
        Some(Err(error)) => Body::Failed(error),
        Some(Ok(Output::Blame(lines))) => Body::Lines(lines),
        Some(Ok(_)) => Body::Loading,
    }
}

/// The Blame tab of the File history dialog (`<BlameView path revision={current?.objectId}/>`): the same view without its panel, in `page`.
/// `revision` is the commit the history has selected; a change of it blames that commit (a "Blame this revision" pick made in the view
/// stays until the history's selection changes).
pub(crate) fn embedded(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    page: Rect,
    st: &mut BlameState,
    revision: Option<&str>,
    out: &mut Vec<Intent>,
) {
    // 1. `useEffect(() => setRevision(props.revision), [props.revision])`: the view follows the history's selection.
    if st.followed.as_deref() != revision {
        st.followed = revision.map(str::to_owned);
        st.revision = revision.map(str::to_owned);
    }
    prepare(st, view, session, out);
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let body = body_of(st, view, session);
    draw_in(ui, &d, page, st, &body, out);
    show_menu(ui.ctx(), st);
}

/// True while the line menu is open: Escape then closes the menu, not the dialog around it.
pub(crate) fn menu_is_open(st: &BlameState) -> bool {
    st.menu.is_some()
}

/// Draws the dialog (if open) and sends what it was asked to do.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<BlameState>,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    // 1. The switches and the read, then what they answered.
    prepare(&mut st, view, session, out);
    let body = body_of(&st, view, session);
    // 2. The panel: only a Close button, which Enter and Escape press too; a line menu above it takes Escape first.
    let buttons = [FooterButton {
        label: "Close",
        test_id: "dialog-ok",
        primary: true,
        enabled: true,
    }];
    let title = format!("Blame ({})", st.path);
    let spec = PanelSpec {
        test_id: "blame-dialog",
        title: &title,
        icon: "text-search",
        width: WIDTH,
        height: HEIGHT,
        buttons: &buttons,
        keys: st.menu.is_none(),
        plain_body: true,
        footer_strip: None,
        over_dialog: false,
        covered: false,
    };
    let outcome = show_panel(ctx, &spec, |ui| draw(ui, &mut st, &body, out));
    // 3. The line menu, on a layer above the panel.
    show_menu(ctx, &mut st);
    // 4. Close, Escape, Enter and the close control close it.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-ok") || outcome.escape || outcome.enter || outcome.close {
        return;
    }
    *slot = Some(st);
}

/// The line menu: a row blames another revision or copies, a press outside closes it.
fn show_menu(ctx: &Context, st: &mut BlameState) {
    let Some((anchor, line)) = st.menu.clone() else {
        return;
    };
    let entries = menu_entries();
    let width = crate::commit_dialog::menu_width(ctx, &entries);
    // The popover's fill is translucent: over the panel's text the words would be read through it, so it gets an opaque backing first.
    let size = popover_menu::popover_size(width, &entries);
    let origin = popover_menu::popover_origin(anchor, size, ctx.screen_rect().size());
    let backing = egui::LayerId::new(egui::Order::Debug, egui::Id::new(("popover-menu", "blame-menu")));
    ctx.layer_painter(backing).rect_filled(
        Rect::from_min_size(origin, size),
        CornerRadius::same(popover_menu::RADIUS as u8),
        Design::of(ctx.style().visuals.dark_mode).content,
    );
    let menu = popover_menu::show_ordered(
        ctx,
        "blame-menu",
        anchor,
        width,
        &entries,
        &mut [],
        false,
        egui::Order::Debug,
    );
    if let Some(id) = menu.chosen {
        st.menu = None;
        match pick_of(&id) {
            Some(Pick::BlameThis) => st.revision = Some(line.object_id),
            Some(Pick::BlameParent) => st.revision = Some(parent_revision(&line.object_id)),
            Some(Pick::CopyHash) => ctx.copy_text(line.object_id),
            Some(Pick::CopyMessage) => ctx.copy_text(line.summary),
            None => {}
        }
    } else if menu.close {
        st.menu = None;
    }
}

/// The body: the toolbar and the lines, or the one message there is.
fn draw(ui: &mut Ui, st: &mut BlameState, body: &Body<'_>, out: &mut Vec<Intent>) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let page = ui.max_rect().shrink(PAD);
    draw_in(ui, &d, page, st, body, out);
}

/// [`draw`] in `page` (the body less its padding, or the History dialog's tab page).
fn draw_in(ui: &mut Ui, d: &Design, page: Rect, st: &mut BlameState, body: &Body<'_>, out: &mut Vec<Intent>) {
    let d = *d;
    match body {
        Body::Loading => message(ui, &d, page, "Loading blame…", "blame-loading"),
        Body::Failed(error) => message(ui, &d, page, error, "blame-error"),
        Body::Lines(lines) => view(ui, &d, page, st, lines, out),
    }
}

/// A line of text where the original puts `.file-viewer-message` (padding 12, the secondary ink).
fn message(ui: &mut Ui, d: &Design, page: Rect, text: &str, test_id: &'static str) {
    let font = FontId::new(13.0, weight_family(400));
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, d.label_2);
    let at = Pos2::new(page.min.x + PAD, page.min.y + PAD);
    let rect = Rect::from_min_size(at, galley.size());
    ui.painter().galley(at, galley, d.label_2);
    let response = ui.interact(rect, ui.id().with(test_id), Sense::hover());
    tag(ui.ctx(), &response, Some(test_id));
    name(ui.ctx(), &response, text);
}

/// `.blame-view`: the toolbar with its two switches, then the lines.
fn view(
    ui: &mut Ui,
    d: &Design,
    page: Rect,
    st: &mut BlameState,
    lines: &[BlameLine],
    out: &mut Vec<Intent>,
) {
    let node = ui.interact(page, ui.id().with("blame-view"), Sense::hover());
    tag(ui.ctx(), &node, Some("blame-view"));
    // 1. The toolbar: "Show author", then "Show date", 12 px apart, 10 px from the edge; a rule under it.
    let rule = Rect::from_min_size(
        Pos2::new(page.min.x, page.min.y + TOOLBAR_HEIGHT - 1.0),
        Vec2::new(page.width(), 1.0),
    );
    ui.painter().rect_filled(rule, 0.0, d.separator);
    let top = page.min.y + TOOLBAR_PAD_Y;
    let first = page.min.x + TOOLBAR_PAD_X;
    let author = choice(
        ui,
        Pos2::new(first, top),
        "Show author",
        st.show_author,
        false,
        "blame-show-author",
    );
    let second = first + choice_width(ui, "Show author") + TOOLBAR_GAP;
    let date = choice(
        ui,
        Pos2::new(second, top),
        "Show date",
        st.show_date,
        false,
        "blame-show-date",
    );
    // 2. A press flips the switch and remembers it.
    if author.clicked() {
        st.show_author = !st.show_author;
        out.push(crate::browse_layout::remember(AUTHOR_KEY, json!(st.show_author)));
    }
    if date.clicked() {
        st.show_date = !st.show_date;
        out.push(crate::browse_layout::remember(DATE_KEY, json!(st.show_date)));
    }
    // 3. The lines under the toolbar.
    let area = Rect::from_min_max(Pos2::new(page.min.x, page.min.y + TOOLBAR_HEIGHT), page.max);
    rows(ui, d, area, st, lines);
}

/// The lines (at most [`MAX_RENDERED_LINES`]) in a scroll area, then the note of how many were left out.
fn rows(ui: &mut Ui, d: &Design, area: Rect, st: &mut BlameState, lines: &[BlameLine]) {
    let shown = lines.len().min(MAX_RENDERED_LINES);
    let note = more_lines_note(lines.len());
    let (oldest, newest) = age_bounds(lines);
    // The width the longest line needs, so that the area scrolls sideways to the end of it.
    let font = FontId::monospace(FONT_SIZE);
    let char_width = ui.fonts(|f| f.glyph_width(&font, '0'));
    let longest = lines[..shown]
        .iter()
        .map(|line| line.content.chars().count())
        .max()
        .unwrap_or(0);
    let width = GUTTER_WIDTH + NUMBER_WIDTH + longest as f32 * char_width + PAD;
    let rows = shown + usize::from(note.is_some());
    let mut inner = ui.new_child(UiBuilder::new().id_salt("blame-lines").max_rect(area));
    inner.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::both()
        .id_salt("blame-lines-scroll")
        .auto_shrink([false, false])
        .show_rows(&mut inner, ROW_HEIGHT, rows, |ui, range| {
            let row_width = ui.available_width().max(width);
            for index in range {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(row_width, ROW_HEIGHT), Sense::hover());
                // The row past the last shown line is the note.
                let (Some(line), true) = (lines.get(index), index < shown) else {
                    if let Some(text) = &note {
                        draw_note(ui, d, rect, text);
                    }
                    continue;
                };
                let label = gutter_label(lines, index, st.show_author, st.show_date);
                let tint = age_colour(line.author_time, oldest, newest);
                draw_row(ui, d, rect, st, line, &label, tint, index);
            }
        });
}

/// The note under a capped listing (`.muted`, `data-testid="more-lines"`).
fn draw_note(ui: &mut Ui, d: &Design, rect: Rect, text: &str) {
    ui.painter().text(
        Pos2::new(rect.min.x, rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        FontId::monospace(FONT_SIZE),
        d.label_2,
    );
    let response = ui.interact(rect, ui.id().with("blame-more-lines"), Sense::hover());
    tag(ui.ctx(), &response, Some("more-lines"));
    name(ui.ctx(), &response, text);
}

/// One line: the tinted gutter with its label, the number, the text. A right click on any part opens the line's menu.
#[allow(clippy::too_many_arguments)]
fn draw_row(
    ui: &mut Ui,
    d: &Design,
    rect: Rect,
    st: &mut BlameState,
    line: &BlameLine,
    label: &str,
    tint: Color32,
    index: usize,
) {
    let gutter = Rect::from_min_size(rect.min, Vec2::new(GUTTER_WIDTH, ROW_HEIGHT));
    let rest = Rect::from_min_max(Pos2::new(gutter.max.x, rect.min.y), rect.max);
    // 1. The pointer on a line marks every line of its commit; the tint of the gutter stays.
    let mine = line.object_id.as_str();
    if st.hovered.as_deref() == Some(mine) {
        ui.painter().rect_filled(rest, 0.0, d.control_hover);
    }
    ui.painter().rect_filled(gutter, 0.0, tint);
    // 2. The label, cut at the gutter's padding.
    let clip = Rect::from_min_max(
        Pos2::new(gutter.min.x + GUTTER_PAD, gutter.min.y),
        Pos2::new(gutter.max.x - GUTTER_PAD, gutter.max.y),
    );
    ui.painter().with_clip_rect(clip).text(
        Pos2::new(clip.min.x, gutter.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::new(FONT_SIZE, weight_family(400)),
        GUTTER_INK,
    );
    // 3. The line number, right-aligned 8 px short of its column's edge, and the text after the column.
    ui.painter().text(
        Pos2::new(rest.min.x + NUMBER_WIDTH - NUMBER_PAD, rest.center().y),
        egui::Align2::RIGHT_CENTER,
        line.final_line_number.to_string(),
        FontId::monospace(FONT_SIZE),
        d.label_3,
    );
    ui.painter().text(
        Pos2::new(rest.min.x + NUMBER_WIDTH, rest.center().y),
        egui::Align2::LEFT_CENTER,
        &line.content,
        FontId::monospace(FONT_SIZE),
        d.label,
    );
    // 4. The nodes, side by side so that none lies over another: the gutter (its tooltip is the commit's summary, its author and its
    //    date), the number and the line.
    let number = Rect::from_min_size(rest.min, Vec2::new(NUMBER_WIDTH, ROW_HEIGHT));
    let text = Rect::from_min_max(Pos2::new(number.max.x, rest.min.y), rest.max);
    let on_gutter = ui.interact(gutter, ui.id().with(("blame-gutter", index)), Sense::click());
    tag(ui.ctx(), &on_gutter, Some("blame-gutter"));
    name(ui.ctx(), &on_gutter, label);
    let on_number = ui.interact(number, ui.id().with(("blame-number", index)), Sense::click());
    tag(ui.ctx(), &on_number, Some("blame-line-number"));
    name(ui.ctx(), &on_number, &line.final_line_number.to_string());
    let on_line = ui.interact(text, ui.id().with(("blame-line", index)), Sense::click());
    tag(ui.ctx(), &on_line, Some("blame-line-content"));
    name(ui.ctx(), &on_line, &line.content);
    let on_gutter = on_gutter.on_hover_text(format!(
        "{}\n{} {}",
        line.summary,
        line.author,
        format_full_date(line.author_time, local_offset_seconds(line.author_time)),
    ));
    // 5. The pointer's rest marks the commit; a right click anywhere on the row opens the menu at the pointer.
    for response in [&on_gutter, &on_number, &on_line] {
        if response.hovered() {
            st.hovered = Some(mine.to_owned());
        }
        if let (true, Some(at)) = (response.secondary_clicked(), response.interact_pointer_pos()) {
            st.menu = Some((
                Rect::from_min_size(at, Vec2::ZERO),
                MenuLine {
                    object_id: mine.to_owned(),
                    summary: line.summary.clone(),
                },
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_git_model::parse_object_id;

    /// A blame line of commit `commit` (a hex digit repeated), written at `time` by `author`.
    fn line(commit: char, author: &str, time: i64) -> BlameLine {
        BlameLine {
            object_id: parse_object_id(&commit.to_string().repeat(40)).unwrap(),
            original_line_number: 1,
            final_line_number: 1,
            author: author.to_owned(),
            author_mail: String::new(),
            author_time: time,
            author_time_zone: "+0000".to_owned(),
            summary: "Summary".to_owned(),
            is_boundary: false,
            content: String::new(),
        }
    }

    /// Spec (`ageColor`): "newest lightest, oldest darkest" in seven steps; the share the line is behind the newest, over the span.
    #[test]
    fn the_age_ramp_runs_from_the_lightest_for_the_newest_to_the_darkest_for_the_oldest() {
        assert_eq!(age_index(700, 0, 700), 0, "the newest time is the lightest step");
        assert_eq!(
            age_index(0, 0, 700),
            6,
            "the oldest time is 100 % behind: seven sevenths, clamped to the last step"
        );
        assert_eq!(age_index(7, 0, 7), 0);
        assert_eq!(age_index(6, 0, 7), 1, "one seventh behind is the second step");
        assert_eq!(age_index(4, 0, 7), 3, "three sevenths behind is the fourth step");
        assert_eq!(age_index(1, 0, 7), 6, "six sevenths behind is the last step");
        // Between the steps the share is cut down (`Math.floor`), not rounded up: half a step behind the newest is still the first.
        assert_eq!(
            age_index(65, 0, 70),
            0,
            "half a seventh behind is the lightest step"
        );
        assert_eq!(
            age_index(55, 0, 70),
            1,
            "one and a half sevenths behind is the second step"
        );
        assert_eq!(
            age_index(5, 0, 70),
            6,
            "thirteen and a half sevenths behind is clamped to the last step"
        );
    }

    /// Spec (`Math.max(1, newest - oldest)`): a file written in one instant has no span to divide by and shows the lightest tint.
    #[test]
    fn a_file_of_one_moment_is_the_lightest_step() {
        assert_eq!(age_index(500, 500, 500), 0);
        let lines = [line('a', "A", 500), line('b', "B", 500)];
        assert_eq!(age_bounds(&lines), (500, 500));
    }

    /// Spec (`ageBounds`): the oldest and the newest author time over all lines.
    #[test]
    fn the_bounds_are_the_oldest_and_the_newest_time() {
        let lines = [line('a', "A", 300), line('b', "B", 100), line('c', "C", 900)];
        assert_eq!(age_bounds(&lines), (100, 900));
    }

    /// Spec (`AGE_COLORS`): the ColorBrewer greens, light to dark.
    #[test]
    fn the_ramp_is_the_original_seven_greens() {
        let hex: Vec<String> = AGE_COLORS
            .iter()
            .map(|c| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b()))
            .collect();
        assert_eq!(
            hex,
            ["#f7fcf5", "#e5f5e0", "#c7e9c0", "#a1d99b", "#74c476", "#41ab5d", "#238b45"]
        );
    }

    /// Spec (`formatDate(…, "iso").slice(0, 10)`): the UTC day; an unset time shows nothing.
    #[test]
    fn the_gutter_day_is_the_utc_day() {
        assert_eq!(utc_date(1_700_000_000), "2023-11-14");
        assert_eq!(utc_date(86_399), "1970-01-01");
        assert_eq!(utc_date(86_400), "1970-01-02");
        assert_eq!(utc_date(0), "");
    }

    /// Spec (`renderGutter`): "Only the first line of a run from the same commit carries the label"; the parts are the author and the
    /// day, "joined with two spaces", each only while its switch is on.
    #[test]
    fn only_the_first_line_of_a_run_has_a_label() {
        let lines = [
            line('a', "Ada", 1_700_000_000),
            line('a', "Ada", 1_700_000_000),
            line('b', "Bo", 1_700_086_400),
            line('a', "Ada", 1_700_000_000),
        ];
        let label = |i, author, date| gutter_label(&lines, i, author, date);
        assert_eq!(label(0, true, true), "Ada  2023-11-14");
        assert_eq!(label(1, true, true), "", "the second line of a run is blank");
        assert_eq!(label(2, true, true), "Bo  2023-11-15");
        assert_eq!(
            label(3, true, true),
            "Ada  2023-11-14",
            "a run that starts again is labelled again"
        );
        assert_eq!(label(0, true, false), "Ada");
        assert_eq!(label(0, false, true), "2023-11-14");
        assert_eq!(
            label(0, false, false),
            "",
            "both switches off leave an empty label"
        );
        assert_eq!(label(9, true, true), "", "a line that does not exist has none");
    }

    /// Spec (`parts.join("  ")` over an empty day): an unset time still leaves the two spaces after the author.
    #[test]
    fn an_unset_time_leaves_the_separator() {
        assert_eq!(gutter_label(&[line('a', "Ada", 0)], 0, true, true), "Ada  ");
    }

    /// Spec (`MAX_RENDERED_LINES = 5000`, `… {total - 5000} more lines not shown`): the note exists only past the cap.
    #[test]
    fn the_note_says_how_many_lines_were_left_out() {
        assert_eq!(more_lines_note(0), None);
        assert_eq!(more_lines_note(5000), None);
        assert_eq!(more_lines_note(5001).as_deref(), Some("… 1 more lines not shown"));
        assert_eq!(
            more_lines_note(5200).as_deref(),
            Some("… 200 more lines not shown")
        );
    }

    /// Spec (`blame-parent`: `setRevision(id + "^")`).
    #[test]
    fn the_previous_revision_is_the_commits_parent() {
        assert_eq!(parent_revision("abc123"), "abc123^");
    }

    /// Spec (`usePersistedState("blame.showAuthor", true)`): on unless a boolean was stored.
    #[test]
    fn a_switch_is_on_unless_it_was_stored_off() {
        assert!(remembered_switch(None));
        assert!(remembered_switch(Some(&json!(true))));
        assert!(!remembered_switch(Some(&json!(false))));
        assert!(
            remembered_switch(Some(&json!("no"))),
            "a stored value that is no boolean is the default"
        );
    }

    /// Spec (`blameMenu`): "Blame this revision", "Blame previous revision", a rule, "Copy commit hash", "Copy commit message".
    #[test]
    fn the_line_menu_has_the_originals_rows() {
        let entries = menu_entries();
        let shape: Vec<String> = entries
            .iter()
            .map(|e| match e {
                Entry::Row(row) => format!("{}={}", row.id, row.label),
                Entry::Rule => "-".to_owned(),
                Entry::Search(_) => "search".to_owned(),
            })
            .collect();
        assert_eq!(
            shape,
            [
                "blame-this=Blame this revision",
                "blame-parent=Blame previous revision",
                "-",
                "copy-hash=Copy commit hash",
                "copy-message=Copy commit message",
            ]
        );
        assert_eq!(pick_of("blame-parent"), Some(Pick::BlameParent));
        assert_eq!(pick_of("nothing"), None);
    }

    /// Spec (`useState(props.revision)`, both `CheckBox`es `useState(true)`): the dialog starts on the revision it was opened with, with
    /// both switches on.
    #[test]
    fn the_dialog_starts_on_the_revision_it_was_opened_with() {
        let st = BlameState::new("src/a.rs", Some("abc"));
        assert_eq!(st.path, "src/a.rs");
        assert_eq!(st.revision.as_deref(), Some("abc"));
        assert_eq!(st.asked, None, "nothing was asked yet");
        assert!(st.show_author && st.show_date, "both switches start on");
    }
}
