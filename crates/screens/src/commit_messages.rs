//! The Commit dialog's earlier messages and message templates (spec `commit-dialog.tsx`: `HISTORY_KEY`, `HISTORY_LIMIT`, `firstLine`,
//! `buildCommitToolbar`; `commit-templates.tsx`: `CommitTemplate`, `TEMPLATES_KEY`, `uniqueName`, and the dialog's `update`, `add`,
//! `remove`, `save`).
//!
//! Pure rules only: what is remembered, which rows the two menus list and what a row stands for. The popovers and the templates dialog
//! draw them.

use gx_ui_kit::widgets::popover_menu::{Entry, Lead, Row};
use serde_json::{json, Value};

/// The key the earlier messages are remembered under (`HISTORY_KEY`).
pub const HISTORY_KEY: &str = "commit.messageHistory";
/// How many earlier messages are kept (`HISTORY_LIMIT`).
pub const HISTORY_LIMIT: usize = 30;
/// The key the templates are remembered under (`TEMPLATES_KEY`).
pub const TEMPLATES_KEY: &str = "commit.templates";

/// A row shows the first line of a message; a longer one is cut to 77 characters and an ellipsis (`firstLine`).
const FIRST_LINE_MAX: usize = 80;
const FIRST_LINE_CUT: usize = 77;

/// A named message skeleton (`CommitTemplate`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Template {
    pub name: String,
    pub text: String,
}

/// What a row of the two menus stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// The earlier message at this place of the list: it replaces the box.
    Earlier(usize),
    /// The template at this place of the list: its text replaces the box.
    Template(usize),
    /// "Edit templates…".
    EditTemplates,
}

/// The remembered messages (`usePersistedState<readonly string[]>`): anything but a list is nothing remembered; an item that is not a
/// text is skipped.
pub fn history_from_pref(value: Option<&Value>) -> Vec<String> {
    // 1. Not a list: nothing remembered.
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    // 2. A list: its texts, in order.
    items
        .iter()
        .filter_map(|item| item.as_str().map(str::to_owned))
        .collect()
}

/// The list after a commit with `text` (`[text, ...history.filter((entry) => entry !== text)].slice(0, HISTORY_LIMIT)`).
pub fn remember(history: &[String], text: &str) -> Vec<String> {
    // 1. The new text first, then the others without a copy of it, 30 at most.
    let mut next = vec![text.to_owned()];
    next.extend(history.iter().filter(|entry| entry.as_str() != text).cloned());
    next.truncate(HISTORY_LIMIT);
    next
}

/// `firstLine`: the text up to the first line break, cut when it is longer than 80 UTF-16 units.
pub fn first_line(text: &str) -> String {
    // 1. Up to the first line break.
    let line = text.split('\n').next().unwrap_or("");
    // 2. `line.length` counts UTF-16 units: a line that fits is shown whole.
    if line.encode_utf16().count() <= FIRST_LINE_MAX {
        return line.to_owned();
    }
    // 3. Otherwise the first 77 units and an ellipsis; a letter that would be cut in half (two units) is left out whole.
    let mut cut = String::new();
    let mut used = 0;
    for letter in line.chars() {
        used += letter.len_utf16();
        if used > FIRST_LINE_CUT {
            break;
        }
        cut.push(letter);
    }
    cut.push('…');
    cut
}

/// The rows of the "Commit message" menu: "(no earlier messages)" (disabled) or one row per earlier message.
pub fn history_rows(history: &[String]) -> Vec<Entry> {
    // 1. Nothing remembered: one row that says so and cannot be chosen.
    if history.is_empty() {
        return vec![Entry::Row(Row {
            id: "no-history".to_owned(),
            test_id: "no-history".to_owned(),
            label: "(no earlier messages)".to_owned(),
            lead: Lead::Check(false),
            shortcut: None,
            enabled: false,
            tooltip: None,
        })];
    }
    // 2. A row per message: its first line, the whole message as the tooltip.
    history
        .iter()
        .enumerate()
        .map(|(index, message)| {
            Entry::Row(Row {
                id: format!("history-{index}"),
                test_id: format!("history-{index}"),
                label: first_line(message),
                lead: Lead::Check(false),
                shortcut: None,
                enabled: true,
                tooltip: Some(message.clone()),
            })
        })
        .collect()
}

/// The remembered templates (`usePersistedState<readonly CommitTemplate[]>`): anything but a list is none; an item without a text
/// name and a text body is skipped.
pub fn templates_from_pref(value: Option<&Value>) -> Vec<Template> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            Some(Template {
                name: item.get("name")?.as_str()?.to_owned(),
                text: item.get("text")?.as_str()?.to_owned(),
            })
        })
        .collect()
}

/// The templates as they are stored.
pub fn templates_to_pref(templates: &[Template]) -> Value {
    Value::Array(
        templates
            .iter()
            .map(|t| json!({ "name": t.name, "text": t.text }))
            .collect(),
    )
}

/// The rows of the "Commit templates" menu: one per template, a rule, "Edit templates…".
pub fn template_rows(templates: &[Template]) -> Vec<Entry> {
    // 1. A row per template: its name; the row's id is its place (two templates may share a name), its test id is `template-<name>`.
    let mut entries: Vec<Entry> = templates
        .iter()
        .enumerate()
        .map(|(index, template)| {
            Entry::Row(Row {
                id: format!("template-{index}"),
                test_id: format!("template-{}", template.name),
                label: template.name.clone(),
                lead: Lead::Check(false),
                shortcut: None,
                enabled: true,
                tooltip: None,
            })
        })
        .collect();
    // 2. A rule, then the way to the dialog.
    entries.push(Entry::Rule);
    entries.push(Entry::Row(Row {
        id: "edit-templates".to_owned(),
        test_id: "edit-templates".to_owned(),
        label: "Edit templates…".to_owned(),
        lead: Lead::Check(false),
        shortcut: None,
        enabled: true,
        tooltip: None,
    }));
    entries
}

/// What a row id of either menu stands for.
pub fn pick_of(id: &str) -> Option<Pick> {
    if id == "edit-templates" {
        return Some(Pick::EditTemplates);
    }
    if let Some(place) = id.strip_prefix("history-") {
        return place.parse().ok().map(Pick::Earlier);
    }
    id.strip_prefix("template-")?.parse().ok().map(Pick::Template)
}

/// `uniqueName`: "Template N", N counting from one more than the number of templates until the name is free.
pub fn unique_name(existing: &[Template]) -> String {
    // 1. Start one past the count, go up until no template has the name.
    let mut number = existing.len() + 1;
    while existing.iter().any(|t| t.name == format!("Template {number}")) {
        number += 1;
    }
    format!("Template {number}")
}

/// The templates that are kept when the dialog is saved (`save`): the ones whose name is more than blanks.
pub fn kept(draft: &[Template]) -> Vec<Template> {
    draft
        .iter()
        .filter(|t| !t.name.trim().is_empty())
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    fn template(name: &str, text: &str) -> Template {
        Template {
            name: name.to_owned(),
            text: text.to_owned(),
        }
    }

    /// The label and the enabled flag of every row of a menu; a rule is `("---", true)`.
    fn labels(entries: &[Entry]) -> Vec<(String, bool)> {
        entries
            .iter()
            .map(|e| match e {
                Entry::Row(r) => (r.label.clone(), r.enabled),
                _ => ("---".to_owned(), true),
            })
            .collect()
    }

    fn row(entry: &Entry) -> &Row {
        match entry {
            Entry::Row(r) => r,
            _ => panic!("not a row"),
        }
    }

    /// Spec (`setHistory([text, ...history.filter((entry) => entry !== text)].slice(0, HISTORY_LIMIT))`): the newest message is first, the
    /// same text is kept once (moved to the front), and only 30 are kept.
    #[test]
    fn a_remembered_message_goes_first_once_and_thirty_are_kept() {
        assert_eq!(remember(&texts(&["b", "a"]), "c"), texts(&["c", "b", "a"]));
        assert_eq!(remember(&texts(&["b", "a"]), "a"), texts(&["a", "b"]));
        let old: Vec<String> = (0..30).map(|i| format!("m{i}")).collect();
        let next = remember(&old, "new");
        assert_eq!(next.len(), 30);
        assert_eq!(next[0], "new");
        assert_eq!(next[29], "m28", "the oldest one fell off");
        // A text equal to one inside the kept ones does not push another one off.
        let same = remember(&old, "m10");
        assert_eq!(same.len(), 30);
        assert_eq!(same[0], "m10");
    }

    /// Spec (`firstLine`): the first line only; longer than 80 units is cut to 77 and "…".
    #[test]
    fn a_row_shows_the_first_line_cut_at_eighty() {
        assert_eq!(first_line("Fix the bug\n\nbody"), "Fix the bug");
        assert_eq!(first_line(""), "");
        let eighty = "x".repeat(80);
        assert_eq!(first_line(&eighty), eighty, "80 fit");
        let eighty_one = "x".repeat(81);
        assert_eq!(first_line(&eighty_one), format!("{}…", "x".repeat(77)));
        // The first line decides, not the whole text.
        assert_eq!(
            first_line(&format!("{}\nshort", "y".repeat(100))),
            format!("{}…", "y".repeat(77))
        );
        // The length is counted in UTF-16 units, as `String.length` does: 41 astral letters are 82 units.
        let astral = "𝐀".repeat(41);
        assert_eq!(first_line(&astral).chars().last(), Some('…'));
        assert!(
            first_line("𝐀".repeat(40).as_str()).ends_with('𝐀'),
            "40 are 80 units: kept"
        );
    }

    /// Spec (`buildCommitToolbar`, the "Commit message" menu): without earlier messages one disabled row says so; otherwise a row per
    /// message with its first line, in order, and the whole message as its tooltip.
    #[test]
    fn the_history_menu_lists_the_messages_or_says_there_are_none() {
        let none = history_rows(&[]);
        assert_eq!(labels(&none), vec![("(no earlier messages)".to_owned(), false)]);
        assert_eq!(row(&none[0]).test_id, "no-history");
        let some = history_rows(&texts(&["Second\n\nwhy", "First"]));
        assert_eq!(
            labels(&some),
            vec![("Second".to_owned(), true), ("First".to_owned(), true)]
        );
        assert_eq!(row(&some[0]).test_id, "history-0");
        assert_eq!(row(&some[1]).test_id, "history-1");
        assert_eq!(row(&some[0]).tooltip.as_deref(), Some("Second\n\nwhy"));
        assert_eq!(pick_of(&row(&some[1]).id), Some(Pick::Earlier(1)));
        // The disabled row stands for nothing.
        assert_eq!(pick_of(&row(&none[0]).id), None);
    }

    /// Spec (`buildCommitToolbar`, the "Commit templates" menu): a row per template by name, a rule, "Edit templates…" (also with no
    /// template).
    #[test]
    fn the_templates_menu_lists_the_names_then_a_rule_then_edit() {
        let none = template_rows(&[]);
        assert_eq!(
            labels(&none),
            vec![("---".to_owned(), true), ("Edit templates…".to_owned(), true)]
        );
        let some = template_rows(&[template("Fix", "Fix: "), template("Feature", "Feat: ")]);
        assert_eq!(
            labels(&some),
            vec![
                ("Fix".to_owned(), true),
                ("Feature".to_owned(), true),
                ("---".to_owned(), true),
                ("Edit templates…".to_owned(), true),
            ]
        );
        assert_eq!(row(&some[0]).test_id, "template-Fix");
        assert_eq!(row(&some[3]).test_id, "edit-templates");
        assert_eq!(pick_of(&row(&some[1]).id), Some(Pick::Template(1)));
        assert_eq!(pick_of(&row(&some[3]).id), Some(Pick::EditTemplates));
        assert_eq!(pick_of("something else"), None);
        assert_eq!(pick_of("history-x"), None);
    }

    /// Spec (`usePersistedState`: junk is "nothing stored"): only a list is read, only its text items / well-formed templates count.
    #[test]
    fn what_is_stored_is_read_defensively_and_round_trips() {
        assert_eq!(history_from_pref(None), Vec::<String>::new());
        assert_eq!(history_from_pref(Some(&json!("x"))), Vec::<String>::new());
        assert_eq!(history_from_pref(Some(&json!(["a", 3, "b"]))), texts(&["a", "b"]));
        assert_eq!(templates_from_pref(Some(&json!({"a": 1}))), Vec::new());
        let stored = json!([{"name": "Fix", "text": "Fix: "}, {"name": 1, "text": "x"}, {"name": "No text"}]);
        assert_eq!(templates_from_pref(Some(&stored)), vec![template("Fix", "Fix: ")]);
        let list = vec![template("A", "a\nb"), template("B", "")];
        assert_eq!(templates_from_pref(Some(&templates_to_pref(&list))), list);
        assert_eq!(
            templates_to_pref(&list),
            json!([{"name": "A", "text": "a\nb"}, {"name": "B", "text": ""}])
        );
    }

    /// Spec (`uniqueName`): "Template N" from N = count + 1 upwards until free.
    #[test]
    fn a_new_template_gets_the_first_free_numbered_name() {
        assert_eq!(unique_name(&[]), "Template 1");
        assert_eq!(unique_name(&[template("Fix", "")]), "Template 2");
        assert_eq!(
            unique_name(&[template("Template 2", ""), template("x", "")]),
            "Template 3",
            "2 templates start at 3; \"Template 3\" is free"
        );
        assert_eq!(
            unique_name(&[template("Template 2", ""), template("Template 3", "")]),
            "Template 4"
        );
    }

    /// Spec (`save`: `draft.filter((template) => template.name.trim().length > 0)`): a template without a name is dropped when saved.
    #[test]
    fn saving_drops_the_templates_without_a_name() {
        let draft = vec![
            template("A", "a"),
            template("  ", "b"),
            template("", "c"),
            template(" B ", "d"),
        ];
        assert_eq!(kept(&draft), vec![template("A", "a"), template(" B ", "d")]);
    }
}
