//! The dashboard: start links, search, and the recent repositories (`$SRC` dashboard.tsx, walking-skeleton part).

use egui::{Align2, Color32, CornerRadius, FontId, Rect, Sense, Stroke, Ui, Vec2};
use gx_feature_recent::RecentState;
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

/// The caption under a row's name: `<path> · opened <when>` (`renderRepoText`, without the branch and the `~` shortening).
pub fn repo_caption(path: &str, opened_ms: i64, now_ms: i64) -> String {
    format!("{path} · opened {}", opened_text(opened_ms, now_ms))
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
    view.slice::<RecentState>()
        .map(|r| {
            r.recent(LIST_LIMIT)
                .into_iter()
                .map(|e| RowData {
                    path: e.path,
                    favorite: e.is_favorite,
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
            render_list(ui, view, state, &d, out);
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
            render_pinned(ui, view, &d, out);
        },
    );
    // 6. The dialogs the dashboard opens, over everything.
    crate::init_dialog::show(ui.ctx(), view, &mut state.init, out);
    crate::clone_dialog::show(ui.ctx(), view, &mut state.clone, out);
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
fn render_list(ui: &mut Ui, view: &ReadView<'_>, state: &DashboardState, d: &Design, out: &mut Vec<Intent>) {
    let rows = history_rows(view);
    let paths: Vec<String> = rows.iter().map(|r| r.path.clone()).collect();
    let shown_paths = filter_entries(&paths, &state.filter);
    let shown: Vec<&RowData> = rows.iter().filter(|r| shown_paths.contains(&r.path)).collect();
    let area = ui.available_rect_before_wrap();
    // 1. The list rectangle is one node, with or without rows.
    let list = ui.interact(area, ui.id().with("dashboard-list"), Sense::hover());
    tag(ui.ctx(), &list, Some("dashboard-list"));
    // 2. Nothing yet: the sentence of the reference picture, as a label so assistive technology and the e2e inspector see it.
    if rows.is_empty() {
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
            // egui exposes a non-selectable label's text as the node value; the name makes it findable by label.
            name(ui.ctx(), &response, EMPTY_LIST_TEXT);
        });
        return;
    }
    // 3. Rows: the first listed one has the accent folder.
    let now = now_ms();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (index, row) in shown.iter().enumerate() {
                render_row(ui, row, index == 0, now, d, out);
            }
        });
}

/// One recent repository: the folder icon, the name over a caption, the chevron and the star; a click opens it, a click on the
/// star toggles the favourite instead.
fn render_row(
    ui: &mut Ui,
    row: &RowData,
    first_listed: bool,
    now_ms: i64,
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
    let caption = fitted_text(
        ui,
        &repo_caption(&row.path, row.opened_ms, now_ms),
        &caption_font,
        text_width,
    );
    ui.painter().text(
        egui::pos2(text_left, block_top + NAME_LINE + CAPTION_LINE / 2.0),
        Align2::LEFT_CENTER,
        caption,
        caption_font,
        d.label_2,
    );
    // 5. The chevron at the row's end, and the star over it when it is visible.
    paint_chevron(ui, rect, d);
    paint_star(
        ui,
        star_rect,
        star_opacity(row.favorite, row_hot, star.hovered()),
        d,
    );
    // 6. A press on the star toggles the favourite; one on the row opens the repository.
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
fn render_pinned(ui: &mut Ui, view: &ReadView<'_>, d: &Design, out: &mut Vec<Intent>) {
    section_label(ui, "Pinned");
    ui.add_space(14.0);
    let pinned: Vec<RowData> = history_rows(view).into_iter().filter(|r| r.favorite).collect();
    // 1. Favourites are rows like the recent ones (none of them has the accent folder).
    if !pinned.is_empty() {
        let now = now_ms();
        for row in &pinned {
            render_row(ui, row, false, now, d, out);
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
        let at = |ago_ms: i64| repo_caption("/p/app", now - ago_ms, now);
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

    /// A favourite shows the star, any other repository the git folder (`renderRepoRow`).
    #[test]
    fn the_row_icon_follows_the_favourite_flag() {
        assert_eq!(row_icon(true), "star");
        assert_eq!(row_icon(false), "dashboard-folder-git");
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

    /// A row shows the last path component, for both separators and with a trailing one.
    #[test]
    fn repo_name_is_the_last_component() {
        assert_eq!(repo_name("/home/dev/app"), "app");
        assert_eq!(repo_name("C:\\work\\app\\"), "app");
        assert_eq!(repo_name("app"), "app");
    }
}
