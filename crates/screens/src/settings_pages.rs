//! The generic pages of the Settings dialog (`settings/generic-page.tsx`): a page is data (`SettingsPageDef`), so one drawing serves
//! General, Appearance, Advanced, Confirmations and "Browse repository window". Every position comes from the original's markup under
//! `styles.css` and the mac skin, rendered by headless Chromium: the group is a flex column whose first item is the legend (a small
//! uppercase caption, 14.84 px) and whose items are 8 px apart; a check box row is 17.55 px; a form row is a 230 px right-aligned label
//! column, 10 px, then the control (a select 290 px, a number 60 px, a text box the rest), 3 px of padding above and below the taller of
//! the label and the 24 px control; two groups are 25 px apart (4 px margin, 9 px page gap, 12 px margin).

use std::collections::BTreeMap;

use egui::{Align2, FontId, Pos2, Rect, Sense, Ui, Vec2};
use gx_settings_model::{SettingDef, SettingKind, SettingValue, SettingsPageDef};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice_enabled, select_box, text_box_hinted, text_box_invalid, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::TEXT_NUDGE_Y;
use gx_ui_kit::widgets::popover_menu::{self, Entry, Lead, Row};

use crate::settings_draft::Draft;

/// The page body's width: the 742 px pane less the 6 px the page keeps free for its scroll bar (`.settings-page { padding-right: 6px }`).
pub const BODY_WIDTH: f32 = 736.0;
/// The label column, the gap and so where a control starts.
const LABEL_COLUMN: f32 = 230.0;
const LABEL_GAP: f32 = 10.0;
const CONTROL_X: f32 = LABEL_COLUMN + LABEL_GAP;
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
/// The legend: 11 px, weight 600, 0.4 px of letter spacing, capitals.
const LEGEND_FONT: f32 = 11.0;
const LEGEND_SPACING: f32 = 0.4;

/// One setting's place on the page, from the page's top.
#[derive(Clone, Debug, PartialEq)]
pub struct RowAt {
    /// Which group and which setting in it.
    pub group: usize,
    pub row: usize,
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

/// The places of `page`'s groups and rows. `lines_of` breaks a form label into the lines the column takes.
pub fn layout(page: &SettingsPageDef, lines_of: &dyn Fn(&str) -> Vec<String>) -> PageLayout {
    let mut groups = Vec::new();
    let mut rows = Vec::new();
    let mut y = 0.0_f32;
    for (group_index, group) in page.groups.iter().enumerate() {
        let top = y;
        // 1. A titled group starts with its legend line; an untitled one starts with its first row.
        let mut cursor = if group.title.is_some() {
            LEGEND_HEIGHT + ITEM_GAP
        } else {
            0.0
        };
        for (row_index, def) in group.settings.iter().enumerate() {
            let check = def.kind == SettingKind::Boolean;
            // 2. A check box row has its own height; a form row is as tall as its label lines or the control, plus the padding.
            let lines = if check {
                vec![def.label.clone()]
            } else {
                lines_of(&def.label)
            };
            let height = if check {
                CHECK_ROW
            } else {
                (lines.len() as f32 * LABEL_LINE).max(FIELD_HEIGHT) + 2.0 * FORM_PAD
            };
            rows.push(RowAt {
                group: group_index,
                row: row_index,
                y: top + cursor,
                height,
                lines,
                check,
            });
            cursor += height + ITEM_GAP;
        }
        // 3. The items are 8 px apart, so the group ends at its last item (no gap after it).
        let height = (cursor - ITEM_GAP).max(0.0);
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
    draft: &mut Draft,
    state: &mut PagesUi,
    d: &Design,
) {
    let label_font = FontId::new(LABEL_FONT, weight_family(400));
    // 1. The label column breaks a label where the browser would; the widths are the ones egui lays out.
    let measure = |text: &str| -> f32 {
        ui.painter()
            .layout_no_wrap(text.to_owned(), label_font.clone(), d.label)
            .size()
            .x
    };
    let lines_of = |text: &str| wrap_words(text, LABEL_COLUMN, &measure);
    let places = layout(page, &lines_of);
    // 2. The captions.
    for group in &places.groups {
        draw_legend(ui, origin, group, d);
    }
    // 3. The rows.
    for place in &places.rows {
        let Some(def) = page
            .groups
            .get(place.group)
            .and_then(|g| g.settings.get(place.row))
        else {
            continue;
        };
        let top = Pos2::new(origin.x, origin.y + place.y);
        let enabled = draft.enabled(page, def);
        if place.check {
            draw_check(ui, top, def, draft, enabled);
        } else {
            draw_form(ui, top, place, def, draft, state, enabled, d);
        }
    }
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

/// A boolean: the box and its label; a press flips it unless the setting is held back by another.
fn draw_check(ui: &mut Ui, top: Pos2, def: &SettingDef, draft: &mut Draft, enabled: bool) {
    let on = draft.value(def) == SettingValue::Bool(true);
    let response = choice_enabled(
        ui,
        Pos2::new(top.x, top.y + (CHECK_ROW - CHECK_BOX) / 2.0),
        &def.label,
        on,
        &control_id(&def.key),
        enabled,
    );
    if enabled && response.clicked() {
        draft.set(def, SettingValue::Bool(!on));
    }
}

/// A setting with a label in its column and a control beside it.
#[allow(clippy::too_many_arguments)]
fn draw_form(
    ui: &mut Ui,
    top: Pos2,
    place: &RowAt,
    def: &SettingDef,
    draft: &mut Draft,
    state: &mut PagesUi,
    enabled: bool,
    d: &Design,
) {
    // 1. The label: right-aligned in its column, centred on the row, a line every 16.19 px.
    let label_height = place.lines.len() as f32 * LABEL_LINE;
    let label_top = top.y + (place.height - label_height) / 2.0;
    for (index, line) in place.lines.iter().enumerate() {
        ui.painter().text(
            Pos2::new(
                top.x + LABEL_COLUMN,
                label_top + (index as f32 + 0.5) * LABEL_LINE + TEXT_NUDGE_Y,
            ),
            Align2::RIGHT_CENTER,
            line,
            FontId::new(LABEL_FONT, weight_family(400)),
            d.label,
        );
    }
    let label_rect = Rect::from_min_size(Pos2::new(top.x, label_top), Vec2::new(LABEL_COLUMN, label_height));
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
            Pos2::new(top.x + CONTROL_X, control_top),
            Vec2::new(width, FIELD_HEIGHT),
        )
    };
    let id = control_id(&def.key);
    match def.kind {
        SettingKind::Choice => {
            let value = text_of(&draft.value(def));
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
        SettingKind::Number => draw_number(ui, at(NUMBER_WIDTH), def, draft, state, enabled, &id),
        _ => {
            let value = text_of(&draft.value(def));
            let mut text = value.clone();
            let response = text_box_hinted(ui, at(BODY_WIDTH - CONTROL_X), &mut text, enabled, Some(&id), "");
            if enabled && response.changed() && text != value {
                draft.set(def, SettingValue::Text(text));
            }
        }
    }
}

/// A number box: the text is kept as typed, and a value the schema takes becomes the draft's (the box turns red for one it does not).
fn draw_number(
    ui: &mut Ui,
    rect: Rect,
    def: &SettingDef,
    draft: &mut Draft,
    state: &mut PagesUi,
    enabled: bool,
    id: &str,
) {
    let value = draft.value(def);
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
            draft.set(def, SettingValue::Number(number));
        }
    }
}

/// The list of the open select, above the dialog: the registry's choices, the current one checked. A pick goes to the draft.
pub fn show_select_list(ctx: &egui::Context, page: &SettingsPageDef, draft: &mut Draft, state: &mut PagesUi) {
    let Some(open) = state.open_select.clone() else {
        return;
    };
    // 1. The setting must be on the page being shown; a list left over from another page is dropped.
    let def = page
        .groups
        .iter()
        .flat_map(|g| g.settings.iter())
        .find(|s| s.key == open.key);
    let Some(def) = def else {
        state.open_select = None;
        return;
    };
    let current = text_of(&draft.value(def));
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
        draft.set(def, SettingValue::Text(chosen));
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
