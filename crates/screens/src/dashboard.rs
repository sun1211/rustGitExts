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

use crate::Intent;

/// How many recent repositories the list shows.
const LIST_LIMIT: usize = 100;

/// UI-only state of the dashboard.
#[derive(Clone, Debug, Default)]
pub struct DashboardState {
    pub filter: String,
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

/// The three start links: test id, label, icon, command (labels as in the reference picture).
const START_LINKS: [(&str, &str, &str, &str); 3] = [
    ("dashboard-open", "Open Repository…", "folder", "workspace.open"),
    (
        "dashboard-clone",
        "Clone Repository…",
        "folder-down",
        "remote.clone",
    ),
    (
        "dashboard-create",
        "Create Repository…",
        "folder-plus",
        "workspace.init",
    ),
];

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
            render_start(ui, out);
            ui.add_space(10.0);
            render_pinned(ui, view, &d, out);
        },
    );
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
    let paths: Vec<String> = view
        .slice::<RecentState>()
        .map(|r| r.recent(LIST_LIMIT).into_iter().map(|e| e.path).collect())
        .unwrap_or_default();
    let shown = filter_entries(&paths, &state.filter);
    let area = ui.available_rect_before_wrap();
    // 1. The list rectangle is one node, with or without rows.
    let list = ui.interact(area, ui.id().with("dashboard-list"), Sense::hover());
    tag(ui.ctx(), &list, Some("dashboard-list"));
    // 2. Nothing yet: the sentence of the reference picture, as a label so assistive technology and the e2e inspector see it.
    if paths.is_empty() {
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
    // 3. Rows.
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for path in &shown {
                render_row(ui, path, d, out);
            }
        });
}

/// One recent repository: its name, and its path under it; a click opens it.
fn render_row(ui: &mut Ui, path: &str, d: &Design, out: &mut Vec<Intent>) {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::click());
    tag(ui.ctx(), &response, Some("dashboard-repo"));
    name(ui.ctx(), &response, path);
    let fill = if response.hovered() {
        d.control_hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    // The icon is skipped, not fatal, when the kit has no such name.
    if let Some(image) = icons::image("folder", 16.0, d.label_3) {
        image.paint_at(
            ui,
            Rect::from_min_size(
                egui::pos2(rect.min.x + 10.0, rect.center().y - 8.0),
                Vec2::splat(16.0),
            ),
        );
    }
    ui.painter().text(
        egui::pos2(rect.min.x + 38.0, rect.min.y + 9.0),
        Align2::LEFT_TOP,
        repo_name(path),
        FontId::new(13.0, weight_family(600)),
        d.label,
    );
    ui.painter().text(
        egui::pos2(rect.min.x + 38.0, rect.min.y + 26.0),
        Align2::LEFT_TOP,
        path,
        FontId::new(11.0, weight_family(400)),
        d.label_3,
    );
    if response.clicked() {
        out.push(Intent::run("workspace.open", serde_json::json!({ "path": path })));
    }
}

/// GET STARTED: the three buttons, 40 px apart.
fn render_start(ui: &mut Ui, out: &mut Vec<Intent>) {
    section_label(ui, "Get started");
    ui.add_space(10.0);
    for (id, label, icon, command) in START_LINKS {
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
            out.push(Intent::PickFolder {
                command: command.to_owned(),
            });
        }
    }
}

/// PINNED: the favourite repositories, or the hint with a star.
fn render_pinned(ui: &mut Ui, view: &ReadView<'_>, d: &Design, out: &mut Vec<Intent>) {
    section_label(ui, "Pinned");
    ui.add_space(14.0);
    let pinned: Vec<String> = view
        .slice::<RecentState>()
        .map(|r| {
            r.recent(LIST_LIMIT)
                .into_iter()
                .filter(|e| e.is_favorite)
                .map(|e| e.path)
                .collect()
        })
        .unwrap_or_default();
    // 1. Favourites are rows like the recent ones.
    if !pinned.is_empty() {
        for path in &pinned {
            render_row(ui, path, d, out);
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

    /// A row shows the last path component, for both separators and with a trailing one.
    #[test]
    fn repo_name_is_the_last_component() {
        assert_eq!(repo_name("/home/dev/app"), "app");
        assert_eq!(repo_name("C:\\work\\app\\"), "app");
        assert_eq!(repo_name("app"), "app");
    }
}
