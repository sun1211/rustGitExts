//! The generic pages of the Settings dialog (`settings/generic-page.tsx`): a page is data (`SettingsPageDef`), so one drawing serves
//! General, Appearance, Advanced, Confirmations and "Browse repository window". Every position comes from the original's markup under
//! `styles.css` and the mac skin, rendered by headless Chromium: the group is a flex column whose first item is the legend (a small
//! uppercase caption, 14.84 px) and whose items are 8 px apart; a check box row is 17.55 px; a form row is a 230 px right-aligned label
//! column, 10 px, then the control (a select 290 px, a number 60 px, a text box the rest), 3 px of padding above and below the taller of
//! the label and the 24 px control; two groups are 25 px apart (4 px margin, 9 px page gap, 12 px margin). The git pages are the same
//! pages with two differences of the mac skin: Config has a 170 px label column, and Advanced puts its check boxes in two columns
//! (`grid-template-columns: 1fr 1fr; gap: 6px 18px`), where a label that does not fit wraps and the taller of two neighbours sets the row.

use std::collections::BTreeMap;

use egui::{Align2, FontId, Pos2, Rect, Sense, Ui, Vec2};
use gx_settings_model::{
    colors_theme_settings, SettingDef, SettingKind, SettingTool, SettingValue, SettingsPageDef,
};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice_in, select_box, text_box_hinted, text_box_invalid, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{button_auto_width, native_button_at, NativeButton, TEXT_NUDGE_Y};
use gx_ui_kit::widgets::popover_menu::{self, Entry, Lead, Row};

use crate::settings_draft::Draft;

/// The page body's width: the 742 px pane less the 6 px the page keeps free for its scroll bar (`.settings-page { padding-right: 6px }`).
pub const BODY_WIDTH: f32 = 736.0;
/// The label column of the app pages and of Config, the gap, and so where a control starts.
const LABEL_COLUMN: f32 = 230.0;
const GIT_LABEL_COLUMN: f32 = 170.0;
const LABEL_GAP: f32 = 10.0;
/// Advanced's two columns and the gaps between its items.
const GRID_COLUMN_GAP: f32 = 18.0;
const GRID_ROW_GAP: f32 = 6.0;
/// A check box row: the 15 px box and the 7 px before its label.
const CHECK_LABEL_X: f32 = 22.0;
/// A select keeps 290 px and a number box 60 px (`.settings-page .ui-form-field > select.ui-select:first-child` and `input[type="number"]`).
const SELECT_WIDTH: f32 = 290.0;
const NUMBER_WIDTH: f32 = 60.0;
/// A label line is 16.19 px (12 px text); a form row pads the taller of label and control by 3 px each side.
const LABEL_FONT: f32 = 12.0;
const LABEL_LINE: f32 = 16.19;
const FORM_PAD: f32 = 3.0;
/// A check box row (`.ui-checkbox`) and the box in it.
const CHECK_ROW: f32 = 17.55;
const CHECK_BOX: f32 = 15.0;
/// The legend line, the 8 px between a group's items, and the 25 px between groups.
const LEGEND_HEIGHT: f32 = 14.84;
const ITEM_GAP: f32 = 8.0;
const GROUP_GAP: f32 = 25.0;
/// A check box's label is 13 px.
const CHECK_FONT: f32 = 13.0;
/// The legend: 11 px, weight 600, 0.4 px of letter spacing, capitals.
const LEGEND_FONT: f32 = 11.0;
const LEGEND_SPACING: f32 = 0.4;

/// How a page lays its rows out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageStyle {
    /// The width of the column the labels of form rows are right-aligned in.
    pub label_column: f32,
    /// Two columns of items instead of one (Git > Advanced).
    pub grid: bool,
}

/// The style of `page` (`mac.css`: `[data-page-id="gitconfig"]` narrows the label column, `[data-page-id="gitadvanced"]` is a grid).
pub fn style_of(page: &SettingsPageDef) -> PageStyle {
    match page.id.as_str() {
        "gitconfig" => PageStyle {
            label_column: GIT_LABEL_COLUMN,
            grid: false,
        },
        "gitadvanced" => PageStyle {
            label_column: LABEL_COLUMN,
            grid: true,
        },
        _ => PageStyle {
            label_column: LABEL_COLUMN,
            grid: false,
        },
    }
}

/// What a page's controls read and write: the app settings' draft, or a git source's entries with the pending edits over them.
pub trait Values {
    /// The value a control shows.
    fn value(&self, def: &SettingDef) -> SettingValue;
    /// A control changed to `value`; whether it was taken.
    fn set(&mut self, def: &SettingDef, value: SettingValue) -> bool;
    /// Whether the control can be changed now.
    fn enabled(&self, page: &SettingsPageDef, def: &SettingDef) -> bool;
}

impl Values for Draft {
    fn value(&self, def: &SettingDef) -> SettingValue {
        Draft::value(self, def)
    }
    fn set(&mut self, def: &SettingDef, value: SettingValue) -> bool {
        Draft::set(self, def, value)
    }
    fn enabled(&self, page: &SettingsPageDef, def: &SettingDef) -> bool {
        Draft::enabled(self, page, def)
    }
}

/// One setting's place on the page, from the page's top.
#[derive(Clone, Debug, PartialEq)]
pub struct RowAt {
    /// Which group and which setting in it.
    pub group: usize,
    pub row: usize,
    /// Where it starts across the page (0, or the second column of a grid) and how wide it is.
    pub x: f32,
    pub width: f32,
    pub y: f32,
    pub height: f32,
    /// The label's lines (a form row's label wraps in its 230 px column; a check box row has one line).
    pub lines: Vec<String>,
    /// Whether the row is a check box (otherwise label and control).
    pub check: bool,
}

/// One group's place: its caption (when it has a title) and its extent.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupAt {
    pub title: Option<String>,
    pub y: f32,
    pub height: f32,
}

/// Where everything on a page goes.
#[derive(Clone, Debug, PartialEq)]
pub struct PageLayout {
    pub groups: Vec<GroupAt>,
    pub rows: Vec<RowAt>,
    /// The page's content height.
    pub height: f32,
}

/// The lines `text` breaks into at spaces when each may be `width` wide (a browser fills a line, then wraps at the last space that
/// fits; a single word wider than the column stays whole).
pub fn wrap_words(text: &str, width: f32, measure: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        // 1. The first word of a line goes in whatever its width.
        if line.is_empty() {
            line = word.to_owned();
            continue;
        }
        // 2. A later word joins the line while the whole line still fits.
        let joined = format!("{line} {word}");
        if measure(&joined) <= width {
            line = joined;
        } else {
            lines.push(std::mem::replace(&mut line, word.to_owned()));
        }
    }
    lines.push(line);
    lines
}

/// The places of `page`'s groups and rows in the app pages' style, a check box label on one line. `lines_of` breaks a form label into the
/// lines the column takes.
pub fn layout(page: &SettingsPageDef, lines_of: &dyn Fn(&str) -> Vec<String>) -> PageLayout {
    layout_with(
        page,
        PageStyle {
            label_column: LABEL_COLUMN,
            grid: false,
        },
        lines_of,
        &|text, _| vec![text.to_owned()],
    )
}

/// The places of `page`'s groups and rows. `lines_of` breaks a form label into the lines its column takes; `check_lines_of` breaks a check
/// box's label into the lines the width it is given takes.
pub fn layout_with(
    page: &SettingsPageDef,
    style: PageStyle,
    lines_of: &dyn Fn(&str) -> Vec<String>,
    check_lines_of: &dyn Fn(&str, f32) -> Vec<String>,
) -> PageLayout {
    let mut groups = Vec::new();
    let mut rows = Vec::new();
    let mut y = 0.0_f32;
    // A grid's column is half of what is left after the gap between the two.
    let column = (BODY_WIDTH - GRID_COLUMN_GAP) / 2.0;
    for (group_index, group) in page.groups.iter().enumerate() {
        let top = y;
        // 1. A titled group starts with its legend line; an untitled one starts with its first row.
        let mut cursor = if group.title.is_some() {
            LEGEND_HEIGHT + ITEM_GAP
        } else {
            0.0
        };
        // 2. Each item's place. A grid fills two to a row; the other pages stack them.
        let per_row = if style.grid { 2 } else { 1 };
        let item_width = if style.grid { column } else { BODY_WIDTH };
        let gap = if style.grid { GRID_ROW_GAP } else { ITEM_GAP };
        for (chunk_index, chunk) in group.settings.chunks(per_row).enumerate() {
            let mut line_height = 0.0_f32;
            let mut placed = Vec::new();
            for (offset, def) in chunk.iter().enumerate() {
                let row_index = chunk_index * per_row + offset;
                let check = def.kind == SettingKind::Boolean;
                // A check box row is as high as its label's lines; a form row is as tall as its label lines or the control, plus the padding.
                let lines = if check {
                    check_lines_of(&def.label, item_width - CHECK_LABEL_X)
                } else {
                    lines_of(&def.label)
                };
                let height = if check {
                    lines.len() as f32 * CHECK_ROW
                } else {
                    (lines.len() as f32 * LABEL_LINE).max(FIELD_HEIGHT) + 2.0 * FORM_PAD
                };
                line_height = line_height.max(height);
                placed.push(RowAt {
                    group: group_index,
                    row: row_index,
                    x: offset as f32 * (column + GRID_COLUMN_GAP),
                    width: item_width,
                    y: top + cursor,
                    height,
                    lines,
                    check,
                });
            }
            rows.extend(placed);
            cursor += line_height + gap;
        }
        // 3. The items are `gap` apart, so the group ends at its last line of items (no gap after it).
        let height = (cursor - gap).max(0.0);
        groups.push(GroupAt {
            title: group.title.clone(),
            y: top,
            height,
        });
        y = top + height + GROUP_GAP;
    }
    PageLayout {
        groups,
        rows,
        height: (y - GROUP_GAP).max(0.0),
    }
}

/// A number as its box shows it: a whole number without a fraction.
pub fn number_text(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 9.0e15 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// The number a box's text stands for (`Number(text)`): `None` for text that is not a finite number, which the original ignores.
pub fn parse_number(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    // 1. `Number("")` is 0 in a browser, but an empty box is a box being typed into: nothing is taken from it.
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<f64>().ok().filter(|n| n.is_finite())
}

/// Whether a number box's text is a number the draft does not hold: what is typed is not a number, or the schema refused it. The box
/// then shows red, and the draft keeps the last value it took.
pub fn number_is_refused(text: &str, held: Option<f64>) -> bool {
    parse_number(text) != held
}

/// The label the select shows for `value` (the choice's own label; a value the registry does not list shows as it is).
pub fn choice_label(def: &SettingDef, value: &str) -> String {
    def.choices
        .as_ref()
        .and_then(|choices| choices.iter().find(|c| c.value == value))
        .map(|c| c.label.clone())
        .unwrap_or_else(|| value.to_owned())
}

/// The text of a setting's value for a text control.
fn text_of(value: &SettingValue) -> String {
    match value {
        SettingValue::Text(text) => text.clone(),
        SettingValue::Number(number) => number_text(*number),
        SettingValue::Bool(on) => on.to_string(),
    }
}

/// A select whose list is open.
#[derive(Clone, Debug)]
pub struct OpenSelect {
    pub key: String,
    pub anchor: Rect,
}

/// What the pages keep between frames: the text of the number boxes (so "1" on the way to "13" is not a value) and the open select.
#[derive(Clone, Debug, Default)]
pub struct PagesUi {
    pub numbers: BTreeMap<String, String>,
    pub open_select: Option<OpenSelect>,
    /// A Browse button pressed this frame (the dialog turns it into the app's question for a file).
    pub browse: Option<BrowseAsk>,
    /// The Browse whose question was sent and is not answered yet.
    pub asking: Option<BrowseAsk>,
    /// The file the app answered with, applied when the page is next drawn.
    pub picked: Option<(BrowseAsk, String)>,
}

/// Which Browse button asked for a file: the setting's registry key, and the tool when it is a merge or diff tool's row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowseAsk {
    pub key: String,
    pub tool: Option<SettingTool>,
}

/// A Browse button is 26 px high, 8 px from its text box (`.setting-row { gap: 8px }`).
const BROWSE_HEIGHT: f32 = 26.0;
const BROWSE_GAP: f32 = 8.0;
/// The button's label: 13 px, weight 500, 11 px of padding and a 1 px border.
const BROWSE_FONT: f32 = 13.0;
const BROWSE_PAD_X: f32 = 12.0;

/// Puts a file the app picked into the setting that asked (`desktopServices.pickOpenFile().then(...)`): a path setting takes the path; a tool
/// row names the tool and writes its path or command (the two edits `renderToolBrowse` makes, in that order).
fn apply_pick(page: &SettingsPageDef, values: &mut dyn Values, ask: &BrowseAsk, path: &str) {
    let find = |key: &str| {
        page.groups
            .iter()
            .flat_map(|group| group.settings.iter())
            .find(|def| def.key == key)
    };
    let Some(def) = find(&ask.key) else {
        return;
    };
    let Some(tool) = ask.tool else {
        values.set(def, SettingValue::Text(path.to_owned()));
        return;
    };
    // 1. The tool keeps the name already chosen (what the page shows now, a pending edit included).
    let current = text_of(&values.value(def));
    for edit in crate::settings_git::tool_browse_edits(tool, &def.key, &current, path) {
        if let Some(target) = find(&edit.key) {
            values.set(target, SettingValue::Text(edit.value));
        }
    }
}

/// The test id of a setting's control (`setting-<key>`).
pub fn control_id(key: &str) -> String {
    format!("setting-{key}")
}

/// Draws `page` with its top-left corner at `origin`.
pub fn draw_page(
    ui: &mut Ui,
    origin: Pos2,
    page: &SettingsPageDef,
    values: &mut dyn Values,
    state: &mut PagesUi,
    d: &Design,
) {
    let style = style_of(page);
    // 0. A file the app picked for a Browse button goes into the page before it is drawn.
    if let Some((ask, path)) = state.picked.take() {
        apply_pick(page, values, &ask, &path);
    }
    let places = place_page(ui, page, style, d);
    // 1. The captions.
    for group in &places.groups {
        draw_legend(ui, origin, group, d);
    }
    // 2. The rows.
    for place in &places.rows {
        let Some(def) = page
            .groups
            .get(place.group)
            .and_then(|g| g.settings.get(place.row))
        else {
            continue;
        };
        let top = Pos2::new(origin.x + place.x, origin.y + place.y);
        let enabled = values.enabled(page, def);
        if place.check {
            draw_check(ui, top, place, def, values, enabled);
        } else {
            draw_form(ui, top, place, style, def, values, state, enabled, d);
        }
    }
    // 3. The Colors page has a "Theme" group of its own under the registry's group.
    if page.id == COLORS_PAGE {
        draw_theme_group(ui, origin, places.height, values, state, d);
    }
}

/// The id of the page that has the extra "Theme" group.
pub const COLORS_PAGE: &str = "colors";
/// The "Theme" group of the Colors page is a plain group box (`GroupBox` without the settings caption): a rule on top, a bold legend, then
/// its rows. Measured in headless Chromium on the original's markup: the box starts 23 px under the registry group (its 4 px margin, the
/// page's 9 px gap and the box's own 10 px margin), the legend 9 px into it (the rule and 8 px of padding), the select row 32.55 and the
/// check box 59.55; the row's label column is 235.52 wide because its grid has no fixed first column.
const THEME_GAP: f32 = 23.0;
const THEME_LEGEND_TOP: f32 = 9.0;
const THEME_LEGEND_FONT: f32 = 13.0;
const THEME_ROW_TOP: f32 = 32.55;
const THEME_CHECK_TOP: f32 = 59.55;
const THEME_LABEL_COLUMN: f32 = 235.52;
/// The height of the group box (rule, padding, legend, the two rows and the check box's margin).
pub const THEME_GROUP_HEIGHT: f32 = 80.09;

/// The Theme group: the theme select and the "Colorblind" check box, under a rule and a legend.
fn draw_theme_group(
    ui: &mut Ui,
    origin: Pos2,
    content_height: f32,
    values: &mut dyn Values,
    state: &mut PagesUi,
    d: &Design,
) {
    let top = origin.y + content_height + THEME_GAP;
    // 1. The rule across the page, and the legend under it.
    ui.painter().hline(
        origin.x..=origin.x + BODY_WIDTH,
        top + 0.5,
        egui::Stroke::new(1.0_f32, d.separator),
    );
    let legend = Rect::from_min_size(
        Pos2::new(origin.x, top + THEME_LEGEND_TOP),
        Vec2::new(BODY_WIDTH, CHECK_ROW),
    );
    ui.painter().text(
        Pos2::new(legend.min.x, legend.center().y + TEXT_NUDGE_Y),
        Align2::LEFT_CENTER,
        "Theme",
        FontId::new(THEME_LEGEND_FONT, weight_family(600)),
        d.label,
    );
    let node = ui.interact(legend, ui.id().with("settings-group-theme"), Sense::hover());
    tag(ui.ctx(), &node, Some("settings-group:Theme"));
    name(ui.ctx(), &node, "Theme");
    // 2. The theme select (a 24 px row, no padding) and the check box.
    let [theme, colorblind] = colors_theme_settings() else {
        return;
    };
    let style = PageStyle {
        label_column: THEME_LABEL_COLUMN,
        grid: false,
    };
    let select_row = RowAt {
        group: 0,
        row: 0,
        x: 0.0,
        width: BODY_WIDTH,
        y: 0.0,
        height: FIELD_HEIGHT,
        lines: vec![theme.label.clone()],
        check: false,
    };
    draw_form(
        ui,
        Pos2::new(origin.x, top + THEME_ROW_TOP),
        &select_row,
        style,
        theme,
        values,
        state,
        true,
        d,
    );
    let check_row = RowAt {
        height: CHECK_ROW,
        lines: vec![colorblind.label.clone()],
        check: true,
        ..select_row
    };
    draw_check(
        ui,
        Pos2::new(origin.x, top + THEME_CHECK_TOP),
        &check_row,
        colorblind,
        values,
        true,
    );
}

/// Where `page`'s groups and rows go, with its labels broken where the browser breaks them (the widths are the ones egui lays out).
pub fn place_page(ui: &Ui, page: &SettingsPageDef, style: PageStyle, d: &Design) -> PageLayout {
    let measure_in = |font: FontId| {
        let painter = ui.painter().clone();
        let colour = d.label;
        move |text: &str| -> f32 {
            painter
                .layout_no_wrap(text.to_owned(), font.clone(), colour)
                .size()
                .x
        }
    };
    let measure_label = measure_in(FontId::new(LABEL_FONT, weight_family(400)));
    let measure_check = measure_in(FontId::new(CHECK_FONT, weight_family(400)));
    let lines_of = |text: &str| wrap_words(text, style.label_column, &measure_label);
    let check_lines_of = |text: &str, width: f32| wrap_words(text, width, &measure_check);
    layout_with(page, style, &lines_of, &check_lines_of)
}

/// A group's caption: capitals, 11 px, 0.4 px apart, in the tertiary label colour. The caption is a node so a test can tell the group.
fn draw_legend(ui: &mut Ui, origin: Pos2, group: &GroupAt, d: &Design) {
    let Some(title) = &group.title else {
        return;
    };
    let rect = Rect::from_min_size(
        Pos2::new(origin.x, origin.y + group.y),
        Vec2::new(BODY_WIDTH, LEGEND_HEIGHT),
    );
    let job = egui::text::LayoutJob::single_section(
        title.to_uppercase(),
        egui::text::TextFormat {
            font_id: FontId::new(LEGEND_FONT, weight_family(600)),
            color: d.label_3,
            extra_letter_spacing: LEGEND_SPACING,
            ..Default::default()
        },
    );
    let galley = ui.painter().layout_job(job);
    let at = Pos2::new(rect.min.x, rect.center().y - galley.size().y / 2.0 + TEXT_NUDGE_Y);
    ui.painter().galley(at, galley, d.label_3);
    let node = ui.interact(rect, ui.id().with(("settings-group", title)), Sense::hover());
    tag(ui.ctx(), &node, Some(&format!("settings-group:{title}")));
    name(ui.ctx(), &node, title);
}

/// A boolean: the box and its label; a press flips it unless the setting is held back by another or by the source being read-only.
fn draw_check(
    ui: &mut Ui,
    top: Pos2,
    place: &RowAt,
    def: &SettingDef,
    values: &mut dyn Values,
    enabled: bool,
) {
    let on = values.value(def) == SettingValue::Bool(true);
    // A label that takes several lines wraps in the width its column leaves and the box is centred against the lines; one line is as before.
    let wrap = (place.lines.len() > 1).then_some((place.width - CHECK_LABEL_X, CHECK_ROW));
    let response = choice_in(
        ui,
        Pos2::new(
            top.x,
            top.y
                + if wrap.is_some() {
                    0.0
                } else {
                    (CHECK_ROW - CHECK_BOX) / 2.0
                },
        ),
        &def.label,
        on,
        false,
        &control_id(&def.key),
        enabled,
        wrap,
        None,
    );
    if enabled && response.clicked() {
        values.set(def, SettingValue::Bool(!on));
    }
}

/// A setting with a label in its column and a control beside it.
#[allow(clippy::too_many_arguments)]
fn draw_form(
    ui: &mut Ui,
    top: Pos2,
    place: &RowAt,
    style: PageStyle,
    def: &SettingDef,
    values: &mut dyn Values,
    state: &mut PagesUi,
    enabled: bool,
    d: &Design,
) {
    let control_x = style.label_column + LABEL_GAP;
    // 1. The label: right-aligned in its column, centred on the row, a line every 16.19 px.
    let label_height = place.lines.len() as f32 * LABEL_LINE;
    let label_top = top.y + (place.height - label_height) / 2.0;
    for (index, line) in place.lines.iter().enumerate() {
        ui.painter().text(
            Pos2::new(
                top.x + style.label_column,
                label_top + (index as f32 + 0.5) * LABEL_LINE + TEXT_NUDGE_Y,
            ),
            Align2::RIGHT_CENTER,
            line,
            FontId::new(LABEL_FONT, weight_family(400)),
            d.label,
        );
    }
    let label_rect = Rect::from_min_size(
        Pos2::new(top.x, label_top),
        Vec2::new(style.label_column, label_height),
    );
    let label_node = ui.interact(
        label_rect,
        ui.id().with(("setting-label", &def.key)),
        Sense::hover(),
    );
    tag(ui.ctx(), &label_node, Some(&format!("setting-label-{}", def.key)));
    name(ui.ctx(), &label_node, &def.label);
    // 2. The control, 24 px high and centred on the row.
    let control_top = top.y + (place.height - FIELD_HEIGHT) / 2.0;
    let at = |width: f32| {
        Rect::from_min_size(
            Pos2::new(top.x + control_x, control_top),
            Vec2::new(width, FIELD_HEIGHT),
        )
    };
    let id = control_id(&def.key);
    match def.kind {
        SettingKind::Choice => {
            let value = text_of(&values.value(def));
            let rect = at(SELECT_WIDTH);
            let response = select_box(ui, rect, &choice_label(def, &value), enabled, &id);
            if enabled && response.clicked() {
                // A press on the open select closes its list; on a closed one it opens it.
                let open = state.open_select.as_ref().is_some_and(|s| s.key == def.key);
                state.open_select = if open {
                    None
                } else {
                    Some(OpenSelect {
                        key: def.key.clone(),
                        anchor: rect,
                    })
                };
            }
        }
        SettingKind::Number => draw_number(ui, at(NUMBER_WIDTH), def, values, state, enabled, &id),
        _ => {
            let value = text_of(&values.value(def));
            let mut text = value.clone();
            // A path or a tool row has a Browse button after its box (none while the row is off: nothing to write the file to).
            let browse = browse_label(def).filter(|_| enabled);
            let button_width = browse.map(|label| browse_spec(label, def, ui).0);
            let box_width = BODY_WIDTH - control_x - button_width.map_or(0.0, |w| w + BROWSE_GAP);
            let response = text_box_hinted(ui, at(box_width), &mut text, enabled, Some(&id), "");
            if enabled && response.changed() && text != value {
                values.set(def, SettingValue::Text(text));
            }
            if let (Some(label), Some(width)) = (browse, button_width) {
                let rect = Rect::from_min_size(
                    Pos2::new(
                        top.x + BODY_WIDTH - width,
                        top.y + (place.height - BROWSE_HEIGHT) / 2.0,
                    ),
                    Vec2::new(width, BROWSE_HEIGHT),
                );
                let (_, test_id) = browse_spec(label, def, ui);
                let spec = NativeButton {
                    label: Some(label),
                    height: BROWSE_HEIGHT,
                    font_size: BROWSE_FONT,
                    padding_x: BROWSE_PAD_X,
                    width: Some(width),
                    test_id: Some(&test_id),
                    ..NativeButton::default()
                };
                if native_button_at(ui, rect, &spec).clicked() {
                    state.browse = Some(BrowseAsk {
                        key: def.key.clone(),
                        tool: def.tool,
                    });
                }
            }
        }
    }
}

/// The label of the Browse button of `def`: "Browse" after a path, "Browse…" after the row that names a merge or diff tool.
fn browse_label(def: &SettingDef) -> Option<&'static str> {
    if def.tool.is_some() {
        Some("Browse\u{2026}")
    } else if def.kind == SettingKind::Path {
        Some("Browse")
    } else {
        None
    }
}

/// The width of a Browse button (its label and padding) and its test id (`tool-browse-<tool>` as in the original; a path's button has
/// none there, so it is named after its setting).
fn browse_spec(label: &str, def: &SettingDef, ui: &Ui) -> (f32, String) {
    let spec = NativeButton {
        label: Some(label),
        height: BROWSE_HEIGHT,
        font_size: BROWSE_FONT,
        padding_x: BROWSE_PAD_X,
        ..NativeButton::default()
    };
    let id = match def.tool {
        Some(SettingTool::Mergetool) => "tool-browse-mergetool".to_owned(),
        Some(SettingTool::Difftool) => "tool-browse-difftool".to_owned(),
        None => format!("browse-{}", def.key),
    };
    (button_auto_width(ui, &spec), id)
}

/// A number box: the text is kept as typed, and a value the schema takes becomes the draft's (the box turns red for one it does not).
fn draw_number(
    ui: &mut Ui,
    rect: Rect,
    def: &SettingDef,
    values: &mut dyn Values,
    state: &mut PagesUi,
    enabled: bool,
    id: &str,
) {
    let value = values.value(def);
    let shown = state
        .numbers
        .entry(def.key.clone())
        .or_insert_with(|| text_of(&value));
    let before = shown.clone();
    // 1. A text that is a number the draft does not hold is a number the schema refused (or one being typed): red.
    let current = match &value {
        SettingValue::Number(n) => Some(*n),
        _ => None,
    };
    let invalid = number_is_refused(shown, current);
    let response = text_box_invalid(ui, rect, shown, Some(id), "", enabled && invalid);
    // 2. Each change of the text offers its number to the draft.
    if enabled && response.changed() && *shown != before {
        if let Some(number) = parse_number(shown) {
            values.set(def, SettingValue::Number(number));
        }
    }
}

/// The list of the open select, above the dialog: the registry's choices, the current one checked. A pick goes to the draft.
pub fn show_select_list(
    ctx: &egui::Context,
    page: &SettingsPageDef,
    values: &mut dyn Values,
    state: &mut PagesUi,
) {
    let Some(open) = state.open_select.clone() else {
        return;
    };
    // 1. The setting must be on the page being shown; a list left over from another page is dropped.
    let extra: &[SettingDef] = if page.id == COLORS_PAGE {
        colors_theme_settings()
    } else {
        &[]
    };
    let def = page
        .groups
        .iter()
        .flat_map(|g| g.settings.iter())
        .chain(extra)
        .find(|s| s.key == open.key);
    let Some(def) = def else {
        state.open_select = None;
        return;
    };
    let current = text_of(&values.value(def));
    let entries: Vec<Entry> = def
        .choices
        .iter()
        .flatten()
        .map(|choice| {
            Entry::Row(Row {
                id: choice.value.clone(),
                test_id: "setting-option".to_owned(),
                label: choice.label.clone(),
                lead: Lead::Check(choice.value == current),
                shortcut: None,
                enabled: true,
                tooltip: None,
            })
        })
        .collect();
    let outcome = popover_menu::show_ordered(
        ctx,
        "settings-select-list",
        open.anchor,
        open.anchor.width(),
        &entries,
        &mut [],
        false,
        egui::Order::Debug,
    );
    // 2. A pick sets the value and closes the list; a press outside, or Escape, only closes it.
    if let Some(chosen) = outcome.chosen {
        values.set(def, SettingValue::Text(chosen));
        state.open_select = None;
    } else if outcome.close {
        state.open_select = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_settings_model::settings_pages;

    fn page(id: &str) -> &'static SettingsPageDef {
        settings_pages().iter().find(|p| p.id == id).expect("page")
    }

    /// One 6 px wide character per letter, so a label's width is easy to reason about.
    fn six_per_char(text: &str) -> f32 {
        text.chars().count() as f32 * 6.0
    }

    fn one_line(text: &str) -> Vec<String> {
        vec![text.to_owned()]
    }

    /// Values kept in a map by registry key (what the draft of a git source does for the page).
    #[derive(Default)]
    struct Held(std::collections::BTreeMap<String, String>);

    impl Values for Held {
        fn value(&self, def: &SettingDef) -> SettingValue {
            SettingValue::Text(self.0.get(&def.key).cloned().unwrap_or_default())
        }
        fn set(&mut self, def: &SettingDef, value: SettingValue) -> bool {
            self.0.insert(def.key.clone(), text_of(&value));
            true
        }
        fn enabled(&self, _page: &SettingsPageDef, _def: &SettingDef) -> bool {
            true
        }
    }

    /// Spec (`renderExtras`, `external-tools.test.ts`): the Browse button of a path setting puts the picked file into that setting.
    #[test]
    fn a_picked_file_goes_into_the_path_setting_that_asked() {
        let mut held = Held::default();
        let ask = BrowseAsk {
            key: "git:commit.template".into(),
            tool: None,
        };
        apply_pick(page("gitconfig"), &mut held, &ask, "/home/me/.gitmessage");
        assert_eq!(
            held.0.get("git:commit.template").map(String::as_str),
            Some("/home/me/.gitmessage")
        );
        assert_eq!(held.0.len(), 1, "{:?}", held.0);
    }

    /// Spec (`renderToolBrowse`): the Browse of the mergetool row names the tool after the file and writes the command that runs it; it
    /// keeps a name that was chosen already (and a built-in tool takes the file as its path).
    #[test]
    fn a_picked_file_for_a_tool_row_names_the_tool_and_writes_how_to_run_it() {
        let ask = BrowseAsk {
            key: "git:merge.tool".into(),
            tool: Some(SettingTool::Mergetool),
        };
        let mut held = Held::default();
        apply_pick(page("gitconfig"), &mut held, &ask, "/t/e2e-merge.sh");
        assert_eq!(
            held.0.get("git:merge.tool").map(String::as_str),
            Some("e2e-merge")
        );
        assert!(
            held.0["git:mergetool.cmd"].starts_with("\"/t/e2e-merge.sh\" "),
            "{:?}",
            held.0
        );
        let mut held = Held::default();
        held.0.insert("git:merge.tool".into(), "meld".into());
        apply_pick(page("gitconfig"), &mut held, &ask, "/t/my-meld.sh");
        assert_eq!(held.0.get("git:merge.tool").map(String::as_str), Some("meld"));
        assert_eq!(
            held.0.get("git:mergetool.path").map(String::as_str),
            Some("/t/my-meld.sh")
        );
        assert!(!held.0.contains_key("git:mergetool.cmd"), "{:?}", held.0);
    }

    /// A Browse button is where Chromium puts it: 26 px high, 8 px after its box, at the row's right edge; the label of a tool row ends in
    /// an ellipsis and a path's does not.
    #[test]
    fn browse_buttons_belong_to_path_and_tool_rows_only() {
        let page = page("gitconfig");
        let labelled: Vec<(&str, Option<&str>)> = page
            .groups
            .iter()
            .flat_map(|g| g.settings.iter())
            .map(|def| (def.key.as_str(), browse_label(def)))
            .filter(|(_, label)| label.is_some())
            .collect();
        assert_eq!(
            labelled,
            [
                ("git:core.editor", Some("Browse")),
                ("git:merge.tool", Some("Browse\u{2026}")),
                ("git:mergetool.path", Some("Browse")),
                ("git:diff.tool", Some("Browse\u{2026}")),
                ("git:difftool.path", Some("Browse")),
                ("git:commit.template", Some("Browse")),
            ]
        );
    }

    /// Chromium (the original's markup, mac skin): General's first row is 22.85 px under the page's top and 17.55 high, the select row
    /// follows 8 px later and is 30 high; the group is 78.39 high.
    #[test]
    fn the_general_page_sits_where_chromium_puts_it() {
        let layout = layout(page("general"), &one_line);
        assert_eq!(layout.groups.len(), 1);
        assert!(
            (layout.groups[0].height - 78.39).abs() < 0.05,
            "{}",
            layout.groups[0].height
        );
        assert!((layout.rows[0].y - 22.85).abs() < 0.05, "{}", layout.rows[0].y);
        assert!((layout.rows[0].height - 17.55).abs() < 0.01);
        assert!((layout.rows[1].y - 48.39).abs() < 0.05, "{}", layout.rows[1].y);
        assert!((layout.rows[1].height - 30.0).abs() < 0.01);
    }

    /// Chromium (the Colors markup): the registry's "Revision graph" group is 142.58 high with its rows 22.85 under its top and 25.55 apart;
    /// the Theme box starts 23 px under it, so 165.58 under the page's top, and is 80.09 high, which puts its select row 198.13 and its
    /// check box 225.13 under the page's top.
    #[test]
    fn the_colors_page_sits_where_chromium_puts_it() {
        let layout = layout(page("colors"), &one_line);
        assert!(
            (layout.groups[0].height - 142.58).abs() < 0.05,
            "{}",
            layout.groups[0].height
        );
        assert!((layout.rows[0].y - 22.85).abs() < 0.05, "{}", layout.rows[0].y);
        assert!((layout.rows[1].y - layout.rows[0].y - 25.55).abs() < 0.05);
        let theme_top = layout.height + THEME_GAP;
        assert!((theme_top - 165.58).abs() < 0.05, "{theme_top}");
        assert!((theme_top + THEME_ROW_TOP - 198.13).abs() < 0.05);
        assert!((theme_top + THEME_CHECK_TOP - 225.13).abs() < 0.05);
        assert!((THEME_GROUP_HEIGHT - 80.09).abs() < 0.01);
    }

    /// The Colors page offers its theme select with the five themes of the original, whatever page it is on.
    #[test]
    fn the_theme_is_a_choice_of_five() {
        let theme = &colors_theme_settings()[0];
        assert_eq!(theme.choices.as_ref().map(Vec::len), Some(5));
        assert_eq!(theme.kind, SettingKind::Choice);
    }

    /// Chromium: Confirmations has three groups 116.49 and 116.49 px apart (91.48 high, then 25 between), the last one 40.39 high.
    #[test]
    fn groups_are_twenty_five_pixels_apart() {
        let layout = layout(page("confirmations"), &one_line);
        let tops: Vec<f32> = layout.groups.iter().map(|g| g.y).collect();
        assert!((tops[1] - 116.49).abs() < 0.05, "{tops:?}");
        assert!((tops[2] - 232.97).abs() < 0.1, "{tops:?}");
        assert!((layout.groups[2].height - 40.39).abs() < 0.05);
        // 1. The first row of a later group is 22.84 under its group's top, like the first group's.
        let third_rows: Vec<&RowAt> = layout.rows.iter().filter(|r| r.group == 2).collect();
        assert!((third_rows[0].y - (tops[2] + 22.84)).abs() < 0.05);
    }

    /// Chromium: a label that wraps to two lines makes its row 38.38 high (32.38 of label and 3 px of padding each side); one line is 30.
    #[test]
    fn a_wrapped_label_makes_a_taller_row() {
        let two = |text: &str| vec![text[..5].to_owned(), text[5..].to_owned()];
        let layout = layout(page("appearance"), &|text: &str| {
            if text.starts_with("Notify") {
                two(text)
            } else {
                one_line(text)
            }
        });
        let heights: Vec<f32> = layout.rows.iter().map(|r| r.height).collect();
        assert!((heights[0] - 30.0).abs() < 0.01, "{heights:?}");
        assert!((heights[4] - 38.38).abs() < 0.01, "{heights:?}");
        // 1. Rows are 8 px apart whatever their heights.
        for pair in layout.rows.windows(2) {
            assert!((pair[1].y - (pair[0].y + pair[0].height + 8.0)).abs() < 0.01);
        }
    }

    /// A group without a title (the git pages) has no legend line: its first row is at the group's top.
    #[test]
    fn a_group_without_a_title_starts_with_its_first_row() {
        let layout = layout(page("gitconfig"), &one_line);
        assert_eq!(layout.groups[0].title, None);
        assert!(layout.rows[0].y.abs() < 0.01);
    }

    /// Chromium (`set_git.html`, mac skin): Config's label column is 170 px, its 13 rows are 30 high and 38 apart in one group of 486.
    #[test]
    fn config_has_a_narrow_label_column_and_rows_thirty_eight_apart() {
        let page = page("gitconfig");
        let style = style_of(page);
        assert!((style.label_column - 170.0).abs() < 0.01);
        assert!(!style.grid);
        let laid = layout_with(page, style, &one_line, &|text, _| vec![text.to_owned()]);
        assert_eq!(laid.rows.len(), 13);
        for (index, row) in laid.rows.iter().enumerate() {
            assert!((row.y - index as f32 * 38.0).abs() < 0.01, "{index}: {}", row.y);
            assert!((row.height - 30.0).abs() < 0.01);
            assert!(row.x.abs() < 0.01 && (row.width - 736.0).abs() < 0.01);
        }
        assert!((laid.groups[0].height - 486.0).abs() < 0.01);
    }

    /// Chromium: Advanced is two columns 359 px wide and 18 apart; two neighbours share a row as tall as the taller, rows are 6 px apart;
    /// a label that does not fit its column wraps (the first of the pair of lines is the width less the box and its 7 px).
    #[test]
    fn advanced_is_a_grid_of_two_columns() {
        let page = page("gitadvanced");
        let style = style_of(page);
        assert!(style.grid);
        let labels: Vec<&str> = page.groups[0].settings.iter().map(|s| s.label.as_str()).collect();
        // The original's page wraps items 0, 2, 3, 4, 6 and 7 onto two lines and keeps 1 and 5 on one.
        let two = |text: &str| {
            let index = labels.iter().position(|l| *l == text).expect("label");
            if matches!(index, 1 | 5) {
                vec![text.to_owned()]
            } else {
                vec![text[..3].to_owned(), text[3..].to_owned()]
            }
        };
        let laid = layout_with(page, style, &one_line, &|text, width| {
            // 1. The text gets the column less the box and the gap before the label.
            assert!((width - (359.0 - 22.0)).abs() < 0.01, "{width}");
            two(text)
        });
        let places: Vec<(f32, f32, f32)> = laid.rows.iter().map(|r| (r.x, r.y, r.height)).collect();
        let want = [
            (0.0, 0.0, 35.09),
            (377.0, 0.0, 17.55),
            (0.0, 41.09, 35.09),
            (377.0, 41.09, 35.09),
            (0.0, 82.18, 35.09),
            (377.0, 82.18, 17.55),
            (0.0, 123.27, 35.09),
            (377.0, 123.27, 35.09),
        ];
        for (got, want) in places.iter().zip(want) {
            assert!(
                (got.0 - want.0).abs() < 0.01
                    && (got.1 - want.1).abs() < 0.05
                    && (got.2 - want.2).abs() < 0.05,
                "{places:?}"
            );
        }
        assert!((laid.rows[0].width - 359.0).abs() < 0.01);
        assert!(
            (laid.groups[0].height - 158.36).abs() < 0.1,
            "{}",
            laid.groups[0].height
        );
    }

    /// A label fills a line while the line fits, then wraps at a space; a word that is too wide stays whole.
    #[test]
    fn words_wrap_at_the_last_space_that_fits() {
        // 1. 20 letters per line at 6 px: "aaaa bbbb cccc dddd" is 19 letters, "eeee" starts the next line.
        assert_eq!(
            wrap_words("aaaa bbbb cccc dddd eeee", 120.0, &six_per_char),
            ["aaaa bbbb cccc dddd", "eeee"]
        );
        assert_eq!(wrap_words("short", 120.0, &six_per_char), ["short"]);
        assert_eq!(
            wrap_words("abcdefghijklmnopqrstuvwxyz tail", 60.0, &six_per_char),
            ["abcdefghijklmnopqrstuvwxyz", "tail"]
        );
    }

    /// The number box takes finite numbers only; an empty box is a box being typed into.
    #[test]
    fn a_number_box_takes_finite_numbers_only() {
        assert_eq!(parse_number("13"), Some(13.0));
        assert_eq!(parse_number(" 24 "), Some(24.0));
        assert_eq!(parse_number("13.5"), Some(13.5));
        assert_eq!(parse_number(""), None);
        assert_eq!(parse_number("abc"), None);
        assert_eq!(parse_number("NaN"), None);
        assert_eq!(parse_number("inf"), None);
        assert_eq!(number_text(13.0), "13");
        assert_eq!(number_text(13.5), "13.5");
    }

    /// The select shows the choice's label; a value the registry does not list shows as stored.
    #[test]
    fn a_select_shows_the_label_of_its_value() {
        let def = &page("appearance").groups[0].settings[0];
        assert_eq!(choice_label(def, "iso"), "ISO 8601");
        assert_eq!(choice_label(def, "relative"), "Relative (3 minutes ago)");
        assert_eq!(choice_label(def, "odd"), "odd");
    }

    /// A box is red while its text is not the number the draft holds: text that is no number, or one the schema refused.
    #[test]
    fn a_box_is_refused_while_its_text_is_not_the_held_number() {
        assert!(!number_is_refused("13", Some(13.0)));
        assert!(number_is_refused("9", Some(13.0)));
        assert!(number_is_refused("abc", Some(13.0)));
        assert!(number_is_refused("", Some(13.0)));
    }

    /// The test id of a control is the original's (`setting-<key>`).
    #[test]
    fn controls_carry_the_originals_test_ids() {
        assert_eq!(
            control_id("general.startWithRecent"),
            "setting-general.startWithRecent"
        );
    }
}
