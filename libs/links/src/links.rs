//! Revision links (the original's `ExternalLinksParser`): user-defined regex rules that turn issue ids and the like
//! found in a commit message or branch name into URLs (the "Revision links" settings page). Pure: definitions in,
//! links out.
//!
//! Deviation from `$SRC` (JavaScript `RegExp`): patterns run on Rust's `regex` engine. A pattern it cannot compile
//! (look-around, back-references) is skipped exactly like an invalid JS regex; `\d`, `\w` and `\b` are Unicode-aware
//! here (ASCII in JS) and `.` excludes only `\n` (JS also excludes `\r`, U+2028, U+2029).

use std::collections::HashMap;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Key of the `AppSettings.values` entry holding the JSON-encoded link definitions.
pub const LINK_DEFINITIONS_SETTING_KEY: &str = "links.definitions";

/// Where a rule looks for matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LinkSearchTarget {
    Message,
    LocalBranch,
    RemoteBranch,
}

/// One user-defined rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkDefinition {
    pub name: String,
    pub category: String,
    pub enabled: bool,
    pub search_in: Vec<LinkSearchTarget>,
    /// Regex matched against the searched text; each match yields one link.
    pub search_pattern: String,
    /// Optional second regex applied to a match to extract the token substituted into the URL.
    pub nested_pattern: String,
    /// URL with `{0}` replaced by the (nested) match; `{1}`... by further capture groups.
    pub url_template: String,
}

/// A link found in a message or branch name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevisionLink {
    pub caption: String,
    pub url: String,
}

/// The texts the rules search.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkContext {
    pub message: String,
    pub local_branches: Vec<String>,
    pub remote_branches: Vec<String>,
}

/// Reads one stored element; `None` when it is not a well-formed definition.
fn definition_from_value(value: &Value) -> Option<LinkDefinition> {
    // 1. A definition is an object whose seven fields have the right JSON types
    let object = value.as_object()?;
    let text = |key: &str| object.get(key)?.as_str().map(str::to_owned);
    let name = text("name")?;
    let category = text("category")?;
    let enabled = object.get("enabled")?.as_bool()?;
    let search_pattern = text("searchPattern")?;
    let nested_pattern = text("nestedPattern")?;
    let url_template = text("urlTemplate")?;
    // 2. `searchIn` only has to be an array; entries that are not a known target never match anything, so they are dropped
    let search_in = object
        .get("searchIn")?
        .as_array()?
        .iter()
        .filter_map(|item| match item.as_str() {
            Some("message") => Some(LinkSearchTarget::Message),
            Some("localBranch") => Some(LinkSearchTarget::LocalBranch),
            Some("remoteBranch") => Some(LinkSearchTarget::RemoteBranch),
            _ => None,
        })
        .collect();
    Some(LinkDefinition {
        name,
        category,
        enabled,
        search_in,
        search_pattern,
        nested_pattern,
        url_template,
    })
}

/// Reads the stored definitions; missing, empty, malformed or non-array storage gives an empty list and bad elements
/// are dropped one by one.
pub fn parse_link_definitions(json: Option<&str>) -> Vec<LinkDefinition> {
    // 1. Nothing stored (or an empty string)
    let Some(text) = json.filter(|text| !text.is_empty()) else {
        return Vec::new();
    };
    // 2. Not JSON, or not an array: start fresh rather than crash
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    // 3. Keep the well-formed elements in order
    items.iter().filter_map(definition_from_value).collect()
}

/// Compiles `pattern`; an invalid or unsupported pattern is `None`, never an error.
fn compile(pattern: &str) -> Option<Regex> {
    Regex::new(pattern).ok()
}

/// Every match of `pattern` in `text` the way JavaScript's `matchAll` yields them: after a non-empty match the next
/// search starts at its end and may match emptily right there (Rust's own iterator skips that empty match), and after an
/// empty match the search moves on by one character.
fn all_matches<'t>(pattern: &Regex, text: &'t str) -> Vec<regex::Captures<'t>> {
    let mut found = Vec::new();
    let mut position = 0;
    // 1. `captures_at` keeps the text before `position` as context, so `^`, `$` and `\b` still see the real neighbours
    while position <= text.len() {
        let Some(captures) = pattern.captures_at(text, position) else {
            break;
        };
        let Some(whole) = captures.get(0) else {
            break;
        };
        // 2. Continue from the end of a non-empty match, or one character further after an empty one
        position = if whole.end() > whole.start() {
            whole.end()
        } else {
            text[whole.end()..]
                .chars()
                .next()
                .map_or(text.len() + 1, |c| whole.end() + c.len_utf8())
        };
        found.push(captures);
    }
    found
}

/// The texts `definition` looks at, in `$SRC`'s order: message, then local branches, then remote branches.
fn texts_to_search<'a>(definition: &LinkDefinition, context: &'a LinkContext) -> Vec<&'a str> {
    let mut texts: Vec<&str> = Vec::new();
    if definition.search_in.contains(&LinkSearchTarget::Message) {
        texts.push(&context.message);
    }
    if definition.search_in.contains(&LinkSearchTarget::LocalBranch) {
        texts.extend(context.local_branches.iter().map(String::as_str));
    }
    if definition.search_in.contains(&LinkSearchTarget::RemoteBranch) {
        texts.extend(context.remote_branches.iter().map(String::as_str));
    }
    texts
}

/// Replaces every `{<digits>}` in `template`: `{0}` with `token`, `{n}` with capture group n of the match ("" if absent).
fn expand_template(template: &str, token: &str, captures: &regex::Captures<'_>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        // 1. Copy everything before the brace
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        // 2. A placeholder is ASCII digits (at least one) closed by a brace
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && after.as_bytes().get(digits) == Some(&b'}') {
            let index = &after[..digits];
            // 3. Exactly "0" is the token; "00" and friends are group numbers (0 = the whole match), like `Number("00")`
            if index == "0" {
                out.push_str(token);
            } else if let Some(group) = index
                .parse::<usize>()
                .ok()
                .and_then(|number| captures.get(number))
            {
                out.push_str(group.as_str());
            }
            rest = &after[digits + 1..];
        } else {
            // 4. Not a placeholder: keep the brace and go on after it
            out.push('{');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// Returns the links `definitions` find in `context`, without duplicates (same URL: first position, last caption).
/// An invalid regex is skipped, never an error.
pub fn find_revision_links(definitions: &[LinkDefinition], context: &LinkContext) -> Vec<RevisionLink> {
    let mut found: Vec<RevisionLink> = Vec::new();
    let mut position_of_url: HashMap<String, usize> = HashMap::new();
    for definition in definitions {
        // 1. Disabled rules and rules missing a pattern or a template do nothing
        if !definition.enabled || definition.search_pattern.is_empty() || definition.url_template.is_empty() {
            continue;
        }
        // 2. A search pattern that does not compile skips the whole rule; a bad nested pattern is treated as absent
        let Some(search) = compile(&definition.search_pattern) else {
            continue;
        };
        let nested = if definition.nested_pattern.is_empty() {
            None
        } else {
            compile(&definition.nested_pattern)
        };
        for text in texts_to_search(definition, context) {
            for captures in all_matches(&search, text) {
                // 3. The caption is the whole match; the token is the nested pattern's match inside it, when there is one
                let captured = captures.get(0).map_or("", |whole| whole.as_str());
                let token = nested
                    .as_ref()
                    .and_then(|pattern| pattern.find(captured))
                    .map_or(captured, |inner| inner.as_str());
                let link = RevisionLink {
                    caption: captured.to_owned(),
                    url: expand_template(&definition.url_template, token, &captures),
                };
                // 4. A repeated URL keeps its first place but takes the newest caption (a JS `Map.set` on an existing key)
                match position_of_url.get(&link.url) {
                    Some(&index) => found[index] = link,
                    None => {
                        position_of_url.insert(link.url.clone(), found.len());
                        found.push(link);
                    }
                }
            }
        }
    }
    found
}

/// Starter definitions for the "Add" menu of the settings page (GitHub / Jira style trackers).
pub fn link_templates() -> Vec<LinkDefinition> {
    vec![
        LinkDefinition {
            name: "GitHub issue".into(),
            category: "GitHub".into(),
            enabled: true,
            search_in: vec![LinkSearchTarget::Message],
            search_pattern: "#\\d+".into(),
            nested_pattern: "\\d+".into(),
            url_template: "https://github.com/OWNER/REPO/issues/{0}".into(),
        },
        LinkDefinition {
            name: "Jira issue".into(),
            category: "Jira".into(),
            enabled: true,
            search_in: vec![LinkSearchTarget::Message, LinkSearchTarget::LocalBranch],
            search_pattern: "[A-Z][A-Z0-9]+-\\d+".into(),
            nested_pattern: String::new(),
            url_template: "https://YOURCOMPANY.atlassian.net/browse/{0}".into(),
        },
    ]
}
