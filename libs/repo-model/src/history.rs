//! Recent/favourite repositories. Pure data and functions; persistence through the key-value store is the caller's job.

use serde_json::{Map, Number, Value};

/// One remembered repository.
#[derive(Debug, Clone, PartialEq)]
pub struct RepoHistoryEntry {
    pub path: String,
    pub is_favorite: bool,
    /// Milliseconds since the epoch, kept exactly as stored (a JSON number).
    pub last_opened_at: Number,
    /// A user-defined dashboard group ("Work", "OSS"); `None` = ungrouped.
    pub category: Option<String>,
    /// Keys this version does not know (a newer format). `$SRC` keeps them while an entry is only filtered or has
    /// its favourite flag changed, and drops them when the entry is rebuilt (opened again, category changed).
    pub extra: Map<String, Value>,
}

/// An entry with the given three required fields and nothing else.
fn bare_entry(path: String, is_favorite: bool, last_opened_at: Number) -> RepoHistoryEntry {
    RepoHistoryEntry {
        path,
        is_favorite,
        last_opened_at,
        category: None,
        extra: Map::new(),
    }
}

/// Reads one stored element; `None` when it is not a well-formed entry.
fn entry_from_value(value: &Value) -> Option<RepoHistoryEntry> {
    // 1. An entry is a JSON object
    let object = value.as_object()?;
    // 2. `path` must be a string, `isFavorite` a boolean, `lastOpenedAt` a number
    let path = object.get("path")?.as_str()?.to_owned();
    let is_favorite = object.get("isFavorite")?.as_bool()?;
    let Value::Number(last_opened_at) = object.get("lastOpenedAt")? else {
        return None;
    };
    // 3. `category` may be absent or a string; `null` or any other type makes the entry invalid
    let category = match object.get("category") {
        None => None,
        Some(Value::String(text)) => Some(text.clone()),
        Some(_) => return None,
    };
    // 4. Anything else is carried along untouched
    let extra = object
        .iter()
        .filter(|(key, _)| !matches!(key.as_str(), "path" | "isFavorite" | "lastOpenedAt" | "category"))
        .map(|(key, item)| (key.clone(), item.clone()))
        .collect();
    Some(RepoHistoryEntry {
        path,
        is_favorite,
        last_opened_at: last_opened_at.clone(),
        category,
        extra,
    })
}

/// Reads the stored history. Missing, malformed or non-array storage gives an empty list; malformed elements are dropped.
pub fn decode_repo_history(json: Option<&str>) -> Vec<RepoHistoryEntry> {
    // 1. Nothing stored yet
    let Some(text) = json else {
        return Vec::new();
    };
    // 2. A hand-edited file or a future format must start fresh rather than crash
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    // 3. Keep only the well-formed elements, in order
    items.iter().filter_map(entry_from_value).collect()
}

/// JSON text of one value (strings escaped like `JSON.stringify`); plain values always serialise.
fn json_text(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".to_owned())
}

/// The stored form of `entries` (`JSON.stringify` of the list). Keys are written in `$SRC`'s order (path, isFavorite,
/// lastOpenedAt, category) by hand because the default JSON map sorts keys; unknown keys follow, sorted.
pub fn encode_repo_history(entries: &[RepoHistoryEntry]) -> String {
    let rendered: Vec<String> = entries
        .iter()
        .map(|entry| {
            // 1. Required fields first, in order
            let mut fields = vec![
                format!("\"path\":{}", json_text(&Value::String(entry.path.clone()))),
                format!("\"isFavorite\":{}", entry.is_favorite),
                format!("\"lastOpenedAt\":{}", entry.last_opened_at),
            ];
            // 2. The optional category only when present
            if let Some(category) = &entry.category {
                fields.push(format!(
                    "\"category\":{}",
                    json_text(&Value::String(category.clone()))
                ));
            }
            // 3. Unknown keys are written back unchanged
            for (key, item) in &entry.extra {
                fields.push(format!(
                    "{}:{}",
                    json_text(&Value::String(key.clone())),
                    json_text(item)
                ));
            }
            format!("{{{}}}", fields.join(","))
        })
        .collect();
    format!("[{}]", rendered.join(","))
}

/// Adds `path` to the front (most recent), or moves it there and refreshes its timestamp if already present.
pub fn record_repo_opened(entries: &[RepoHistoryEntry], path: &str, now: Number) -> Vec<RepoHistoryEntry> {
    // 1. The first existing entry decides whether the favourite flag carries over
    let was_favorite = entries
        .iter()
        .find(|entry| entry.path == path)
        .is_some_and(|entry| entry.is_favorite);
    // 2. A fresh entry (category and unknown keys are not carried over, like `$SRC`)
    let mut result = vec![bare_entry(path.to_owned(), was_favorite, now)];
    // 3. Every other entry follows in its old order; every older copy of `path` is removed
    result.extend(entries.iter().filter(|entry| entry.path != path).cloned());
    result
}

/// `entries` without `path`.
pub fn remove_repo_from_history(entries: &[RepoHistoryEntry], path: &str) -> Vec<RepoHistoryEntry> {
    entries
        .iter()
        .filter(|entry| entry.path != path)
        .cloned()
        .collect()
}

/// Copy of `entry` with no category and no unknown keys (`$SRC` rebuilds the object from its three required fields).
fn without_category(entry: &RepoHistoryEntry) -> RepoHistoryEntry {
    bare_entry(
        entry.path.clone(),
        entry.is_favorite,
        entry.last_opened_at.clone(),
    )
}

/// Puts `path` in `category` (or, with `None` or an empty text, back to ungrouped).
pub fn set_repo_category(
    entries: &[RepoHistoryEntry],
    path: &str,
    category: Option<&str>,
) -> Vec<RepoHistoryEntry> {
    entries
        .iter()
        .map(|entry| {
            // 1. Other entries stay exactly as they are
            if entry.path != path {
                return entry.clone();
            }
            // 2. The target is rebuilt, then gets the category unless it is absent or empty
            let mut rebuilt = without_category(entry);
            rebuilt.category = category.filter(|text| !text.is_empty()).map(str::to_owned);
            rebuilt
        })
        .collect()
}

/// Renames a category; entries in it move to `to`. Renaming to an empty name ungroups them.
pub fn rename_repo_category(entries: &[RepoHistoryEntry], from: &str, to: &str) -> Vec<RepoHistoryEntry> {
    entries
        .iter()
        .map(|entry| {
            // 1. Only entries in `from` change
            if entry.category.as_deref() != Some(from) {
                return entry.clone();
            }
            // 2. Rebuilt with the new category, or with none when `to` is empty
            let mut rebuilt = without_category(entry);
            rebuilt.category = (!to.is_empty()).then(|| to.to_owned());
            rebuilt
        })
        .collect()
}

/// Sets the favourite flag of `path`; everything else about every entry stays.
pub fn set_repo_favorite(
    entries: &[RepoHistoryEntry],
    path: &str,
    is_favorite: bool,
) -> Vec<RepoHistoryEntry> {
    entries
        .iter()
        .map(|entry| {
            let mut copy = entry.clone();
            if entry.path == path {
                copy.is_favorite = is_favorite;
            }
            copy
        })
        .collect()
}

/// Favourites first (most recently opened first within each group), then the others, capped at `limit`.
pub fn get_recent_repos(entries: &[RepoHistoryEntry], limit: usize) -> Vec<RepoHistoryEntry> {
    let mut sorted: Vec<RepoHistoryEntry> = entries.to_vec();
    // 1. Stable sort (like JS `Array.prototype.sort`): equal timestamps keep their stored order
    sorted.sort_by(|a, b| {
        // 2. A favourite always precedes a non-favourite
        if a.is_favorite != b.is_favorite {
            return if a.is_favorite {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Greater
            };
        }
        // 3. Within a group the larger timestamp comes first (`b - a`; JSON numbers are never NaN)
        let difference = b.last_opened_at.as_f64().unwrap_or(0.0) - a.last_opened_at.as_f64().unwrap_or(0.0);
        difference.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    // 4. Cap the list
    sorted.truncate(limit);
    sorted
}
