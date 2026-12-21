//! The "Settings" dialog (`settings/settings-dialog.tsx`, `custom-pages.tsx` `ChecklistPage`): a searchable tree of pages on the left and
//! the selected page on the right, under the kit's panel. Only the first page, "Git Extensions" (the checklist), has a body so far; every
//! position below is relative to the body's top-left corner and comes from the reference dump and picture `031` (body origin = window
//! 141,76).

use std::collections::BTreeSet;

use egui::{Align2, Color32, Context, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use gx_feature_settings::{ConfigView, SettingsState};
use gx_kernel::ReadView;
use gx_settings_model::{settings_pages, SettingsPageDef, SettingsPageKind};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice, text_box_hinted, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{paint_icon_at, TEXT_NUDGE_Y};
use gx_ui_kit::widgets::panel::{show_panel, PanelSpec};
use gx_ui_kit::widgets::sheet::FooterButton;
use serde_json::json;

use crate::Intent;

/// The id of the dialog's node and the panel's size (`width={1000} height={700}`).
const DIALOG_ID: &str = "settings-dialog";
const WIDTH: f32 = 1000.0;
const HEIGHT: f32 = 700.0;
/// The page shown first (`props.initialPage ?? "gitext"`).
const FIRST_PAGE: &str = "gitext";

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
const BANNER_Y: f32 = 51.0;
const BANNER_HEIGHT: f32 = 39.0;
const BANNER_PAD_X: f32 = 13.0;
const BANNER_FONT: f32 = 12.5;
const BANNER_TEXT: &str =
    "Changes on the selected page will be saved instantly. Therefore the Cancel button does NOT revert any changes made.";
/// `.settings-page` follows the banner by its 10 px margin (or the title, when a page has no banner).
const PAGE_GAP: f32 = 10.0;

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
const FOOTER_BUTTONS: [FooterButton<'static>; 3] = [
    FooterButton {
        label: "OK",
        test_id: "settings-ok",
        primary: true,
        enabled: true,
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
        enabled: false,
    },
];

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
}

impl Default for SettingsDialogState {
    fn default() -> Self {
        Self {
            open: false,
            page: FIRST_PAGE.to_owned(),
            search: String::new(),
            collapsed: BTreeSet::new(),
            check_at_startup: true,
        }
    }
}

/// Opens the dialog on its first page and asks the core for what the checklist shows: the merged config of the open repository and the
/// version of git.
pub fn open(state: &mut SettingsDialogState, repo_path: Option<&str>, out: &mut Vec<Intent>) {
    *state = SettingsDialogState {
        open: true,
        ..SettingsDialogState::default()
    };
    let mut params = json!({ "scope": "effective" });
    if let Some(path) = repo_path {
        params["repoPath"] = json!(path);
    }
    out.push(Intent::run("settings.loadConfig", params));
}

/// Draws the dialog when it is open and applies what the user did: OK, Cancel, the close control and Escape close it (nothing on the
/// pages that exist can be changed yet, so there is nothing to save), a row selects its page, a twisty folds it.
pub fn show(ctx: &Context, view: &ReadView<'_>, state: &mut SettingsDialogState) {
    if !state.open {
        return;
    }
    let config = view
        .slice::<SettingsState>()
        .map(|s| s.config().clone())
        .unwrap_or_default();
    let spec = PanelSpec {
        test_id: DIALOG_ID,
        title: "Settings",
        icon: "settings-gear",
        width: WIDTH,
        height: HEIGHT,
        buttons: &FOOTER_BUTTONS,
        keys: true,
        plain_body: true,
        footer_strip: None,
        over_dialog: false,
        covered: false,
    };
    let outcome = show_panel(ctx, &spec, |ui| draw_body(ui, state, &config));
    // 1. Every way out closes: OK and Enter would save the changed settings first, and none can change yet.
    if outcome.close
        || outcome.escape
        || outcome.enter
        || matches!(
            outcome.pressed.as_deref(),
            Some("settings-cancel" | "settings-ok")
        )
    {
        state.open = false;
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
    let tree = ui.interact(area, ui.id().with("settings-tree"), Sense::hover());
    tag(ui.ctx(), &tree, Some("settings-tree"));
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
        let response = ui.interact(rect, ui.id().with(("settings-row", &row.id)), Sense::click());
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
            let hit = ui.interact(twisty, ui.id().with(("settings-twisty", &row.id)), Sense::click());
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
    // 2. A page that saves as you type says so in a banner (the checklist).
    let mut next = BANNER_Y;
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
        next = BANNER_Y + BANNER_HEIGHT;
    }
    // 3. The page: a node of its own, with the body of the page inside.
    let top = next + PAGE_GAP;
    let page_rect = Rect::from_min_max(
        at(PAGE_X, top),
        at(PAGE_X + PAGE_WIDTH, ui.max_rect().height() - 16.0),
    );
    let node = ui.interact(page_rect, ui.id().with("settings-page"), Sense::hover());
    tag(ui.ctx(), &node, Some("settings-page"));
    name(ui.ctx(), &node, &page.id);
    if page.id == FIRST_PAGE {
        draw_checklist(ui, state, config, o, d);
    }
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
            ui.put(mark.shrink(1.5), egui::Spinner::new());
            ui.ctx().request_repaint();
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
        open(&mut state, Some("/work/demo"), &mut out);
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
        open(&mut state, None, &mut without);
        assert_eq!(
            without[0],
            Intent::run("settings.loadConfig", json!({ "scope": "effective" }))
        );
    }
}
