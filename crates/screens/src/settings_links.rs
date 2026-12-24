//! The Revision links page of the Settings dialog (`settings/custom-pages.tsx` `RevisionLinksPage`): a list of rules on the left with a
//! button for each starter rule and one to remove the selected rule, and the selected rule's fields on the right.
//!
//! The rules are one JSON text in the draft (`values["links.definitions"]`); every change writes the whole list back. The rules of editing
//! are plain functions on the list so they are unit tests; the drawing below them follows the original's markup measured in headless
//! Chromium (`.links-page`, `.two-pane`, `.ui-list`, `.inline-row` under the mac skin).

use egui::{Align2, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use gx_links::links::{link_templates, parse_link_definitions, LinkDefinition, LinkSearchTarget};
use gx_settings_model::{links_definitions_setting, SettingValue};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice_in, choice_width, text_box_hinted, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{button_auto_width, native_button_at, Tone, TEXT_NUDGE_Y};

use crate::settings_pages::{wrap_words, Values, BODY_WIDTH};
use crate::submodules_dialog::action_spec;

/// What the page keeps between frames: the rule being edited and whether the page has picked its first rule yet.
#[derive(Clone, Debug, Default)]
pub struct LinksUi {
    /// The rule being edited (`selected`): its place in the stored list.
    pub selected: Option<usize>,
    /// The page picks the first rule when it is shown (`useState(definitions.length > 0 ? 0 : undefined)`).
    pub started: bool,
}

/// One change of the selected rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkChange {
    Name(String),
    Category(String),
    Enabled(bool),
    /// A place to search was ticked or unticked (`toggleTarget`).
    Target(LinkSearchTarget),
    Pattern(String),
    Nested(String),
    Url(String),
}

/// The rule the page selects first: the first one, when there is any.
pub fn initial_selection(rules: &[LinkDefinition]) -> Option<usize> {
    (!rules.is_empty()).then_some(0)
}

/// `rules` with `template` added at the end, and the place of the added rule (it becomes the selected one).
pub fn added(rules: &[LinkDefinition], template: &LinkDefinition) -> (Vec<LinkDefinition>, usize) {
    let mut next = rules.to_vec();
    next.push(template.clone());
    (next, rules.len())
}

/// `rules` without the one at `selected`; no rule is selected afterwards.
pub fn removed(rules: &[LinkDefinition], selected: usize) -> Vec<LinkDefinition> {
    rules
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != selected)
        .map(|(_, rule)| rule.clone())
        .collect()
}

/// `rules` with `change` made to the rule at `selected`, or `None` when there is no such rule (nothing to change).
pub fn changed(rules: &[LinkDefinition], selected: usize, change: LinkChange) -> Option<Vec<LinkDefinition>> {
    let mut next = rules.to_vec();
    let rule = next.get_mut(selected)?;
    match change {
        LinkChange::Name(text) => rule.name = text,
        LinkChange::Category(text) => rule.category = text,
        LinkChange::Enabled(on) => rule.enabled = on,
        // A place that is searched is left out, one that is not is added after the others.
        LinkChange::Target(target) => {
            if rule.search_in.contains(&target) {
                rule.search_in.retain(|t| *t != target);
            } else {
                rule.search_in.push(target);
            }
        }
        LinkChange::Pattern(text) => rule.search_pattern = text,
        LinkChange::Nested(text) => rule.nested_pattern = text,
        LinkChange::Url(text) => rule.url_template = text,
    }
    Some(next)
}

/// The text the draft stores for `rules` (`JSON.stringify`).
pub fn encode(rules: &[LinkDefinition]) -> String {
    serde_json::to_string(rules).unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------------------------------------------
// geometry (headless Chromium on the original's markup, mac skin; positions are relative to the page's top left)
// ---------------------------------------------------------------------------------------------------------------------------------

/// `.links-page { padding: 8px }`.
const PAD: f32 = 8.0;
/// `.links-page .two-pane-left { width: 220px }` and the 10 px gap between the panes.
const LEFT_WIDTH: f32 = 220.0;
const PANE_GAP: f32 = 10.0;
/// The left column is a flex column with a 4 px gap; the description has 10 px under it.
const COLUMN_GAP: f32 = 4.0;
const INTRO_FONT: f32 = 12.0;
const INTRO_LINE: f32 = 16.19;
const INTRO_MARGIN: f32 = 10.0;
/// A list row: 30 high, 10 px of padding, the name at 12.5 px and the category at 12 px.
const ITEM_HEIGHT: f32 = 30.0;
const ITEM_PAD: f32 = 10.0;
const ITEM_FONT: f32 = 12.5;
const CATEGORY_FONT: f32 = 12.0;
const ITEM_RADIUS: u8 = 6;
const LIST_RADIUS: u8 = 8;
/// The button row under the list: a rule, 8 px of padding, 32 px buttons 6 px apart, 4 px of margin under it.
const BUTTON_HEIGHT: f32 = 32.0;
const BUTTON_GAP: f32 = 6.0;
const ROW_PAD_TOP: f32 = 8.0;
const ROW_MARGIN_BOTTOM: f32 = 4.0;
/// The right column: a 120 px label column and 8 px to the box; rows 24 high with 3 px of margin; 10 px between the children.
const LABEL_COLUMN: f32 = 120.0;
const FORM_GAP: f32 = 8.0;
const FORM_MARGIN: f32 = 3.0;
const RIGHT_GAP: f32 = 10.0;
const CHECK_ROW: f32 = 17.55;
const CHECK_BOX: f32 = 15.0;
const LABEL_FONT: f32 = 12.0;
const LABEL_LINE: f32 = 16.19;
/// The "Search in" row: 4 px of margin, a rule and 8 px of padding above a 17.55 line, its children 8 px apart.
const SEARCH_MARGIN: f32 = 4.0;
const SEARCH_PAD_TOP: f32 = 9.0;
const SEARCH_GAP: f32 = 8.0;
const SEARCH_FONT: f32 = 13.0;

/// The width of the right column.
const RIGHT_WIDTH: f32 = BODY_WIDTH - 2.0 * PAD - LEFT_WIDTH - PANE_GAP;

/// The test ids of the page: `links-page`, `links-list`, `links-item-<n>`, `links-add-<n>`, `links-remove`, `link-name`, `link-category`,
/// `link-enabled`, `link-search-<target>`, `link-pattern`, `link-nested` and `link-url`.
fn target_id(target: LinkSearchTarget) -> &'static str {
    match target {
        LinkSearchTarget::Message => "link-search-message",
        LinkSearchTarget::LocalBranch => "link-search-localBranch",
        LinkSearchTarget::RemoteBranch => "link-search-remoteBranch",
    }
}

fn target_label(target: LinkSearchTarget) -> &'static str {
    match target {
        LinkSearchTarget::Message => "Message",
        LinkSearchTarget::LocalBranch => "Local branch name",
        LinkSearchTarget::RemoteBranch => "Remote branch name",
    }
}

const TARGETS: [LinkSearchTarget; 3] = [
    LinkSearchTarget::Message,
    LinkSearchTarget::LocalBranch,
    LinkSearchTarget::RemoteBranch,
];

/// The words under the list's heading (`links-intro`).
const INTRO: &str = "Revision links turn issue ids in commit messages and branch names into clickable links.";

/// The height of the button row for `rows` rows of buttons: its rule, its padding and the rows.
fn button_row_height(rows: usize) -> f32 {
    1.0 + ROW_PAD_TOP + rows as f32 * BUTTON_HEIGHT + rows.saturating_sub(1) as f32 * BUTTON_GAP
}

/// Where each button of widths `widths` goes in a row `width` wide, as (x, row): a button that does not fit after the others starts the
/// next row (`flex-wrap: wrap`, 6 px between buttons).
pub fn flow_buttons(widths: &[f32], width: f32) -> Vec<(f32, usize)> {
    let mut places = Vec::new();
    let (mut x, mut row) = (0.0_f32, 0_usize);
    for &w in widths {
        // 1. A button that would pass the edge starts a new row, unless it is the first of its row.
        if x > 0.0 && x + w > width {
            x = 0.0;
            row += 1;
        }
        places.push((x, row));
        x += w + BUTTON_GAP;
    }
    places
}

/// Draws the page with its top-left corner at `origin`, `height` tall, editing the rules in `values`.
pub fn draw(
    ui: &mut Ui,
    origin: Pos2,
    height: f32,
    values: &mut dyn Values,
    state: &mut LinksUi,
    d: &Design,
) {
    let def = links_definitions_setting();
    let stored = match values.value(def) {
        SettingValue::Text(text) => text,
        _ => String::new(),
    };
    let rules = parse_link_definitions(Some(&stored));
    // 1. The first time the page is drawn it selects the first rule.
    if !state.started {
        state.started = true;
        state.selected = initial_selection(&rules);
    }
    let current = state.selected.and_then(|index| rules.get(index));
    let page = Rect::from_min_size(origin, Vec2::new(BODY_WIDTH, height));
    let node = ui.interact(page, ui.id().with("links-page"), Sense::hover());
    tag(ui.ctx(), &node, Some("links-page"));
    let mut next: Option<Vec<LinkDefinition>> = None;
    // 2. The left column.
    let left = Rect::from_min_size(
        Pos2::new(origin.x + PAD, origin.y + PAD),
        Vec2::new(LEFT_WIDTH, height - 2.0 * PAD),
    );
    draw_left(ui, left, &rules, state, &mut next, d);
    // 3. The right column.
    let right_top = Pos2::new(origin.x + PAD + LEFT_WIDTH + PANE_GAP, origin.y + PAD);
    let current = current.cloned();
    if let Some(change) = draw_right(ui, right_top, current.as_ref(), d) {
        if let Some(index) = state.selected {
            if let Some(changed) = changed(&rules, index, change) {
                next = Some(changed);
            }
        }
    }
    // 4. What changed goes back into the draft as one text.
    if let Some(next) = next {
        values.set(def, SettingValue::Text(encode(&next)));
    }
}

/// The description, the list and the buttons.
fn draw_left(
    ui: &mut Ui,
    column: Rect,
    rules: &[LinkDefinition],
    state: &mut LinksUi,
    next: &mut Option<Vec<LinkDefinition>>,
    d: &Design,
) {
    // 1. The description: 12 px in the second label colour, broken into lines of the column's width.
    let font = FontId::new(INTRO_FONT, weight_family(400));
    let measure = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), d.label_2)
            .size()
            .x
    };
    let lines = wrap_words(INTRO, column.width(), &measure);
    for (index, line) in lines.iter().enumerate() {
        ui.painter().text(
            Pos2::new(
                column.min.x,
                column.min.y + (index as f32 + 0.5) * INTRO_LINE + TEXT_NUDGE_Y,
            ),
            Align2::LEFT_CENTER,
            line,
            font.clone(),
            d.label_2,
        );
    }
    let intro_height = lines.len() as f32 * INTRO_LINE;
    // 2. The buttons' places decide where the list ends: it takes what is left above them.
    let specs: Vec<(String, Tone, String)> = link_templates()
        .iter()
        .enumerate()
        .map(|(index, template)| {
            (
                format!("Add {}", template.name),
                Tone::Default,
                format!("links-add-{index}"),
            )
        })
        .chain(std::iter::once((
            "Remove".to_owned(),
            Tone::Danger,
            "links-remove".to_owned(),
        )))
        .collect();
    let widths: Vec<f32> = specs
        .iter()
        .map(|(label, tone, id)| button_auto_width(ui, &action_spec(label, None, *tone, true, id)))
        .collect();
    let places = flow_buttons(&widths, column.width());
    let rows = places.last().map_or(0, |(_, row)| row + 1);
    let row_height = button_row_height(rows);
    let row_top = column.max.y - ROW_MARGIN_BOTTOM - row_height;
    let list = Rect::from_min_max(
        Pos2::new(
            column.min.x,
            column.min.y + intro_height + INTRO_MARGIN + COLUMN_GAP,
        ),
        Pos2::new(column.max.x, row_top - COLUMN_GAP),
    );
    draw_list(ui, list, rules, state, d);
    // 3. The rule above the buttons, then the buttons.
    ui.painter().rect_filled(
        Rect::from_min_size(Pos2::new(column.min.x, row_top), Vec2::new(column.width(), 1.0)),
        0.0,
        d.separator,
    );
    let selected_rule = state.selected.filter(|index| *index < rules.len());
    for (index, ((label, tone, id), (x, row))) in specs.iter().zip(places.iter()).enumerate() {
        let enabled = *id != "links-remove" || selected_rule.is_some();
        let rect = Rect::from_min_size(
            Pos2::new(
                column.min.x + x,
                row_top + 1.0 + ROW_PAD_TOP + *row as f32 * (BUTTON_HEIGHT + BUTTON_GAP),
            ),
            Vec2::new(widths[index], BUTTON_HEIGHT),
        );
        let spec = gx_ui_kit::widgets::native::NativeButton {
            width: Some(rect.width()),
            ..action_spec(label, None, *tone, enabled, id)
        };
        if !native_button_at(ui, rect, &spec).clicked() {
            continue;
        }
        // 4. Add puts the starter rule at the end and selects it; Remove drops the selected rule and selects nothing.
        if *id == "links-remove" {
            if let Some(selected) = selected_rule {
                *next = Some(removed(rules, selected));
                state.selected = None;
            }
        } else if let Some(template) = link_templates().get(index) {
            let (added_rules, at) = added(rules, template);
            *next = Some(added_rules);
            state.selected = Some(at);
        }
    }
}

/// The list: a bordered box with a row for each rule (its name, and its category at the right edge); the selected row in the selection
/// tint. An empty list says so.
fn draw_list(ui: &mut Ui, list: Rect, rules: &[LinkDefinition], state: &mut LinksUi, d: &Design) {
    ui.painter()
        .rect_filled(list, CornerRadius::same(LIST_RADIUS), d.content);
    ui.painter().rect_stroke(
        list,
        CornerRadius::same(LIST_RADIUS),
        Stroke::new(1.0_f32, d.separator),
        egui::StrokeKind::Inside,
    );
    let frame = ui.interact(list, ui.id().with("links-list"), Sense::hover());
    tag(ui.ctx(), &frame, Some("links-list"));
    let inner = list.shrink(1.0);
    if rules.is_empty() {
        // The empty message sits in the list's top left corner.
        ui.painter().text(
            Pos2::new(inner.min.x, inner.min.y + 7.5 + TEXT_NUDGE_Y),
            Align2::LEFT_CENTER,
            "No link definitions.",
            FontId::new(CATEGORY_FONT, weight_family(400)),
            d.label_2,
        );
        return;
    }
    for (index, rule) in rules.iter().enumerate() {
        let rect = Rect::from_min_size(
            Pos2::new(inner.min.x, inner.min.y + index as f32 * ITEM_HEIGHT),
            Vec2::new(inner.width(), ITEM_HEIGHT),
        );
        // A row that is below the list's bottom edge is not drawn (the list does not scroll here).
        if rect.max.y > inner.max.y {
            break;
        }
        let response = ui.interact(rect, ui.id().with(("links-item", index)), Sense::click());
        gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::ListBoxOption);
        let fill = if state.selected == Some(index) {
            Some(d.selection_tint)
        } else if response.hovered() {
            Some(d.control_hover)
        } else {
            None
        };
        if let Some(fill) = fill {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(ITEM_RADIUS), fill);
        }
        let center = rect.center().y + TEXT_NUDGE_Y;
        ui.painter().text(
            Pos2::new(rect.min.x + ITEM_PAD, center),
            Align2::LEFT_CENTER,
            &rule.name,
            FontId::new(ITEM_FONT, weight_family(400)),
            d.label,
        );
        ui.painter().text(
            Pos2::new(rect.max.x - ITEM_PAD, center),
            Align2::RIGHT_CENTER,
            &rule.category,
            FontId::new(CATEGORY_FONT, weight_family(400)),
            d.label_2,
        );
        tag(ui.ctx(), &response, Some(&format!("links-item-{index}")));
        name(ui.ctx(), &response, &format!("{} {}", rule.name, rule.category));
        if response.clicked() {
            state.selected = Some(index);
        }
    }
}

/// The selected rule's fields. `rule` is `None` while nothing is selected: the fields show nothing and are off. Returns what the person
/// changed this frame.
fn draw_right(ui: &mut Ui, top_left: Pos2, rule: Option<&LinkDefinition>, d: &Design) -> Option<LinkChange> {
    let enabled = rule.is_some();
    let mut change = None;
    let mut y = top_left.y;
    // 1. Name and Category: a label in a 120 px column and a box beside it, each 3 px from its neighbours.
    let text_rows = [
        TextRow {
            label: "Name",
            id: "link-name",
            value: rule.map(|r| r.name.clone()).unwrap_or_default(),
            make: LinkChange::Name,
        },
        TextRow {
            label: "Category",
            id: "link-category",
            value: rule.map(|r| r.category.clone()).unwrap_or_default(),
            make: LinkChange::Category,
        },
    ];
    for row in text_rows {
        y += FORM_MARGIN;
        change = text_row(ui, Pos2::new(top_left.x, y), row, enabled, d).or(change);
        y += FIELD_HEIGHT + FORM_MARGIN + RIGHT_GAP;
    }
    // 2. "Enabled".
    let on = rule.is_some_and(|r| r.enabled);
    let response = choice_in(
        ui,
        Pos2::new(top_left.x, y + (CHECK_ROW - CHECK_BOX) / 2.0),
        "Enabled",
        on,
        false,
        "link-enabled",
        enabled,
        None,
        None,
    );
    if enabled && response.clicked() {
        change = Some(LinkChange::Enabled(!on));
    }
    y += CHECK_ROW + RIGHT_GAP;
    // 3. "Search in" with a box for each place: a rule above the row, then the words and the three boxes 8 px apart.
    y += SEARCH_MARGIN;
    ui.painter().rect_filled(
        Rect::from_min_size(Pos2::new(top_left.x, y), Vec2::new(RIGHT_WIDTH, 1.0)),
        0.0,
        d.separator,
    );
    let line = y + SEARCH_PAD_TOP;
    let font = FontId::new(SEARCH_FONT, weight_family(400));
    let words = ui
        .painter()
        .layout_no_wrap("Search in".to_owned(), font.clone(), d.label);
    ui.painter().text(
        Pos2::new(top_left.x, line + CHECK_ROW / 2.0 + TEXT_NUDGE_Y),
        Align2::LEFT_CENTER,
        "Search in",
        font,
        d.label,
    );
    let mut x = top_left.x + words.size().x + SEARCH_GAP;
    for target in TARGETS {
        let ticked = rule.is_some_and(|r| r.search_in.contains(&target));
        let response = choice_in(
            ui,
            Pos2::new(x, line + (CHECK_ROW - CHECK_BOX) / 2.0),
            target_label(target),
            ticked,
            false,
            target_id(target),
            enabled,
            None,
            None,
        );
        if enabled && response.clicked() {
            change = Some(LinkChange::Target(target));
        }
        x += choice_width(ui, target_label(target)) + SEARCH_GAP;
    }
    y = line + CHECK_ROW + SEARCH_MARGIN + RIGHT_GAP;
    // 4. Search pattern, Nested pattern and URL.
    let text_rows = [
        TextRow {
            label: "Search pattern",
            id: "link-pattern",
            value: rule.map(|r| r.search_pattern.clone()).unwrap_or_default(),
            make: LinkChange::Pattern,
        },
        TextRow {
            label: "Nested pattern",
            id: "link-nested",
            value: rule.map(|r| r.nested_pattern.clone()).unwrap_or_default(),
            make: LinkChange::Nested,
        },
        TextRow {
            label: "URL",
            id: "link-url",
            value: rule.map(|r| r.url_template.clone()).unwrap_or_default(),
            make: LinkChange::Url,
        },
    ];
    for row in text_rows {
        y += FORM_MARGIN;
        change = text_row(ui, Pos2::new(top_left.x, y), row, enabled, d).or(change);
        y += FIELD_HEIGHT + FORM_MARGIN + RIGHT_GAP;
    }
    change
}

/// One label-and-box row: its label, its test id, what the box holds and how an edit of it becomes a change.
struct TextRow {
    label: &'static str,
    id: &'static str,
    value: String,
    make: fn(String) -> LinkChange,
}

/// A label in its column and a box beside it; the change when the text was edited.
fn text_row(ui: &mut Ui, top_left: Pos2, row: TextRow, enabled: bool, d: &Design) -> Option<LinkChange> {
    // 1. The label is right-aligned in its column and centred on the row.
    let area = Rect::from_min_size(top_left, Vec2::new(RIGHT_WIDTH, FIELD_HEIGHT));
    ui.painter().text(
        Pos2::new(area.min.x + LABEL_COLUMN, area.center().y + TEXT_NUDGE_Y),
        Align2::RIGHT_CENTER,
        row.label,
        FontId::new(LABEL_FONT, weight_family(400)),
        d.label,
    );
    let node = ui.interact(
        Rect::from_min_size(
            Pos2::new(area.min.x, area.center().y - LABEL_LINE / 2.0),
            Vec2::new(LABEL_COLUMN, LABEL_LINE),
        ),
        ui.id().with(("links-label", row.id)),
        Sense::hover(),
    );
    tag(ui.ctx(), &node, Some(&format!("{}-label", row.id)));
    name(ui.ctx(), &node, row.label);
    // 2. The box fills the rest of the row.
    let box_rect = Rect::from_min_size(
        Pos2::new(area.min.x + LABEL_COLUMN + FORM_GAP, area.min.y),
        Vec2::new(RIGHT_WIDTH - LABEL_COLUMN - FORM_GAP, FIELD_HEIGHT),
    );
    let mut text = row.value.clone();
    let response = text_box_hinted(ui, box_rect, &mut text, enabled, Some(row.id), "");
    (enabled && response.changed() && text != row.value).then(|| (row.make)(text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_links::links::LINK_DEFINITIONS_SETTING_KEY;

    fn rule(name: &str) -> LinkDefinition {
        LinkDefinition {
            name: name.into(),
            category: "Cat".into(),
            enabled: true,
            search_in: vec![LinkSearchTarget::Message],
            search_pattern: "x".into(),
            nested_pattern: String::new(),
            url_template: "u/{0}".into(),
        }
    }

    /// Spec (`useState(definitions.length > 0 ? 0 : undefined)`): the page starts on the first rule, or on none.
    #[test]
    fn the_page_starts_on_the_first_rule_when_there_is_one() {
        assert_eq!(initial_selection(&[]), None);
        assert_eq!(initial_selection(&[rule("a"), rule("b")]), Some(0));
    }

    /// Spec (`add`): the starter rule goes at the end and becomes the selected one.
    #[test]
    fn adding_a_rule_puts_it_last_and_selects_it() {
        let templates = link_templates();
        let (next, at) = added(&[rule("a")], &templates[0]);
        assert_eq!(at, 1);
        assert_eq!(next.len(), 2);
        assert_eq!(next[1].name, "GitHub issue");
        assert_eq!(next[0].name, "a");
        // The two starters are the original's (`LINK_TEMPLATES`): a GitHub and a Jira rule.
        assert_eq!(
            templates.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
            ["GitHub issue", "Jira issue"]
        );
    }

    /// Spec (`Remove`): the selected rule goes and the others stay in order.
    #[test]
    fn removing_drops_only_the_selected_rule() {
        let rules = [rule("a"), rule("b"), rule("c")];
        let next = removed(&rules, 1);
        assert_eq!(
            next.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            ["a", "c"]
        );
    }

    /// Spec (`update`, `toggleTarget`): a change touches the selected rule only; a place that is searched is dropped when toggled, one that
    /// is not is appended; there is nothing to change when no rule has that place.
    #[test]
    fn a_change_touches_the_selected_rule_only() {
        let rules = [rule("a"), rule("b")];
        let next = changed(&rules, 1, LinkChange::Name("B".into())).unwrap();
        assert_eq!((next[0].name.as_str(), next[1].name.as_str()), ("a", "B"));
        let next = changed(&rules, 0, LinkChange::Target(LinkSearchTarget::LocalBranch)).unwrap();
        assert_eq!(
            next[0].search_in,
            [LinkSearchTarget::Message, LinkSearchTarget::LocalBranch]
        );
        let next = changed(&next, 0, LinkChange::Target(LinkSearchTarget::Message)).unwrap();
        assert_eq!(next[0].search_in, [LinkSearchTarget::LocalBranch]);
        let next = changed(&rules, 0, LinkChange::Enabled(false)).unwrap();
        assert!(!next[0].enabled && next[1].enabled);
        assert_eq!(changed(&rules, 2, LinkChange::Name("x".into())), None);
    }

    /// The text stored is what `JSON.stringify` makes of the rules, in the field order the original writes, and reads back the same.
    #[test]
    fn the_stored_text_is_the_rules_as_json_and_reads_back() {
        let rules = vec![rule("a")];
        assert_eq!(
            encode(&rules),
            r#"[{"name":"a","category":"Cat","enabled":true,"searchIn":["message"],"searchPattern":"x","nestedPattern":"","urlTemplate":"u/{0}"}]"#
        );
        assert_eq!(parse_link_definitions(Some(&encode(&rules))), rules);
        assert_eq!(encode(&[]), "[]");
    }

    /// The page edits the key the rules are read from.
    #[test]
    fn the_page_edits_the_key_the_links_are_read_from() {
        assert_eq!(links_definitions_setting().key, LINK_DEFINITIONS_SETTING_KEY);
    }

    /// Chromium (`flex-wrap: wrap`, 6 px between): the two Add buttons do not fit one row in the 220 px column, so the second starts
    /// a new row, and Remove joins it when it fits after it.
    #[test]
    fn buttons_wrap_like_a_flex_row() {
        let places = flow_buttons(&[144.36, 122.38, 82.58], 220.0);
        assert_eq!(places[0], (0.0, 0));
        assert_eq!(places[1], (0.0, 1));
        assert!(
            (places[2].0 - 128.38).abs() < 0.01 && places[2].1 == 1,
            "{places:?}"
        );
        // A button wider than the row still takes its own row.
        assert_eq!(flow_buttons(&[300.0, 10.0], 220.0), [(0.0, 0), (0.0, 1)]);
    }

    /// Chromium: two rows of buttons make a row 79 high (rule 1, padding 8, 32 + 6 + 32); one row is 41.
    #[test]
    fn the_button_row_is_as_high_as_chromium_makes_it() {
        assert!((button_row_height(2) - 79.0).abs() < 0.01);
        assert!((button_row_height(1) - 41.0).abs() < 0.01);
    }
}
