//! Widgets of the native left panel (a source list): tree rows and section headers, the repository tab chips, the footer
//! toggles. Spec: `apps/desktop/src/renderer/mac.css` ("Sidebar (left panel)") over `packages/ui-dom/src/tree-view.tsx`
//! (`paddingLeft: 4 + depth * indent`, a 12 px twisty slot) and the picture `003-browse-commit-selected`. The geometry, the
//! colours and the text cutting are pure functions at the top, unit-tested without a window.

use egui::accesskit::Role;
use egui::{Color32, CornerRadius, FontId, Pos2, Rect, Response, Sense, Ui, Vec2};

use super::a11y::{name, tag};
use super::native::{paint_icon, TEXT_NUDGE_Y};
use crate::fonts::weight_family;
use crate::theme::design::Design;

/// `.left-panel .ui-tree-row { height: 29px }`.
pub const ROW_HEIGHT: f32 = 29.0;
/// `.ui-tree-row[data-depth="0"] { height: 24px }`: a section header.
pub const HEADER_HEIGHT: f32 = 24.0;
/// `.ui-tree-row[data-depth="0"] { margin-top: 8px }`.
pub const HEADER_GAP: f32 = 8.0;
/// `.left-panel .ui-tree-row { margin: 0 6px }`.
const ROW_MARGIN_X: f32 = 6.0;
/// `paddingLeft: 4 + depth * indent`.
const ROW_PAD_LEFT: f32 = 4.0;
/// The tree's default indent per depth level.
const INDENT: f32 = 16.0;
/// `.ui-tree-twisty { width: 12px }`.
const TWISTY_WIDTH: f32 = 12.0;
/// `.ui-tree-row { gap: 6px }`.
const ROW_GAP: f32 = 6.0;
/// `.left-panel .ui-tree-row .ui-icon { width: 16px }`.
pub const ROW_ICON: f32 = 16.0;
/// `.ui-tree-twisty::before { width: 9px }`.
const TWISTY_ICON: f32 = 9.0;
/// `.left-panel .ui-tree { font-size: 13.5px }`.
pub const TREE_FONT: f32 = 13.5;
/// `.ui-tree-badge { font-size: 11px; opacity: .85 }`.
const BADGE_FONT: f32 = 11.0;
/// The checked-out branch's trailing dot (`::after { width: 6px; margin-left: 6px }`).
const DOT_SIZE: f32 = 6.0;

/// Where the parts of one row sit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowGeometry {
    /// The row's painted box (its band minus the 6 px side margins).
    pub fill: Rect,
    /// The 12 px slot of the twisty chevron.
    pub twisty: Rect,
    /// The icon's box; a section header has none.
    pub icon: Option<Rect>,
    /// Left edge of the label.
    pub label_x: f32,
}

/// Lays out one row inside `band` (the full panel width, the row's height): padding `4 + depth*16`, the twisty slot, a gap,
/// the icon (not on a header), a gap, the label.
pub fn row_geometry(band: Rect, depth: u8, header: bool) -> RowGeometry {
    let fill = Rect::from_min_max(
        egui::pos2(band.min.x + ROW_MARGIN_X, band.min.y),
        egui::pos2(band.max.x - ROW_MARGIN_X, band.max.y),
    );
    let content_left = fill.min.x + ROW_PAD_LEFT + f32::from(depth) * INDENT;
    let twisty = Rect::from_min_max(
        egui::pos2(content_left, fill.min.y),
        egui::pos2(content_left + TWISTY_WIDTH, fill.max.y),
    );
    // A header hides its icon (`display: none`), so its label follows the twisty directly.
    if header {
        return RowGeometry {
            fill,
            twisty,
            icon: None,
            label_x: twisty.max.x + ROW_GAP,
        };
    }
    let icon_left = twisty.max.x + ROW_GAP;
    let icon = Rect::from_min_size(
        egui::pos2(icon_left, fill.center().y - ROW_ICON / 2.0),
        Vec2::splat(ROW_ICON),
    );
    RowGeometry {
        fill,
        twisty,
        icon: Some(icon),
        label_x: icon.max.x + ROW_GAP,
    }
}

/// What a row looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowTone {
    /// An ordinary row: hover tint, `label` ink, `label-2` icon.
    Plain,
    /// A section header: quiet capitals, never tinted.
    Header,
    /// The checked-out branch or the selected row: accent tint, accent ink, semibold.
    Active,
}

/// Fill (if any) and inks of a row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowColors {
    pub fill: Option<Color32>,
    pub ink: Color32,
    pub icon: Color32,
    pub twisty: Color32,
    pub weight: u16,
}

/// The colours of a row of `tone`; `hovered` only matters for a plain row.
pub fn row_colors(d: &Design, tone: RowTone, hovered: bool) -> RowColors {
    match tone {
        RowTone::Header => RowColors {
            fill: None,
            ink: d.label_3,
            icon: d.label_3,
            twisty: d.label_3,
            weight: 600,
        },
        RowTone::Active => RowColors {
            fill: Some(d.accent_tint),
            ink: d.accent,
            icon: d.accent,
            twisty: d.label_3,
            weight: 600,
        },
        RowTone::Plain => RowColors {
            fill: hovered.then_some(d.control_hover),
            ink: d.label,
            icon: d.label_2,
            twisty: d.label_3,
            weight: 400,
        },
    }
}

/// `text` cut to `max_width` with a trailing `…` (`text-overflow: ellipsis`); `width_of` measures a string.
pub fn ellipsize(text: &str, max_width: f32, width_of: impl Fn(&str) -> f32) -> String {
    // 1. It fits: nothing to cut.
    if width_of(text) <= max_width {
        return text.to_owned();
    }
    // 2. Binary search for the longest prefix that still fits with the ellipsis.
    let chars: Vec<char> = text.chars().collect();
    let (mut fits, mut too_long) = (0, chars.len());
    while fits < too_long {
        let mid = (fits + too_long).div_ceil(2);
        let candidate: String = chars[..mid].iter().collect::<String>() + "…";
        if width_of(&candidate) <= max_width {
            fits = mid;
        } else {
            too_long = mid - 1;
        }
    }
    chars[..fits].iter().collect::<String>() + "…"
}

/// The closed outline of a rounded rectangle as points (corners as quarter arcs of `steps` segments), for a dashed border.
pub fn rounded_outline(rect: Rect, radius: f32, steps: usize) -> Vec<Pos2> {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    // Corner centres and the angle each arc starts at, clockwise from the top-left corner.
    let corners = [
        (egui::pos2(rect.min.x + r, rect.min.y + r), 180.0_f32),
        (egui::pos2(rect.max.x - r, rect.min.y + r), 270.0),
        (egui::pos2(rect.max.x - r, rect.max.y - r), 0.0),
        (egui::pos2(rect.min.x + r, rect.max.y - r), 90.0),
    ];
    let mut points = Vec::with_capacity(corners.len() * (steps + 1) + 1);
    for (centre, start) in corners {
        for i in 0..=steps {
            let angle = (start + 90.0 * i as f32 / steps as f32).to_radians();
            points.push(egui::pos2(centre.x + r * angle.cos(), centre.y + r * angle.sin()));
        }
    }
    // Close the path.
    points.push(points[0]);
    points
}

/// Everything a tree row draws from.
#[derive(Clone, Copy, Debug)]
pub struct TreeRow<'a> {
    /// The original's node id (`branch:main`); it is the row's test id.
    pub id: &'a str,
    pub depth: u8,
    pub label: &'a str,
    pub icon: Option<&'a str>,
    pub tone: RowTone,
    pub expandable: bool,
    pub expanded: bool,
    /// `↑1 ↓2` at the row's right edge.
    pub badge: Option<&'a str>,
    /// The trailing dot of the checked-out branch.
    pub dot: bool,
}

/// The responses of one drawn row.
pub struct RowResponse {
    /// Click, double-click and context click anywhere on the row.
    pub row: Response,
    /// The twisty; `None` when the row has nothing to open.
    pub twisty: Option<Response>,
}

/// Draws one tree row into `band` (the panel's full width, `ROW_HEIGHT` or `HEADER_HEIGHT` high).
pub fn tree_row(ui: &mut Ui, band: Rect, spec: &TreeRow<'_>) -> RowResponse {
    let d = Design::of(ui.visuals().dark_mode);
    let header = spec.tone == RowTone::Header;
    let geo = row_geometry(band, spec.depth, header);
    let row = ui.interact(geo.fill, ui.id().with(("tree-row", spec.id)), Sense::CLICK);
    tag(ui.ctx(), &row, Some(spec.id));
    name(ui.ctx(), &row, spec.label);
    crate::widgets::a11y::role(ui.ctx(), &row, Role::TreeItem);
    // The twisty is registered after the row so it wins a click on its own box.
    let twisty = spec.expandable.then(|| {
        let response = ui.interact(geo.twisty, ui.id().with(("tree-twisty", spec.id)), Sense::CLICK);
        tag(ui.ctx(), &response, Some(&format!("twisty:{}", spec.id)));
        // `getTwistyLabel`.
        let label = if spec.expanded { "Collapse" } else { "Expand" };
        crate::widgets::a11y::speak(ui.ctx(), &response, Role::Button, label);
        response
    });
    if !ui.is_rect_visible(band) {
        return RowResponse { row, twisty };
    }
    let colors = row_colors(&d, spec.tone, row.hovered() && !header);
    // 1. The tint.
    if let Some(fill) = colors.fill {
        ui.painter().rect_filled(geo.fill, CornerRadius::same(6), fill);
    }
    // 2. The chevron: a thick chevron, down when open and right when closed.
    if spec.expandable {
        paint_chevron(ui, geo.twisty, spec.expanded, colors.twisty);
    }
    // 3. The icon.
    if let (Some(icon), Some(rect)) = (spec.icon, geo.icon) {
        paint_icon(ui, icon, rect.left_center(), ROW_ICON, colors.icon);
    }
    // 4. The label, cut to what is left of the row (the badge and the dot take their share first).
    let cy = geo.fill.center().y;
    let right_limit = geo.fill.max.x - ROW_PAD_LEFT - 2.0;
    let badge_ink = colors.ink.gamma_multiply(0.85);
    let badge = spec.badge.map(|text| {
        ui.painter().layout_no_wrap(
            text.to_owned(),
            FontId::new(BADGE_FONT, weight_family(400)),
            badge_ink,
        )
    });
    let badge_width = badge.as_ref().map_or(0.0, |g| g.size().x + 8.0);
    let dot_width = if spec.dot { ROW_GAP + DOT_SIZE } else { 0.0 };
    let max_label = right_limit - geo.label_x - badge_width - dot_width;
    let label_galley = if header {
        header_galley(ui, spec.label, colors.ink)
    } else {
        let font = FontId::new(TREE_FONT, weight_family(colors.weight));
        let shown = ellipsize(spec.label, max_label, |s| {
            ui.painter()
                .layout_no_wrap(s.to_owned(), font.clone(), colors.ink)
                .size()
                .x
        });
        ui.painter().layout_no_wrap(shown, font, colors.ink)
    };
    let label_width = label_galley.size().x;
    let pos = egui::pos2(geo.label_x, cy - label_galley.size().y / 2.0 + TEXT_NUDGE_Y);
    ui.painter().galley(pos, label_galley, colors.ink);
    // 5. The dot after the label: the flex gap plus its own left margin (6 + 6).
    if spec.dot {
        let centre = egui::pos2(geo.label_x + label_width + 2.0 * ROW_GAP + DOT_SIZE / 2.0, cy);
        ui.painter().circle_filled(centre, DOT_SIZE / 2.0, colors.ink);
    }
    // 6. The badge sits at the right edge.
    if let Some(galley) = badge {
        let pos = egui::pos2(
            right_limit - galley.size().x,
            cy - galley.size().y / 2.0 + TEXT_NUDGE_Y,
        );
        ui.painter().galley(pos, galley, badge_ink);
    }
    RowResponse { row, twisty }
}

/// The uppercase section label (`12px / 600 / 0.5px letter-spacing`).
fn header_galley(ui: &Ui, label: &str, ink: Color32) -> std::sync::Arc<egui::Galley> {
    let job = egui::text::LayoutJob::single_section(
        label.to_uppercase(),
        egui::text::TextFormat {
            font_id: FontId::new(12.0, weight_family(600)),
            color: ink,
            extra_letter_spacing: 0.5,
            ..Default::default()
        },
    );
    ui.painter().layout_job(job)
}

/// The thick chevron in `slot`, pointing down when open and right when closed.
fn paint_chevron(ui: &Ui, slot: Rect, expanded: bool, ink: Color32) {
    let icon = if expanded {
        "chevron-down-thick"
    } else {
        "chevron-right-thick"
    };
    // Why: the original rotates one glyph by -90 degrees; two prepared glyphs draw the same picture without a transform.
    paint_icon(
        ui,
        icon,
        egui::pos2(slot.center().x - TWISTY_ICON / 2.0, slot.center().y),
        TWISTY_ICON,
        ink,
    );
}

/// `.repo-tab { height: 32px; padding: 0 10px; gap: 7px }`.
pub const TAB_HEIGHT: f32 = 32.0;
const TAB_PAD: f32 = 10.0;
const TAB_GAP: f32 = 7.0;
/// `.repo-tab .ui-icon { width: 15px }`.
const TAB_ICON: f32 = 15.0;
/// `.repo-tab-close { width: 18px }` with a 9 px glyph.
const CLOSE_SIZE: f32 = 18.0;
const CLOSE_ICON: f32 = 9.0;
/// A 1 px dashed border as Chrome draws it: 3 px dash, 2 px gap (picture 003, the top edge of "Open another repo...").
const DASH: f32 = 3.0;
const DASH_GAP: f32 = 2.0;

/// The responses of a repository tab.
pub struct TabResponse {
    pub tab: Response,
    pub close: Response,
}

/// A vertical repository tab (`.repo-tab`): the active one raised onto the content surface with the first shadow, its folder
/// icon in the accent, a round close button at the right (dimmed until hovered).
pub fn repo_tab(ui: &mut Ui, rect: Rect, label: &str, active: bool, id: &str) -> TabResponse {
    let d = Design::of(ui.visuals().dark_mode);
    let tab = ui.interact(rect, ui.id().with(("repo-tab", id)), Sense::click());
    let close_rect = Rect::from_center_size(
        egui::pos2(rect.max.x - TAB_PAD - CLOSE_SIZE / 2.0, rect.center().y),
        Vec2::splat(CLOSE_SIZE),
    );
    // The close button is registered after the tab so it wins a click on its own box.
    let close = ui.interact(close_rect, ui.id().with(("repo-tab-close", id)), Sense::click());
    tag(ui.ctx(), &tab, Some(id));
    name(ui.ctx(), &tab, label);
    crate::widgets::a11y::role(ui.ctx(), &tab, Role::Tab);
    crate::widgets::a11y::chosen(ui.ctx(), &tab, active);
    tag(ui.ctx(), &close, Some(&format!("{id}-close")));
    name(ui.ctx(), &close, &format!("Close {label}"));
    if !ui.is_rect_visible(rect) {
        return TabResponse { tab, close };
    }
    let radius = CornerRadius::same(8);
    // 1. The chip: raised when active, a hover tint otherwise.
    if active {
        ui.painter().add(
            egui::Shadow {
                offset: [0, 1],
                blur: 2,
                spread: 0,
                color: crate::theme::design::css_color(20, 20, 22, 0.08),
            }
            .as_shape(rect, radius),
        );
        ui.painter().rect_filled(rect, radius, d.content);
    } else if tab.hovered() {
        ui.painter().rect_filled(rect, radius, d.control_hover);
    }
    // 2. Icon and name.
    let (ink, icon_ink, weight) = if active {
        (d.label, d.accent, 600)
    } else {
        (d.label_2, d.label_3, 400)
    };
    paint_icon(
        ui,
        "repo-open",
        egui::pos2(rect.min.x + TAB_PAD, rect.center().y),
        TAB_ICON,
        icon_ink,
    );
    let text_x = rect.min.x + TAB_PAD + TAB_ICON + TAB_GAP;
    let font = FontId::new(13.0, weight_family(weight));
    let shown = ellipsize(label, close_rect.min.x - TAB_GAP - text_x, |t| {
        ui.painter()
            .layout_no_wrap(t.to_owned(), font.clone(), ink)
            .size()
            .x
    });
    let galley = ui.painter().layout_no_wrap(shown, font, ink);
    let pos = egui::pos2(text_x, rect.center().y - galley.size().y / 2.0 + TEXT_NUDGE_Y);
    ui.painter().galley(pos, galley, ink);
    // 3. The close button: half-visible, a grey disc and full ink under the pointer.
    let hovered = close.hovered();
    if hovered {
        ui.painter().circle_filled(
            close_rect.center(),
            CLOSE_SIZE / 2.0,
            crate::theme::design::css_color(127, 127, 127, 0.25),
        );
    }
    let close_ink = if hovered { ink } else { ink.gamma_multiply(0.55) };
    paint_icon(
        ui,
        "x",
        egui::pos2(close_rect.center().x - CLOSE_ICON / 2.0, close_rect.center().y),
        CLOSE_ICON,
        close_ink,
    );
    TabResponse { tab, close }
}

/// The dashed "Open another repo..." chip (`.repo-tab-add`): a plus, a quiet label and a 1 px dashed `--separator-strong` border.
pub fn add_chip(ui: &mut Ui, rect: Rect, label: &str, id: &str) -> Response {
    let d = Design::of(ui.visuals().dark_mode);
    let response = ui.interact(rect, ui.id().with(("add-chip", id)), Sense::click());
    tag(ui.ctx(), &response, Some(id));
    name(ui.ctx(), &response, label);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let radius = CornerRadius::same(8);
    if response.hovered() {
        ui.painter().rect_filled(rect, radius, d.control_hover);
    }
    // The border is drawn half a pixel inside so its 1 px stroke covers whole pixels.
    let outline = rounded_outline(rect.shrink(0.5), 7.5, 6);
    let stroke = egui::Stroke::new(1.0_f32, d.separator_strong);
    ui.painter()
        .extend(egui::Shape::dashed_line(&outline, stroke, DASH, DASH_GAP));
    let ink = if response.hovered() { d.label_2 } else { d.label_3 };
    paint_icon(
        ui,
        "plus",
        egui::pos2(rect.min.x + TAB_PAD, rect.center().y),
        TAB_ICON,
        ink,
    );
    let font = FontId::new(13.0, weight_family(400));
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, ink);
    let pos = egui::pos2(
        rect.min.x + TAB_PAD + TAB_ICON + TAB_GAP,
        rect.center().y - galley.size().y / 2.0 + TEXT_NUDGE_Y,
    );
    ui.painter().galley(pos, galley, ink);
    response
}

/// `.left-panel-footer-toggle { width: 22px; height: 22px; border-radius: 6px }` with a 15 px glyph.
const FOOTER_ICON: f32 = 15.0;

/// A footer toggle: a small square showing whether a category is shown (accent tint when on).
pub fn footer_toggle(ui: &mut Ui, rect: Rect, icon: &str, on: bool, title: &str, id: &str) -> Response {
    let d = Design::of(ui.visuals().dark_mode);
    let response = ui.interact(rect, ui.id().with(("footer-toggle", id)), Sense::click());
    tag(ui.ctx(), &response, Some(id));
    name(ui.ctx(), &response, title);
    crate::widgets::a11y::toggled(ui.ctx(), &response, on);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let (fill, ink) = if on {
        (Some(d.accent_tint), d.accent)
    } else if response.hovered() {
        (Some(d.control_hover), d.label_2)
    } else {
        (None, d.label_2)
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    }
    paint_icon(
        ui,
        icon,
        egui::pos2(rect.center().x - FOOTER_ICON / 2.0, rect.center().y),
        FOOTER_ICON,
        ink,
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::design::token_rgba;
    use crate::widgets::native::over;

    fn band(width: f32, height: f32) -> Rect {
        Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(width, height))
    }

    /// Reference picture 003 (and `mac.css`): in the 260 px panel a depth-1 row is painted from x=6 to x=254, its chevron is
    /// centred at x=32, its icon starts at x=44 and its label at x=66.
    #[test]
    fn a_depth_one_row_puts_icon_at_44_and_label_at_66() {
        let g = row_geometry(band(260.0, ROW_HEIGHT), 1, false);
        assert_eq!((g.fill.min.x, g.fill.max.x), (6.0, 254.0));
        assert_eq!(g.twisty.center().x, 32.0);
        assert_eq!(g.icon.expect("icon").min.x, 44.0);
        assert_eq!(g.label_x, 66.0);
    }

    /// Section headers (depth 0, no icon): chevron centred at x=16 and the capitals start at x=28 (picture 003).
    #[test]
    fn a_header_puts_its_label_right_after_the_chevron() {
        let g = row_geometry(band(260.0, HEADER_HEIGHT), 0, true);
        assert_eq!(g.twisty.center().x, 16.0);
        assert!(g.icon.is_none());
        assert_eq!(g.label_x, 28.0);
    }

    /// A branch inside a folder is one indent (16 px) deeper than the folder.
    #[test]
    fn each_depth_adds_one_indent() {
        let a = row_geometry(band(260.0, ROW_HEIGHT), 1, false).label_x;
        let b = row_geometry(band(260.0, ROW_HEIGHT), 2, false).label_x;
        assert_eq!(b - a, 16.0);
    }

    /// Picture 003: the checked-out row's fill over the window colour measures (221, 234, 247) (the footer toggles that are
    /// on: (222, 234, 247)); its ink is the accent and its weight 600.
    #[test]
    fn the_active_row_is_the_accent_tint_over_the_window() {
        let d = Design::of(false);
        let c = row_colors(&d, RowTone::Active, false);
        let tint = token_rgba(false, "accent-tint").expect("accent-tint token");
        let shown = over(d.window, tint);
        for (got, want) in [(shown.r(), 221), (shown.g(), 234), (shown.b(), 247)] {
            assert!((i32::from(got) - want).abs() <= 1, "{shown:?} vs (221, 234, 247)");
        }
        assert_eq!(c.fill, Some(d.accent_tint));
        assert_eq!((c.ink, c.weight), (d.accent, 600));
    }

    /// A plain row tints only under the pointer; a header never does.
    #[test]
    fn only_a_hovered_plain_row_is_tinted() {
        let d = Design::of(false);
        assert_eq!(row_colors(&d, RowTone::Plain, false).fill, None);
        assert_eq!(row_colors(&d, RowTone::Plain, true).fill, Some(d.control_hover));
        assert_eq!(row_colors(&d, RowTone::Header, true).fill, None);
    }

    /// Text that does not fit ends in `…` and is the longest prefix that fits (here 1 unit per character).
    #[test]
    fn long_text_is_cut_with_an_ellipsis() {
        let width = |s: &str| s.chars().count() as f32;
        assert_eq!(ellipsize("No additional worktrees", 12.0, width), "No addition…");
        assert_eq!(ellipsize("short", 12.0, width), "short");
        assert_eq!(ellipsize("exactly12chr", 12.0, width), "exactly12chr");
        assert_eq!(ellipsize("anything", 0.5, width), "…");
    }

    /// The dashed border follows the rectangle exactly: every point lies in it, it touches the left and bottom edges, and the
    /// path is closed.
    #[test]
    fn the_rounded_outline_stays_inside_the_rectangle_and_closes() {
        let rect = Rect::from_min_size(egui::pos2(8.5, 103.5), Vec2::new(243.0, 31.0));
        let points = rounded_outline(rect, 8.0, 6);
        assert_eq!(points.first(), points.last());
        for p in &points {
            assert!(rect.expand(0.001).contains(*p), "{p:?}");
        }
        let min_x = points.iter().map(|p| p.x).fold(f32::MAX, f32::min);
        let max_y = points.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        assert!((min_x - rect.min.x).abs() < 0.001 && (max_y - rect.max.y).abs() < 0.001);
    }
}
