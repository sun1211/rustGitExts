//! Translation lookup over catalogue data. Ported: `$SRC` `packages/i18n/src/index.ts` (merge, locale choice,
//! `{{name}}` placeholders); the English catalogues are the `$SRC` JSON files, unchanged (`assets/i18n/en/*.json`), so
//! every key of the original exists here with the same text.
//!
//! Note: the kernel's own message formatter (`gx-kernel` `I18n::format`) uses `{name}`; the UI catalogue keeps the
//! original's `{{name}}` form because the texts are shared with `$SRC`.

use std::collections::BTreeMap;

/// Default locale.
pub const DEFAULT_LOCALE: &str = "en";

/// Translation key -> translated text.
pub type Catalog = BTreeMap<String, String>;

/// The English catalogue files embedded in the binary: (feature name, JSON text).
pub const EN_CATALOG_FILES: [(&str, &str); 2] = [
    ("common", include_str!("../../../assets/i18n/en/common.json")),
    ("browse", include_str!("../../../assets/i18n/en/browse.json")),
];

/// Reads one catalogue file; `None` when it is not a JSON object of strings.
pub fn parse_catalog(json: &str) -> Option<Catalog> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    value
        .as_object()?
        .iter()
        .map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned())))
        .collect()
}

/// Combines catalogues left to right; later catalogues win on key collisions.
pub fn merge_catalogs(catalogs: &[Catalog]) -> Catalog {
    let mut merged = Catalog::new();
    for catalog in catalogs {
        merged.extend(catalog.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    merged
}

/// The merged English catalogue.
pub fn english() -> Catalog {
    let parsed: Vec<Catalog> = EN_CATALOG_FILES
        .iter()
        .filter_map(|(_, json)| parse_catalog(json))
        .collect();
    merge_catalogs(&parsed)
}

/// The best available locale for `preferred` (most preferred first): an exact match, else the bare language
/// (`en-GB` -> `en`), else `fallback`.
pub fn resolve_locale<'a>(preferred: &[&str], available: &'a [&'a str], fallback: &'a str) -> &'a str {
    for candidate in preferred {
        let lower = candidate.to_lowercase();
        // 1. Exact (case-insensitive) match.
        if let Some(found) = available.iter().find(|a| a.to_lowercase() == lower) {
            return found;
        }
        // 2. The bare language subtag.
        let bare = lower.split('-').next().unwrap_or_default();
        if let Some(found) = available.iter().find(|a| a.to_lowercase() == bare) {
            return found;
        }
    }
    fallback
}

/// Looks `key` up in `catalog`, then `fallback`, then returns the key itself (a missing translation never crashes the
/// UI); `{{name}}` is replaced from `params`, an unknown name stays as written.
pub fn translate(catalog: &Catalog, fallback: &Catalog, key: &str, params: &[(&str, &str)]) -> String {
    let template = catalog
        .get(key)
        .or_else(|| fallback.get(key))
        .map_or(key, String::as_str);
    interpolate(template, params)
}

/// Replaces `{{word}}` placeholders (word = letters, digits, `_`).
fn interpolate(template: &str, params: &[(&str, &str)]) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        // A placeholder is `{{` word `}}`; anything else is plain text.
        let name_len = after
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        if name_len > 0 && after[name_len..].starts_with("}}") {
            let name = &after[..name_len];
            match params.iter().find(|(n, _)| *n == name) {
                Some((_, value)) => out.push_str(value),
                None => out.push_str(&rest[start..start + 2 + name_len + 2]),
            }
            rest = &after[name_len + 2..];
        } else {
            out.push_str("{{");
            rest = after;
        }
    }
    out.push_str(rest);
    out
}
