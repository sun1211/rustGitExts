//! The dashboard: start links, search, and the recent repositories (`$SRC` dashboard.tsx, walking-skeleton part).

use egui::{Align2, Color32, CornerRadius, FontId, Rect, Sense, Stroke, Ui, Vec2};
use gx_feature_recent::RecentState;
use gx_feature_workspace::WorkspaceState;
use gx_kernel::ReadView;
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::icons;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::native::{
    card_frame, native_button, search_input, section_label, ContentAlign, NativeButton, EMPTY_STATE_ICON,
};
use gx_ui_kit::widgets::sidebar::ellipsize;

use crate::grid_model::relative_date;
use crate::Intent;

/// How many recent repositories the list shows.
const LIST_LIMIT: usize = 100;

/// UI-only state of the dashboard.
#[derive(Clone, Debug, Default)]
pub struct DashboardState {
    pub filter: String,
    /// The "Create new repository" dialog that "Create Repository…" opens.
    pub init: crate::init_dialog::InitState,
    /// The "Clone" dialog that "Clone Repository…" opens.
    pub clone: crate::clone_dialog::CloneState,
    /// The context menu of a repository row.
    pub menu: crate::dashboard_menu::MenuState,
    /// The Prompt that asks for a new category's name.
    pub prompt: crate::prompt_dialog::PromptState,
    /// The paths the core was last asked about (`workspace.loadDashboard`).
    info_asked: Vec<String>,
    /// The frame that last drew the Dashboard: a gap means it came back on screen.
    last_frame: Option<u64>,
}

/// Entries matching the filter (case-insensitive, over the path), in list order.
pub fn filter_entries(paths: &[String], filter: &str) -> Vec<String> {
    let needle = filter.trim().to_lowercase();
    paths
        .iter()
        .filter(|p| needle.is_empty() || p.to_lowercase().contains(&needle))
        .cloned()
        .collect()
}

/// Margins between the window and the card (left/right, top, bottom), from the reference picture.
const CARD_MARGIN: (f32, f32, f32) = (31.0, 27.0, 31.0);
/// Padding inside the card.
const CARD_PADDING: f32 = 30.0;
/// Width from the card's right edge to the divider (divider at x = 988 of 1249).
const RIGHT_COLUMN: f32 = 261.0;
/// Width of the start buttons.
const BUTTON_WIDTH: f32 = 200.0;
/// The sentence under the search field while there is no recent repository (reference picture 001).
const EMPTY_LIST_TEXT: &str = "No repositories yet. Open or clone one to get started.";
/// Height of one recent-repository row.
const ROW_HEIGHT: f32 = 44.0;
/// A row's padding: 10 px left, 30 px right (`mac.css` `.dashboard-repo`; the right padding holds the chevron).
const ROW_PAD_LEFT: f32 = 10.0;
const ROW_PAD_RIGHT: f32 = 30.0;
/// The gap between a row's icon, text and star.
const ROW_GAP: f32 = 8.0;
/// The folder icon's size on the mac skin.
const ROW_ICON: f32 = 23.0;
/// The name's line box (14 px text) and the caption's (12 px text), stacked and centred in the row.
const NAME_LINE: f32 = 20.0;
const CAPTION_LINE: f32 = 16.0;
/// The star control: a 16 px icon with 3 px padding (`styles.css` `.dashboard-favorite`).
const STAR_ICON: f32 = 16.0;
const STAR_BOX: f32 = 22.0;
/// The chevron: a 7 px square whose right and bottom borders are turned -45°, 12 px from the row's right edge. The CSS border is
/// 1.6 px but Chrome snaps it to 1 device pixel (the reference's ink per row is that of a 1 px line).
const CHEVRON_RIGHT: f32 = 12.0;
const CHEVRON_STROKE: f32 = 1.0;
/// The chevron's centre line (0.5 px inside the square's right and bottom edges), rotated: the end, the corner and the other
/// end relative to the square's centre.
const CHEVRON_POINTS: [(f32, f32); 3] = [(-0.35, -4.60), (4.24, 0.00), (-0.35, 4.60)];

/// What a start link does when pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    /// Ask for a folder, then run this command with it.
    Pick(&'static str),
    /// Open the "Clone" dialog.
    CloneDialog,
    /// Open the "Create new repository" dialog.
    CreateDialog,
}

/// The three start links: test id, label, icon, action (labels as in the reference picture).
const START_LINKS: [(&str, &str, &str, Start); 3] = [
    (
        "dashboard-open",
        "Open Repository…",
        "folder",
        Start::Pick("workspace.open"),
    ),
    (
        "dashboard-clone",
        "Clone Repository…",
        "folder-down",
        Start::CloneDialog,
    ),
    (
        "dashboard-create",
        "Create Repository…",
        "folder-plus",
        Start::CreateDialog,
    ),
];

/// One row's data: the history entry reduced to what the row shows.
#[derive(Clone, Debug, PartialEq, Eq)]
struct RowData {
    path: String,
    favorite: bool,
    /// Milliseconds since the epoch of the last time the repository was opened.
    opened_ms: i64,
    /// The dashboard group the repository is in.
    category: Option<String>,
    /// The branch the repository is on, once the core has looked (`getRepoBranches`).
    branch: Option<String>,
    /// The folder is gone (`getDashboardInfo`).
    missing: bool,
    /// The home folder, which a path under it shows as `~`.
    home: String,
}

/// "just now", "yesterday" or the grid's relative text: when a repository was last opened (`formatOpened`).
pub fn opened_text(opened_ms: i64, now_ms: i64) -> String {
    const MINUTE_MS: i64 = 60_000;
    const DAY_MS: i64 = 86_400_000;
    let elapsed = now_ms - opened_ms;
    // 1. Under a minute, or a clock that moved back: "just now".
    if elapsed < MINUTE_MS {
        return "just now".to_owned();
    }
    // 2. A day up to two days: "yesterday".
    if (DAY_MS..2 * DAY_MS).contains(&elapsed) {
        return "yesterday".to_owned();
    }
    // 3. Anything else: the grid's text, from the age in whole seconds.
    relative_date(0, elapsed / 1_000)
}

/// The caption under a row's name: `<path with ~> · <branch> · opened <when>`; the branch is left out when there is none
/// (`renderRepoText`, mac).
pub fn repo_caption(path: &str, home: &str, branch: Option<&str>, opened_ms: i64, now_ms: i64) -> String {
    // 1. The path, the branch when there is a (non-empty) one, and when it was opened, joined by " · ".
    let mut parts = vec![abbreviate_home(path, home)];
    if let Some(branch) = branch.filter(|b| !b.is_empty()) {
        parts.push(branch.to_owned());
    }
    parts.push(format!("opened {}", opened_text(opened_ms, now_ms)));
    parts.join(" · ")
}

/// `/Users/me/dev/app` -> `~/dev/app` (`abbreviateHome`).
pub fn abbreviate_home(path: &str, home: &str) -> String {
    // 1. No home known: the path as it is.
    if home.is_empty() {
        return path.to_owned();
    }
    // 2. The home folder itself is `~`; a path inside it (after a `/`, not just the same letters) starts with `~`.
    if path == home {
        return "~".to_owned();
    }
    match path.strip_prefix(&format!("{home}/")) {
        Some(rest) => format!("~/{rest}"),
        None => path.to_owned(),
    }
}

/// The caption of a row whose folder is gone (`renderMissingRow`).
pub fn missing_caption(path: &str, home: &str) -> String {
    format!("{} · folder not found", abbreviate_home(path, home))
}

/// The paths to ask the core about (`workspace.loadDashboard`), when it must be asked: the Dashboard has just come on screen or the
/// listed paths are not the ones last asked about (`useAsyncValue(..., [entries])`); never for an empty history.
pub fn info_request(paths: &[String], asked: &[String], newly_shown: bool) -> Option<Vec<String>> {
    // 1. An empty history has nothing to look at.
    if paths.is_empty() {
        return None;
    }
    // 2. Ask when the Dashboard just came on screen, or when the paths are not the ones asked about before.
    (newly_shown || paths != asked).then(|| paths.to_vec())
}

/// Whether the Dashboard has just come on screen: no frame drew it before, or frames went by without it (a repository was on screen).
/// The same frame drawn again, or the next one, is the Dashboard staying.
pub fn shown_again(last: Option<u64>, now: u64) -> bool {
    match last {
        None => true,
        Some(last) => now > last + 1,
    }
}

/// What a folder answered to "Locate…" runs, once; a cancelled picker runs nothing and forgets the repository that was looked for.
pub fn located(state: &mut DashboardState, picked: Option<&str>) -> Vec<Intent> {
    let Some(stale) = state.menu.locating.take() else {
        return Vec::new();
    };
    match picked {
        Some(picked) => locate_intents(&stale, picked),
        None => Vec::new(),
    }
}

/// What the answer to "Locate…" runs: the stale entry goes first, then the folder picked opens (`locate`).
pub fn locate_intents(stale: &str, picked: &str) -> Vec<Intent> {
    vec![
        // 1. The stale entry goes first (opening the new location puts it in the list).
        Intent::run("recent.remove", serde_json::json!(stale)),
        // 2. Then the folder that was picked opens.
        Intent::run("workspace.open", serde_json::json!({ "path": picked })),
    ]
}

/// The icon of a row: the star for a favourite, the git folder otherwise (`renderRepoRow`).
pub fn row_icon(is_favorite: bool) -> &'static str {
    if is_favorite {
        return "star";
    }
    "dashboard-folder-git"
}

/// The icon's colour: the accent for the first listed repository, `--label-2` for every other (`mac.css`).
pub fn icon_tint(d: &Design, first_listed: bool) -> Color32 {
    if first_listed {
        return d.accent;
    }
    d.label_2
}

/// The star control's name for assistive technology and the e2e inspector.
pub fn favorite_label(is_favorite: bool) -> &'static str {
    if is_favorite {
        return "Remove from favorites";
    }
    "Add to favorites"
}

/// How visible the star is: always for a favourite and under the pointer, faint while the row is hovered, otherwise hidden
/// (`styles.css` `.dashboard-favorite`).
pub fn star_opacity(is_favorite: bool, row_hovered: bool, star_hovered: bool) -> f32 {
    if is_favorite || star_hovered {
        return 1.0;
    }
    if row_hovered {
        return 0.45;
    }
    0.0
}

/// Milliseconds since the epoch (the original's `Date.now()`).
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0))
}

/// The history as rows, in list order.
fn history_rows(view: &ReadView<'_>) -> Vec<RowData> {
    // What the core found out about the listed folders (their branches, the ones that are gone); nothing before it answered.
    let info = view
        .slice::<WorkspaceState>()
        .and_then(WorkspaceState::dashboard)
        .cloned()
        .unwrap_or_default();
    view.slice::<RecentState>()
        .map(|r| {
            r.recent(LIST_LIMIT)
                .into_iter()
                .map(|e| RowData {
                    branch: info
                        .branches
                        .iter()
                        .find(|(path, _)| *path == e.path)
                        .map(|(_, branch)| branch.clone()),
                    missing: info.missing.contains(&e.path),
                    home: info.home.clone(),
                    path: e.path,
                    favorite: e.is_favorite,
                    category: e.category,
                    // A stored time is a JSON number; a float one is rounded, an unreadable one reads as the epoch.
                    opened_ms: e
                        .last_opened_at
                        .as_i64()
                        .or_else(|| e.last_opened_at.as_f64().map(|f| f.round() as i64))
                        .unwrap_or(0),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The two lists the Dashboard shows: the rail's Pinned list and the main list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Lists {
    pinned: Vec<RowData>,
    listed: Vec<RowData>,
}

/// `buildGroups` and `getListGroups` of the mac layout: the rows matching `filter` (a path, trimmed, in any case), the pinned ones in
/// the rail, and the main list as each category (alphabetical, the group's rows in history order) followed by the rest. A pinned
/// repository is in the rail only, whatever its category.
fn build_lists(rows: &[RowData], filter: &str) -> Lists {
    // 1. The rows whose path holds the filter.
    let needle = filter.trim().to_lowercase();
    let visible: Vec<&RowData> = rows
        .iter()
        .filter(|r| needle.is_empty() || r.path.to_lowercase().contains(&needle))
        .collect();
    // 2. The rail: the pinned ones.
    let pinned = visible
        .iter()
        .filter(|r| r.favorite)
        .map(|r| (*r).clone())
        .collect();
    // 3. The categories of the rows that stay in the list, each once, sorted.
    let mut names: Vec<&str> = visible
        .iter()
        .filter(|r| !r.favorite)
        .filter_map(|r| r.category.as_deref())
        .collect();
    names.sort_unstable();
    names.dedup();
    // 4. The list: a category's rows after the previous category's, then the rows with none.
    let mut listed: Vec<RowData> = Vec::new();
    for name in names {
        listed.extend(
            visible
                .iter()
                .filter(|r| !r.favorite && r.category.as_deref() == Some(name))
                .map(|r| (*r).clone()),
        );
    }
    listed.extend(
        visible
            .iter()
            .filter(|r| !r.favorite && r.category.is_none())
            .map(|r| (*r).clone()),
    );
    Lists { pinned, listed }
}

/// Every repository of the history (not only the first `LIST_LIMIT`), as the row menu sees it.
fn menu_targets(view: &ReadView<'_>) -> Vec<crate::dashboard_menu::Target> {
    view.slice::<RecentState>()
        .map(|r| {
            r.all()
                .into_iter()
                .map(|e| crate::dashboard_menu::Target {
                    path: e.path,
                    favorite: e.is_favorite,
                    category: e.category,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Last path component, the name a row shows.
pub fn repo_name(path: &str) -> String {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_owned()
}

/// Draws the dashboard: a card on the window colour with the recent list on the left and the start buttons and pinned
/// repositories on the right.
pub fn dashboard(ui: &mut Ui, view: &ReadView<'_>, state: &mut DashboardState, out: &mut Vec<Intent>) {
    let d = Design::of(ui.visuals().dark_mode);
    // 0. A Prompt for a new category's name takes Escape and Enter before anything below it is drawn.
    let prompt_keys = crate::prompt_dialog::take_keys(ui.ctx(), &mut state.prompt);
    // 0b. The core looks at the listed folders (which are gone, which branch each is on) when the Dashboard comes on screen and when
    //     the list changes; the answer is read by the rows.
    let frame = ui.ctx().cumulative_pass_nr();
    let paths: Vec<String> = menu_targets(view).into_iter().map(|t| t.path).collect();
    if let Some(ask) = info_request(&paths, &state.info_asked, shown_again(state.last_frame, frame)) {
        out.push(Intent::run(
            "workspace.loadDashboard",
            serde_json::json!({ "paths": ask }),
        ));
        state.info_asked = ask;
    }
    state.last_frame = Some(frame);
    // 1. The window colour fills everything; the card sits inside its margins.
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, d.window);
    let card = card_rect(full);
    paint_card(ui, card, &d);
    // 2. The whole dashboard is one node (the e2e suites wait for it).
    let root = ui.interact(full, ui.id().with("dashboard-root"), Sense::hover());
    tag(ui.ctx(), &root, Some("dashboard"));
    let left = card.min.x + CARD_PADDING;
    let divider_x = card.max.x - RIGHT_COLUMN;
    // 3. Titles.
    paint_title(ui, card, &d);
    // 4. Left column: label, search, list.
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(Rect::from_min_max(
            egui::pos2(left, card.min.y + 94.0),
            egui::pos2(divider_x - CARD_PADDING, card.max.y),
        )),
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            section_label(ui, "Recent repositories");
            ui.add_space(8.0);
            search_input(
                ui,
                &mut state.filter,
                "Search repositories…",
                divider_x - CARD_PADDING - left,
                Some("dashboard-search"),
            );
            ui.add_space(10.0);
            render_list(ui, view, &state.filter, &mut state.menu, &d, out);
        },
    );
    // 5. The divider and the right column.
    ui.painter().line_segment(
        [
            egui::pos2(divider_x, card.min.y + 94.0),
            egui::pos2(divider_x, card.max.y - 1.0),
        ],
        Stroke::new(1.0_f32, d.separator),
    );
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(Rect::from_min_max(
            egui::pos2(divider_x + 31.0, card.min.y + 94.0),
            egui::pos2(card.max.x - 30.0, card.max.y),
        )),
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            render_start(ui, state, out);
            ui.add_space(10.0);
            render_pinned(ui, view, &state.filter, &mut state.menu, &d, out);
        },
    );
    // 6. The dialogs the dashboard opens, over everything.
    crate::init_dialog::show(ui.ctx(), view, &mut state.init, out);
    crate::clone_dialog::show(ui.ctx(), view, &mut state.clone, out);
    // 7. The row menu, then the Prompt it may have opened; a name typed there becomes the repository's category.
    crate::dashboard_menu::show(
        ui.ctx(),
        &menu_targets(view),
        &mut state.menu,
        &mut state.prompt,
        out,
    );
    crate::prompt_dialog::show(ui.ctx(), &mut state.prompt, prompt_keys);
    out.extend(crate::dashboard_menu::take_category_answer(
        &mut state.menu,
        &mut state.prompt,
    ));
}

/// The card's inner box (inside its 1 px border) in a window area `full`.
pub fn card_rect(full: Rect) -> Rect {
    Rect::from_min_max(
        full.min + Vec2::new(CARD_MARGIN.0, CARD_MARGIN.1),
        full.max - Vec2::new(CARD_MARGIN.0, CARD_MARGIN.2),
    )
}

/// The card's fill, border and shadow around the inner box `card`.
fn paint_card(ui: &Ui, card: Rect, d: &Design) {
    let frame = card_frame(d);
    // 1. The border lies one pixel outside the inner box (CSS border-box).
    let outer = card.expand(1.0);
    ui.painter()
        .add(frame.shadow.as_shape(outer, CornerRadius::same(8)));
    ui.painter().rect_filled(outer, CornerRadius::same(8), d.content);
    ui.painter().rect_stroke(
        outer,
        CornerRadius::same(8),
        frame.stroke,
        egui::StrokeKind::Inside,
    );
}

/// "GitExt" (`.text-title-lg`: 22 px, weight 650, letter-spacing -0.2 px) and the sentence under it.
fn paint_title(ui: &Ui, card: Rect, d: &Design) {
    let left = card.min.x + CARD_PADDING;
    // Why: egui's text helpers have no letter-spacing; a layout job carries it.
    let title = egui::text::LayoutJob::single_section(
        "GitExt".to_owned(),
        egui::text::TextFormat {
            font_id: FontId::new(22.0, weight_family(600)),
            color: d.label,
            extra_letter_spacing: -0.2,
            ..Default::default()
        },
    );
    let galley = ui.painter().layout_job(title);
    ui.painter()
        .galley(egui::pos2(left, card.min.y + 23.0), galley, d.label);
    ui.painter().text(
        egui::pos2(left, card.min.y + 55.0),
        Align2::LEFT_TOP,
        "Open a repository to get started, or pick up where you left off.",
        FontId::new(13.0, weight_family(400)),
        d.label_2,
    );
}

/// The recent list: the empty-state sentence, or one row per matching repository.
fn render_list(
    ui: &mut Ui,
    view: &ReadView<'_>,
    filter: &str,
    menu: &mut crate::dashboard_menu::MenuState,
    d: &Design,
    out: &mut Vec<Intent>,
) {
    let shown = build_lists(&history_rows(view), filter).listed;
    let area = ui.available_rect_before_wrap();
    // 1. The list rectangle is one node, with or without rows.
    let list = ui.interact(area, ui.id().with("dashboard-list"), Sense::hover());
    tag(ui.ctx(), &list, Some("dashboard-list"));
    // 2. Nothing to list (no history, a filter that matches nothing, or every repository pinned): the sentence of the reference
    //    picture, as a label so assistive technology and the e2e inspector see it (`renderEmpty`).
    if shown.is_empty() {
        let rect = Rect::from_min_size(
            egui::pos2(area.min.x + 10.0, area.min.y + 28.0),
            Vec2::new(area.width() - 20.0, 16.0),
        );
        // Why: `ui.put` centres its widget; a scope keeps the default left-aligned layout.
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            let response = ui.add(
                egui::Label::new(
                    egui::RichText::new(EMPTY_LIST_TEXT)
                        .font(FontId::new(13.0, weight_family(400)))
                        .color(d.label_2),
                )
                .selectable(false),
            );
            // egui exposes a non-selectable label's text as the node value; the name makes it findable by label, and the test id
            // (the original's `.dashboard-empty` paragraph) lets the e2e inspector read it.
            name(ui.ctx(), &response, EMPTY_LIST_TEXT);
            tag(ui.ctx(), &response, Some("dashboard-empty"));
        });
        return;
    }
    // 3. Rows: the first listed one that is a button has the accent folder (`:first-of-type`; a missing folder is a `div`).
    let now = now_ms();
    let accent = accent_row(&shown);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (index, row) in shown.iter().enumerate() {
                render_any_row(ui, row, accent == Some(index), now, menu, d, out);
            }
        });
}

/// The index of the row whose folder is the accent one: the first that is a plain row (`.dashboard-repo:first-of-type`; the row of a
/// folder that is gone is another kind of element).
fn accent_row(rows: &[RowData]) -> Option<usize> {
    rows.iter().position(|r| !r.missing)
}

/// A row of either kind: the repository's, or the warning row of a folder that is gone (`renderRepoRow`).
fn render_any_row(
    ui: &mut Ui,
    row: &RowData,
    first_listed: bool,
    now_ms: i64,
    menu: &mut crate::dashboard_menu::MenuState,
    d: &Design,
    out: &mut Vec<Intent>,
) {
    if row.missing {
        render_missing_row(ui, row, menu, d, out);
        return;
    }
    render_row(ui, row, first_listed, now_ms, menu, d, out);
}

/// The room a missing-folder row takes (`.dashboard-repo-missing`): a 2 px margin above, 10 px of padding above and below the two text
/// lines, the corners 8 px round, 12 px at the sides, 8 px between the icon, the text and the button.
const MISSING_MARGIN_TOP: f32 = 2.0;
const MISSING_PAD_Y: f32 = 10.0;
const MISSING_PAD_X: f32 = 12.0;
const MISSING_GAP: f32 = 8.0;
const MISSING_ICON: f32 = 17.0;
/// `Button size="small"` (`.ui-button-sm`): 26 px high, 11 px at the sides, 13 px text.
const LOCATE_HEIGHT: f32 = 26.0;
const LOCATE_PAD_X: f32 = 11.0;

/// A folder that is gone: the danger row with its "Locate…" button (`renderMissingRow`). Its menu is the repository's own; a click
/// on the row itself does nothing.
fn render_missing_row(
    ui: &mut Ui,
    row: &RowData,
    menu: &mut crate::dashboard_menu::MenuState,
    d: &Design,
    out: &mut Vec<Intent>,
) {
    // 1. The row: 2 px under the one above, as high as its two text lines and the padding.
    ui.add_space(MISSING_MARGIN_TOP);
    let height = 2.0 * MISSING_PAD_Y + NAME_LINE + CAPTION_LINE;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
    tag(ui.ctx(), &response, Some("dashboard-repo-missing"));
    name(ui.ctx(), &response, &row.path);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(8), d.danger_tint);
    // 2. The warning icon in the danger ink, centred on the row.
    let icon = Rect::from_center_size(
        egui::pos2(rect.min.x + MISSING_PAD_X + MISSING_ICON / 2.0, rect.center().y),
        Vec2::splat(MISSING_ICON),
    );
    if let Some(image) = icons::image("warning", MISSING_ICON, d.danger) {
        image.paint_at(ui, icon);
    }
    // 3. The button at the right end, centred on the row.
    let spec = NativeButton {
        label: Some("Locate…"),
        height: LOCATE_HEIGHT,
        font_size: 13.0,
        padding_x: LOCATE_PAD_X,
        test_id: Some("dashboard-locate"),
        ..Default::default()
    };
    let button_width = gx_ui_kit::widgets::native::button_auto_width(ui, &spec);
    let button_rect = Rect::from_min_size(
        egui::pos2(
            rect.max.x - MISSING_PAD_X - button_width,
            rect.center().y - LOCATE_HEIGHT / 2.0,
        ),
        Vec2::new(button_width, LOCATE_HEIGHT),
    );
    let locate = gx_ui_kit::widgets::native::native_button_at(ui, button_rect, &spec);
    // 4. The name and the caption between them, cut with an ellipsis.
    let text_left = icon.max.x + MISSING_GAP;
    let text_width = button_rect.min.x - MISSING_GAP - text_left;
    let block_top = rect.min.y + MISSING_PAD_Y;
    let name_font = FontId::new(14.0, weight_family(600));
    let caption_font = FontId::new(12.0, weight_family(400));
    let name_text = fitted_text(ui, &repo_name(&row.path), &name_font, text_width);
    ui.painter().text(
        egui::pos2(text_left, block_top + NAME_LINE / 2.0),
        Align2::LEFT_CENTER,
        name_text,
        name_font,
        d.label_2,
    );
    let caption = missing_caption(&row.path, &row.home);
    ui.painter().text(
        egui::pos2(text_left, block_top + NAME_LINE + CAPTION_LINE / 2.0),
        Align2::LEFT_CENTER,
        fitted_text(ui, &caption, &caption_font, text_width),
        caption_font,
        d.danger,
    );
    tag_caption(ui, &response, text_left, block_top, text_width, &caption);
    // 5. "Locate…" asks for the folder the repository lives in now; a right click opens the repository's menu.
    if locate.clicked() {
        menu.locating = Some(row.path.clone());
        out.push(Intent::Browse {
            field: crate::BrowseField::Locate,
        });
        return;
    }
    if let (true, Some(at)) = (response.secondary_clicked(), response.interact_pointer_pos()) {
        menu.open_at(&row.path, at);
    }
}

/// The caption of a row as a node of its own (`dashboard-repo-caption`), for the e2e inspector: the original reads it from the row's text.
fn tag_caption(ui: &Ui, row: &egui::Response, left: f32, top: f32, width: f32, caption: &str) {
    let rect = Rect::from_min_size(
        egui::pos2(left, top + NAME_LINE),
        Vec2::new(width.max(0.0), CAPTION_LINE),
    );
    let node = ui.interact(rect, row.id.with("caption"), Sense::hover());
    tag(ui.ctx(), &node, Some("dashboard-repo-caption"));
    name(ui.ctx(), &node, caption);
}

/// One recent repository: the folder icon, the name over a caption, the chevron and the star; a click opens it, a click on the
/// star toggles the favourite instead.
fn render_row(
    ui: &mut Ui,
    row: &RowData,
    first_listed: bool,
    now_ms: i64,
    menu: &mut crate::dashboard_menu::MenuState,
    d: &Design,
    out: &mut Vec<Intent>,
) {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::click());
    tag(ui.ctx(), &response, Some("dashboard-repo"));
    name(ui.ctx(), &response, &row.path);
    // 1. The star control sits on top of the row, so a press on it does not reach the row.
    let star_rect = Rect::from_min_size(
        egui::pos2(
            rect.max.x - ROW_PAD_RIGHT - STAR_BOX,
            rect.center().y - STAR_BOX / 2.0,
        ),
        Vec2::splat(STAR_BOX),
    );
    let star = ui.interact(star_rect, response.id.with("favorite"), Sense::click());
    tag(ui.ctx(), &star, Some("dashboard-favorite"));
    name(ui.ctx(), &star, favorite_label(row.favorite));
    let row_hot = response.hovered() || star.hovered();
    // 2. The hover tint.
    let fill = if row_hot {
        d.control_hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    // 3. The icon, centred vertically; it is skipped, not fatal, when the kit has no such name.
    if let Some(image) = icons::image(row_icon(row.favorite), ROW_ICON, icon_tint(d, first_listed)) {
        image.paint_at(
            ui,
            Rect::from_min_size(
                egui::pos2(rect.min.x + ROW_PAD_LEFT, rect.center().y - ROW_ICON / 2.0),
                Vec2::splat(ROW_ICON),
            ),
        );
    }
    // 4. The two text lines, stacked and centred: they end before the star, cut with an ellipsis.
    let text_left = rect.min.x + ROW_PAD_LEFT + ROW_ICON + ROW_GAP;
    let text_width = star_rect.min.x - ROW_GAP - text_left;
    let block_top = rect.center().y - (NAME_LINE + CAPTION_LINE) / 2.0;
    let name_font = FontId::new(14.0, weight_family(600));
    let caption_font = FontId::new(12.0, weight_family(400));
    let name_text = fitted_text(ui, &repo_name(&row.path), &name_font, text_width);
    ui.painter().text(
        egui::pos2(text_left, block_top + NAME_LINE / 2.0),
        Align2::LEFT_CENTER,
        name_text,
        name_font,
        d.label,
    );
    let caption_text = repo_caption(&row.path, &row.home, row.branch.as_deref(), row.opened_ms, now_ms);
    let caption = fitted_text(ui, &caption_text, &caption_font, text_width);
    ui.painter().text(
        egui::pos2(text_left, block_top + NAME_LINE + CAPTION_LINE / 2.0),
        Align2::LEFT_CENTER,
        caption,
        caption_font,
        d.label_2,
    );
    tag_caption(ui, &response, text_left, block_top, text_width, &caption_text);
    // 5. The chevron at the row's end, and the star over it when it is visible.
    paint_chevron(ui, rect, d);
    paint_star(
        ui,
        star_rect,
        star_opacity(row.favorite, row_hot, star.hovered()),
        d,
    );
    // 6. A right click on the row opens its menu with the corner at the pointer.
    if let (true, Some(at)) = (response.secondary_clicked(), response.interact_pointer_pos()) {
        menu.open_at(&row.path, at);
        return;
    }
    // 7. A press on the star toggles the favourite; one on the row opens the repository.
    if star.clicked() {
        out.push(Intent::run(
            "recent.setFavorite",
            serde_json::json!({ "path": row.path, "favorite": !row.favorite }),
        ));
        return;
    }
    if response.clicked() {
        out.push(Intent::run(
            "workspace.open",
            serde_json::json!({ "path": row.path }),
        ));
    }
}

/// `text` cut with a trailing `…` to fit `max_width` at `font` (`text-overflow: ellipsis`).
fn fitted_text(ui: &Ui, text: &str, font: &FontId, max_width: f32) -> String {
    let width_of = |s: &str| {
        ui.painter()
            .layout_no_wrap(s.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x
    };
    ellipsize(text, max_width, width_of)
}

/// The chevron: the right and bottom borders of a 7 px square turned -45°, centred 12 px from the row's right edge (`mac.css`
/// `.dashboard-repo::after`).
fn paint_chevron(ui: &Ui, row: Rect, d: &Design) {
    let square = 7.0;
    // The square's top is `top: 50%; margin-top: -4px`, so its centre is half a pixel above the row's.
    let centre = egui::pos2(row.max.x - CHEVRON_RIGHT - square / 2.0, row.center().y - 0.5);
    let points: Vec<egui::Pos2> = CHEVRON_POINTS
        .iter()
        .map(|(x, y)| centre + Vec2::new(*x, *y))
        .collect();
    ui.painter()
        .add(egui::Shape::line(points, Stroke::new(CHEVRON_STROKE, d.label_3)));
}

/// The star icon inside its control box, at `opacity` (0 draws nothing).
fn paint_star(ui: &Ui, star_rect: Rect, opacity: f32, d: &Design) {
    // 1. Hidden: nothing to draw.
    if opacity <= 0.0 {
        return;
    }
    // 2. The icon takes the text colour; a faint star is the same colour at lower opacity.
    let tint = d.label.gamma_multiply(opacity);
    if let Some(image) = icons::image("star", STAR_ICON, tint) {
        image.paint_at(
            ui,
            Rect::from_center_size(star_rect.center(), Vec2::splat(STAR_ICON)),
        );
    }
}

/// GET STARTED: the three buttons, 40 px apart.
fn render_start(ui: &mut Ui, state: &mut DashboardState, out: &mut Vec<Intent>) {
    section_label(ui, "Get started");
    ui.add_space(10.0);
    for (id, label, icon, action) in START_LINKS {
        let response = native_button(
            ui,
            &NativeButton {
                label: Some(label),
                icon: Some(icon),
                width: Some(BUTTON_WIDTH),
                font_size: 14.0,
                align: ContentAlign::Start,
                test_id: Some(id),
                ..Default::default()
            },
        );
        ui.add_space(8.0);
        if response.clicked() {
            press_start(action, state, out);
        }
    }
}

/// What pressing a start link does: a folder picker, or the Create dialog.
fn press_start(action: Start, state: &mut DashboardState, out: &mut Vec<Intent>) {
    match action {
        Start::Pick(command) => out.push(Intent::PickFolder {
            command: command.to_owned(),
        }),
        Start::CloneDialog => crate::clone_dialog::open(&mut state.clone),
        Start::CreateDialog => crate::init_dialog::open(&mut state.init),
    }
}

/// PINNED: the favourite repositories, or the hint with a star.
fn render_pinned(
    ui: &mut Ui,
    view: &ReadView<'_>,
    filter: &str,
    menu: &mut crate::dashboard_menu::MenuState,
    d: &Design,
    out: &mut Vec<Intent>,
) {
    section_label(ui, "Pinned");
    ui.add_space(14.0);
    // The search narrows the rail too (`buildGroups` filters before it groups).
    let pinned = build_lists(&history_rows(view), filter).pinned;
    // 1. Favourites are rows like the recent ones (none of them has the accent folder).
    if !pinned.is_empty() {
        let now = now_ms();
        for row in &pinned {
            render_any_row(ui, row, false, now, menu, d, out);
        }
        return;
    }
    // 2. None yet: a star and the hint, centred in the column.
    let width = ui.available_width();
    let top = ui.cursor().min;
    let centre_x = top.x + width / 2.0;
    if let Some(image) = icons::image("star", EMPTY_STATE_ICON, d.label_3) {
        image.paint_at(
            ui,
            Rect::from_center_size(egui::pos2(centre_x, top.y + 25.5), Vec2::splat(EMPTY_STATE_ICON)),
        );
    }
    ui.painter().text(
        egui::pos2(centre_x, top.y + 63.0),
        Align2::CENTER_CENTER,
        "Star a repository to pin it here",
        FontId::new(13.0, weight_family(400)),
        d.label_2,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reference picture 001 (1280 x 773 window): the border pixels are x=30, y=26, x=1249, y=742, so the inner box is
    /// 31,27 to 1249,742 and the outer box (inner expanded by the 1 px border) is 30,26 to 1250,743.
    #[test]
    fn the_card_sits_where_the_reference_puts_it() {
        let full = Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(1280.0, 773.0));
        let inner = card_rect(full);
        assert_eq!(
            [inner.min.x, inner.min.y, inner.max.x, inner.max.y],
            [31.0, 27.0, 1249.0, 742.0]
        );
        let outer = inner.expand(1.0);
        assert_eq!(
            [outer.min.x, outer.min.y, outer.max.x, outer.max.y],
            [30.0, 26.0, 1250.0, 743.0]
        );
    }

    /// `formatOpened` of the original: under a minute "just now", a day to two days "yesterday", otherwise the grid's relative text.
    #[test]
    fn the_caption_says_when_the_repository_was_opened() {
        let now = 1_700_000_000_000_i64;
        let at = |ago_ms: i64| repo_caption("/p/app", "", None, now - ago_ms, now);
        assert_eq!(at(0), "/p/app · opened just now");
        assert_eq!(at(59_999), "/p/app · opened just now");
        assert_eq!(at(60_000), "/p/app · opened 1 minute ago");
        assert_eq!(at(3 * 3_600_000), "/p/app · opened 3 hours ago");
        assert_eq!(at(86_400_000), "/p/app · opened yesterday");
        assert_eq!(at(2 * 86_400_000 - 1), "/p/app · opened yesterday");
        assert_eq!(at(2 * 86_400_000), "/p/app · opened 2 days ago");
        // A time in the future (a clock that moved back) still reads as just now.
        assert_eq!(at(-5_000), "/p/app · opened just now");
    }

    /// `abbreviateHome`: a path inside the home folder (or the home folder itself) starts with `~`; a path that only begins with the
    /// same letters, or no home at all, is left alone.
    #[test]
    fn a_path_in_the_home_folder_is_shortened_to_a_tilde() {
        assert_eq!(abbreviate_home("/Users/me/dev/app", "/Users/me"), "~/dev/app");
        assert_eq!(abbreviate_home("/Users/me", "/Users/me"), "~");
        assert_eq!(abbreviate_home("/Users/mex/app", "/Users/me"), "/Users/mex/app");
        assert_eq!(abbreviate_home("/srv/app", "/Users/me"), "/srv/app");
        assert_eq!(abbreviate_home("/Users/me/app", ""), "/Users/me/app");
    }

    /// `renderRepoText` (mac): the caption is the path, the branch and "opened ...", the parts that exist joined with " · ".
    #[test]
    fn the_caption_has_the_path_the_branch_and_when() {
        let now = 1_700_000_000_000_i64;
        let at = now - 3 * 3_600_000;
        assert_eq!(
            repo_caption("/Users/me/dev/app", "/Users/me", Some("topic"), at, now),
            "~/dev/app · topic · opened 3 hours ago"
        );
        // No branch (a detached HEAD, or the answer has not come yet): the part is left out.
        assert_eq!(
            repo_caption("/Users/me/dev/app", "/Users/me", None, at, now),
            "~/dev/app · opened 3 hours ago"
        );
        // An empty branch name is no branch either (`filter(part !== "")`).
        assert_eq!(
            repo_caption("/srv/app", "", Some(""), at, now),
            "/srv/app · opened 3 hours ago"
        );
    }

    /// `renderMissingRow`: the caption of a folder that is gone is its path (shortened) and "folder not found".
    #[test]
    fn a_missing_folder_says_so() {
        assert_eq!(
            missing_caption("/Users/me/dev/app", "/Users/me"),
            "~/dev/app · folder not found"
        );
        assert_eq!(missing_caption("/srv/app", ""), "/srv/app · folder not found");
    }

    /// The core is asked when the Dashboard has just come on screen, or when the listed paths are not the ones last asked about; never
    /// for an empty history, and not again while nothing changed.
    #[test]
    fn the_dashboard_info_is_asked_when_it_may_have_changed() {
        let a = vec!["/p/a".to_owned(), "/p/b".to_owned()];
        let b = vec!["/p/a".to_owned()];
        // Nothing asked yet.
        assert_eq!(info_request(&a, &[], false), Some(a.clone()));
        // The same paths while the Dashboard stays on screen: nothing.
        assert_eq!(info_request(&a, &a, false), None);
        // The same paths but the Dashboard came back: ask again (a folder may have gone).
        assert_eq!(info_request(&a, &a, true), Some(a.clone()));
        // The list changed (an entry removed or added).
        assert_eq!(info_request(&b, &a, false), Some(b.clone()));
        // An empty history asks nothing, shown again or not.
        assert_eq!(info_request(&[], &a, false), None);
        assert_eq!(info_request(&[], &[], true), None);
    }

    /// `locate`: the stale entry is removed first, then the folder that was picked opens.
    #[test]
    fn locating_removes_the_stale_entry_and_opens_the_new_folder() {
        assert_eq!(
            locate_intents("/old/app", "/new/app"),
            vec![
                Intent::run("recent.remove", serde_json::json!("/old/app")),
                Intent::run("workspace.open", serde_json::json!({ "path": "/new/app" })),
            ]
        );
    }

    /// The Dashboard counts as shown again after passes that did not draw it (a repository was on screen), not for the next pass or the
    /// same pass drawn twice.
    #[test]
    fn the_dashboard_is_shown_again_after_frames_without_it() {
        assert!(shown_again(None, 7), "the first time");
        assert!(!shown_again(Some(7), 7), "the same pass again");
        assert!(!shown_again(Some(7), 8), "the next pass");
        assert!(shown_again(Some(7), 9), "a pass went by without it");
    }

    /// "Locate…" answered with a folder runs once, for the repository that was looked for; a cancelled picker runs nothing and forgets it.
    #[test]
    fn an_answer_to_locate_runs_once_and_a_cancel_runs_nothing() {
        let mut state = DashboardState::default();
        // Nothing was being located: an answer does nothing.
        assert!(located(&mut state, Some("/new")).is_empty());
        state.menu.locating = Some("/old".to_owned());
        assert_eq!(located(&mut state, Some("/new")), locate_intents("/old", "/new"));
        assert_eq!(state.menu.locating, None);
        assert!(located(&mut state, Some("/other")).is_empty(), "only once");
        // A cancelled picker.
        state.menu.locating = Some("/old".to_owned());
        assert!(located(&mut state, None).is_empty());
        assert_eq!(state.menu.locating, None);
    }

    /// A favourite shows the star, any other repository the git folder (`renderRepoRow`).
    #[test]
    fn the_row_icon_follows_the_favourite_flag() {
        assert_eq!(row_icon(true), "star");
        assert_eq!(row_icon(false), "dashboard-folder-git");
    }

    /// `.dashboard-repo:first-of-type`: the accent folder is the first row that is a plain row; a missing folder's row (another element)
    /// is skipped, and a list of only missing folders has none.
    #[test]
    fn the_accent_folder_skips_a_missing_row() {
        let mut gone = data("/p/gone", false, None);
        gone.missing = true;
        let here = data("/p/here", false, None);
        assert_eq!(accent_row(&[here.clone(), here.clone()]), Some(0));
        assert_eq!(accent_row(&[gone.clone(), here.clone()]), Some(1));
        assert_eq!(accent_row(&[gone.clone(), gone]), None);
        assert_eq!(accent_row(&[]), None);
    }

    /// Only the most recent repository's folder is the accent one; every other icon is `--label-2` (`mac.css`).
    #[test]
    fn only_the_first_listed_folder_is_accent() {
        let d = Design::of(false);
        assert_eq!(icon_tint(&d, true), d.accent);
        assert_eq!(icon_tint(&d, false), d.label_2);
    }

    /// `.dashboard-favorite`: hidden until the row is hovered, faint (0.45) then, full under the pointer and for a favourite.
    #[test]
    fn the_star_shows_when_the_row_is_hovered_or_on() {
        assert_eq!(star_opacity(false, false, false), 0.0);
        assert_eq!(star_opacity(false, true, false), 0.45);
        assert_eq!(star_opacity(false, true, true), 1.0);
        assert_eq!(star_opacity(true, false, false), 1.0);
    }

    /// The star's name says what a press does.
    #[test]
    fn the_star_is_named_after_its_action() {
        assert_eq!(favorite_label(false), "Add to favorites");
        assert_eq!(favorite_label(true), "Remove from favorites");
    }

    fn data(path: &str, favorite: bool, category: Option<&str>) -> RowData {
        RowData {
            path: path.to_owned(),
            favorite,
            opened_ms: 0,
            category: category.map(str::to_owned),
            branch: None,
            missing: false,
            home: String::new(),
        }
    }

    fn paths(rows: &[RowData]) -> Vec<&str> {
        rows.iter().map(|r| r.path.as_str()).collect()
    }

    /// `buildGroups` + `getListGroups` (mac): the Pinned group is the rail's, so the list leaves it out; the list is each category
    /// (alphabetical) and then the rest, every group in history order; a pinned repository is in the rail only, whatever its category.
    #[test]
    fn pinned_rows_leave_the_list_and_categories_come_before_the_rest() {
        let rows = [
            data("/p/a", false, None),
            data("/p/b", true, None),
            data("/p/c", false, Some("Work")),
            data("/p/d", false, Some("OSS")),
            data("/p/e", false, None),
            data("/p/f", true, Some("Work")),
            data("/p/g", false, Some("Work")),
        ];
        let lists = build_lists(&rows, "");
        assert_eq!(paths(&lists.pinned), ["/p/b", "/p/f"]);
        assert_eq!(paths(&lists.listed), ["/p/d", "/p/c", "/p/g", "/p/a", "/p/e"]);
    }

    /// The filter is the path, trimmed and in any case, for the list and the rail alike (`buildGroups` filters before it groups).
    #[test]
    fn the_filter_cuts_both_lists_by_path() {
        let rows = [
            data("/p/Alpha", false, None),
            data("/p/beta", true, None),
            data("/q/betamax", false, Some("Work")),
        ];
        let lists = build_lists(&rows, "  BETA ");
        assert_eq!(paths(&lists.pinned), ["/p/beta"]);
        assert_eq!(paths(&lists.listed), ["/q/betamax"]);
        let none = build_lists(&rows, "zzz");
        assert!(none.pinned.is_empty() && none.listed.is_empty());
    }

    /// A row shows the last path component, for both separators and with a trailing one.
    #[test]
    fn repo_name_is_the_last_component() {
        assert_eq!(repo_name("/home/dev/app"), "app");
        assert_eq!(repo_name("C:\\work\\app\\"), "app");
        assert_eq!(repo_name("app"), "app");
    }
}
