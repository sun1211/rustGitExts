//! Import of the original's `GitExtensions.settings` (the `$ORIG` per-user settings file). New code derived from
//! `$ORIG` `GitExtSettingsCache.cs` (the file is a `<dictionary>` of `<item><key><string/></key><value><string/></value>`
//! written by `XmlSerializableDictionary<string,string>`) and `AppSettings.cs` (the key names and their meaning).
//!
//! Input is hostile (ARCHITECTURE P8): the text is size-limited, nesting is bounded, entities are never expanded
//! beyond the five predefined ones and character references, and a malformed file is an error, never a panic.

use crate::schema::AppSettings;
use quick_xml::events::Event;
use quick_xml::Reader;
use serde_json::Value;

/// A settings file larger than this is refused (the real file is a few KB).
pub const MAX_ORIGINAL_SETTINGS_BYTES: usize = 8 * 1024 * 1024;

/// The deepest element nesting accepted (`dictionary > item > key > string` is 4).
const MAX_DEPTH: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    /// Larger than [`MAX_ORIGINAL_SETTINGS_BYTES`].
    TooLarge,
    /// Not UTF-8 (the original always writes UTF-8, with or without a byte-order mark).
    NotUtf8,
    /// Not well-formed XML, with the reader's message.
    Xml(String),
    /// Well-formed XML whose root is not `<dictionary>`.
    NotASettingsFile,
    /// Nested deeper than any settings file is.
    TooDeep,
}

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImportError::TooLarge => write!(f, "the settings file is too large"),
            ImportError::NotUtf8 => write!(f, "the settings file is not UTF-8"),
            ImportError::Xml(why) => write!(f, "the settings file is not valid XML: {why}"),
            ImportError::NotASettingsFile => write!(f, "the file is not a GitExtensions settings file"),
            ImportError::TooDeep => write!(f, "the settings file is nested too deeply"),
        }
    }
}

impl std::error::Error for ImportError {}

/// What a file's entry is being read into.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    Key,
    Value,
}

/// Reads the `<dictionary>` into its `(key, value)` pairs, in file order. A value that is itself XML text (like
/// `RevisionLinkDefs`) is returned as the plain string it encodes. An `<item>` missing its key or value is skipped.
pub fn parse_original_settings(bytes: &[u8]) -> Result<Vec<(String, String)>, ImportError> {
    // 1. Size and encoding first: nothing is parsed from an oversized or non-UTF-8 input.
    if bytes.len() > MAX_ORIGINAL_SETTINGS_BYTES {
        return Err(ImportError::TooLarge);
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).map_err(|_| ImportError::NotUtf8)?;

    let mut reader = Reader::from_str(text);
    let mut path: Vec<String> = Vec::new();
    let mut entries: Vec<(String, String)> = Vec::new();
    let mut key: Option<String> = None;
    let mut value: Option<String> = None;
    // The text of the `<string>` being read, and which slot of the item it belongs to.
    let mut current_text = String::new();
    let mut saw_root = false;

    loop {
        let event = reader.read_event().map_err(|e| ImportError::Xml(e.to_string()))?;
        match event {
            Event::Start(start) => {
                let name = start.name().as_ref().to_string();
                // 2. The root must be `<dictionary>`.
                if path.is_empty() {
                    if name != "dictionary" {
                        return Err(ImportError::NotASettingsFile);
                    }
                    saw_root = true;
                }
                path.push(name);
                if path.len() > MAX_DEPTH {
                    return Err(ImportError::TooDeep);
                }
                // 3. A new item starts empty; a new string starts empty.
                match path_tail(&path)[..] {
                    ["dictionary", "item"] => {
                        key = None;
                        value = None;
                    }
                    [.., "string"] => current_text.clear(),
                    _ => {}
                }
            }
            Event::Empty(start) => {
                let name = start.name().as_ref().to_string();
                if path.is_empty() {
                    // A self-closing root is an empty dictionary when it is `<dictionary/>`.
                    if name != "dictionary" {
                        return Err(ImportError::NotASettingsFile);
                    }
                    saw_root = true;
                } else if name == "string" {
                    // `<string />` is the empty string.
                    store_string(&path, String::new(), &mut key, &mut value);
                }
            }
            Event::Text(text) => {
                // 4. Character data only counts inside a `<string>`.
                if path.last().is_some_and(|n| n == "string") {
                    current_text.push_str(&text.xml10_content());
                }
            }
            Event::CData(data) => {
                if path.last().is_some_and(|n| n == "string") {
                    current_text.push_str(&data.xml10_content());
                }
            }
            Event::GeneralRef(reference) => {
                // 5. `&lt;` `&amp;` `&quot;` `&apos;` `&gt;` and `&#NN;` / `&#xNN;` only; any other name is an error.
                if path.last().is_some_and(|n| n == "string") {
                    let name: &str = reference.as_ref();
                    match resolve_reference(name) {
                        Some(ch) => current_text.push(ch),
                        None => return Err(ImportError::Xml(format!("unknown entity &{name};"))),
                    }
                }
            }
            Event::End(_) => {
                let closed = path.pop().unwrap_or_default();
                if closed == "string" {
                    store_string(&path, std::mem::take(&mut current_text), &mut key, &mut value);
                } else if closed == "item" && path.len() == 1 {
                    if let (Some(k), Some(v)) = (key.take(), value.take()) {
                        entries.push((k, v));
                    }
                }
            }
            Event::Eof => {
                // 6. An element still open at the end means the file was cut off.
                if !path.is_empty() {
                    return Err(ImportError::Xml("unexpected end of file".to_string()));
                }
                break;
            }
            // Declarations, comments, processing instructions and a DOCTYPE carry no settings.
            Event::Decl(_) | Event::Comment(_) | Event::PI(_) | Event::DocType(_) => {}
        }
    }
    if !saw_root {
        return Err(ImportError::NotASettingsFile);
    }
    Ok(entries)
}

/// The last two names of the open-element path.
fn path_tail(path: &[String]) -> Vec<&str> {
    let start = path.len().saturating_sub(2);
    path[start..].iter().map(String::as_str).collect()
}

/// Puts a finished `<string>` into the key or value slot named by its parent (`key` / `value` under an `item`).
fn store_string(path: &[String], text: String, key: &mut Option<String>, value: &mut Option<String>) {
    let slot = match path {
        [dictionary, item, slot] if dictionary == "dictionary" && item == "item" => match slot.as_str() {
            "key" => Some(Slot::Key),
            "value" => Some(Slot::Value),
            _ => None,
        },
        _ => None,
    };
    match slot {
        Some(Slot::Key) => *key = Some(text),
        Some(Slot::Value) => *value = Some(text),
        None => {}
    }
}

/// The character a general reference stands for: a predefined entity or a numeric character reference.
fn resolve_reference(name: &str) -> Option<char> {
    match name {
        "lt" => Some('<'),
        "gt" => Some('>'),
        "amp" => Some('&'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            let digits = name.strip_prefix('#')?;
            let code = match digits.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => digits.parse::<u32>().ok()?,
            };
            char::from_u32(code)
        }
    }
}

/// What an import did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportReport {
    /// Registry keys that received a value from the file, in the order of [`MAPPINGS`].
    pub imported: Vec<String>,
    /// File entries with no registry counterpart (build server, dictionary, links, ...), kept by the caller if wanted.
    pub unmapped: Vec<String>,
}

/// Where a boolean of the original lands: its key in the file, the registry key, and whether it is stored inverted.
struct Mapping {
    original_key: &'static str,
    registry_key: &'static str,
    inverted: bool,
}

/// The original's booleans that have a registry counterpart (names from `$ORIG` `AppSettings.cs`).
const MAPPINGS: &[Mapping] = &[
    Mapping {
        original_key: "StartWithRecentWorkingDir",
        registry_key: "general.startWithRecent",
        inverted: false,
    },
    Mapping {
        original_key: "RevisionGraphDrawAlternateBackColor",
        registry_key: "colors.alternateBackground",
        inverted: false,
    },
    Mapping {
        original_key: "revisiongraphdrawnonrelativesgray",
        registry_key: "colors.nonRelativesGray",
        inverted: false,
    },
    Mapping {
        original_key: "revisiongraphdrawnonrelativestextgray",
        registry_key: "colors.nonRelativesTextGray",
        inverted: false,
    },
    Mapping {
        original_key: "highlightauthoredrevisions",
        registry_key: "colors.highlightAuthored",
        inverted: false,
    },
    Mapping {
        original_key: "FillRefLabels",
        registry_key: "colors.fillRefLabels",
        inverted: false,
    },
    Mapping {
        original_key: "CheckForUpdates",
        registry_key: "advanced.checkForUpdates",
        inverted: false,
    },
    Mapping {
        original_key: "CheckForReleaseCandidates",
        registry_key: "advanced.checkForRc",
        inverted: false,
    },
    // The typed confirmation fields: the original stores "don't confirm" (inverted), except the stash drop, which it
    // stores as "show the confirmation" under a historic name.
    Mapping {
        original_key: "DontConfirmAmend",
        registry_key: "confirmations.amend",
        inverted: true,
    },
    Mapping {
        original_key: "DontConfirmDeleteUnmergedBranch",
        registry_key: "confirmations.deleteUnmergedBranch",
        inverted: true,
    },
    Mapping {
        original_key: "stashconfirmdropshow",
        registry_key: "confirmations.dropStash",
        inverted: false,
    },
];

/// A boolean as `bool.TryParse` reads it (case-insensitive, surrounding white space allowed); anything else is `None`.
fn parse_bool(text: &str) -> Option<bool> {
    let trimmed = text.trim();
    if trimmed.eq_ignore_ascii_case("true") {
        Some(true)
    } else if trimmed.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

/// Applies the entries of an original settings file onto `base` (the settings the user already has): every mapped
/// boolean the file holds overrides the matching setting; a value that is not a boolean is left alone. Everything else
/// in the file is reported as unmapped.
pub fn import_original_settings(
    entries: &[(String, String)],
    base: &AppSettings,
) -> (AppSettings, ImportReport) {
    let mut settings = base.clone();
    let mut report = ImportReport::default();
    for mapping in MAPPINGS {
        // 1. The last occurrence wins (a dictionary holds one value per key).
        let found = entries.iter().rev().find(|(k, _)| k == mapping.original_key);
        let Some(parsed) = found.and_then(|(_, v)| parse_bool(v)) else {
            continue;
        };
        let value = parsed != mapping.inverted;
        // 2. Typed fields are set on their struct, everything else lands in the `values` map by registry key.
        match mapping.registry_key {
            "confirmations.amend" => settings.confirmations.amend = value,
            "confirmations.deleteUnmergedBranch" => settings.confirmations.delete_unmerged_branch = value,
            "confirmations.dropStash" => settings.confirmations.drop_stash = value,
            key => {
                settings.values.insert(key.to_string(), Value::Bool(value));
            }
        }
        report.imported.push(mapping.registry_key.to_string());
    }
    report.unmapped = entries
        .iter()
        .filter(|(k, _)| !MAPPINGS.iter().any(|m| m.original_key == k))
        .map(|(k, _)| k.clone())
        .collect();
    (settings, report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::default_app_settings;

    fn item(key: &str, value: &str) -> String {
        format!("<item><key><string>{key}</string></key><value><string>{value}</string></value></item>")
    }

    fn dictionary(items: &[String]) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?><dictionary>{}</dictionary>",
            items.concat()
        )
    }

    #[test]
    fn settings_import_parses_items_in_file_order_with_entities_decoded() {
        let xml = dictionary(&[
            item("A", "1"),
            item("B", "x &lt;y&gt; &amp; &quot;z&quot; &#65;&#x42;"),
        ]);
        let entries = parse_original_settings(xml.as_bytes()).unwrap_or_default();
        assert_eq!(
            entries,
            vec![
                ("A".to_string(), "1".to_string()),
                ("B".to_string(), "x <y> & \"z\" AB".to_string())
            ]
        );
    }

    #[test]
    fn settings_import_accepts_a_byte_order_mark_and_empty_strings() {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend(
            dictionary(&[
                item("E", ""),
                "<item><key><string>F</string></key><value><string /></value></item>".to_string(),
            ])
            .bytes(),
        );
        let entries = parse_original_settings(&bytes).unwrap_or_default();
        assert_eq!(
            entries,
            vec![("E".to_string(), String::new()), ("F".to_string(), String::new())]
        );
    }

    #[test]
    fn settings_import_rejects_hostile_or_broken_input_without_panicking() {
        assert_eq!(
            parse_original_settings(&vec![b'a'; MAX_ORIGINAL_SETTINGS_BYTES + 1]),
            Err(ImportError::TooLarge)
        );
        assert_eq!(
            parse_original_settings(&[0xFF, 0xFE, b'<']),
            Err(ImportError::NotUtf8)
        );
        assert_eq!(
            parse_original_settings(b"<other/>"),
            Err(ImportError::NotASettingsFile)
        );
        assert_eq!(parse_original_settings(b""), Err(ImportError::NotASettingsFile));
        assert!(matches!(
            parse_original_settings(b"<dictionary><item>"),
            Err(ImportError::Xml(_))
        ));
        assert!(matches!(
            parse_original_settings(b"<dictionary></item></dictionary>"),
            Err(ImportError::Xml(_))
        ));
        // An entity the file defines itself is not expanded (no "billion laughs").
        let bomb = "<!DOCTYPE d [<!ENTITY a \"aaaa\">]><dictionary><item><key><string>&a;</string></key><value><string>v</string></value></item></dictionary>";
        assert!(matches!(
            parse_original_settings(bomb.as_bytes()),
            Err(ImportError::Xml(_))
        ));
        let deep = format!(
            "<dictionary>{}{}</dictionary>",
            "<a>".repeat(40),
            "</a>".repeat(40)
        );
        assert_eq!(
            parse_original_settings(deep.as_bytes()),
            Err(ImportError::TooDeep)
        );
    }

    #[test]
    fn settings_import_skips_an_item_without_a_key_or_a_value() {
        let xml = "<dictionary><item><key><string>OnlyKey</string></key></item><item><value><string>v</string></value></item></dictionary>";
        assert_eq!(parse_original_settings(xml.as_bytes()), Ok(Vec::new()));
        assert_eq!(parse_original_settings(b"<dictionary/>"), Ok(Vec::new()));
    }

    #[test]
    fn settings_import_maps_booleans_including_the_inverted_confirmations() {
        let entries = vec![
            ("StartWithRecentWorkingDir".to_string(), "True".to_string()),
            ("CheckForUpdates".to_string(), "false".to_string()),
            ("DontConfirmAmend".to_string(), "true".to_string()),
            ("DontConfirmDeleteUnmergedBranch".to_string(), "false".to_string()),
            ("stashconfirmdropshow".to_string(), "false".to_string()),
            ("FillRefLabels".to_string(), "maybe".to_string()),
            ("BuildServer.Type".to_string(), "GitHub Actions".to_string()),
        ];
        let (settings, report) = import_original_settings(&entries, &default_app_settings());
        assert_eq!(
            settings.values.get("general.startWithRecent"),
            Some(&Value::Bool(true))
        );
        assert_eq!(
            settings.values.get("advanced.checkForUpdates"),
            Some(&Value::Bool(false))
        );
        // "don't confirm amend = true" means the amend confirmation is off.
        assert!(!settings.confirmations.amend);
        assert!(settings.confirmations.delete_unmerged_branch);
        assert!(!settings.confirmations.drop_stash);
        // A value that is not a boolean leaves the setting alone.
        assert_eq!(settings.values.get("colors.fillRefLabels"), None);
        // FillRefLabels has a registry counterpart (its value was not a boolean), so it is not "unmapped".
        assert_eq!(report.unmapped, vec!["BuildServer.Type".to_string()]);
        assert_eq!(report.imported.len(), 5);
    }

    // Done-when: the real `$ORIG` file (docs/researchs/.../GitExtensions.settings) imports; its link definitions stay
    // a plain XML string for the `links` library.
    #[test]
    fn settings_import_reads_the_real_original_file() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/researchs/gitextension_origin_windows/GitExtensions.settings"
        );
        let bytes = std::fs::read(path).expect("the $ORIG settings file is in the repo");
        let entries = parse_original_settings(&bytes).expect("it parses");
        let keys: Vec<&str> = entries.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            [
                "BuildServer.EnableIntegration",
                "BuildServer.Type",
                "dictionary",
                "RevisionLinkDefs"
            ]
        );
        assert_eq!(entries[0].1, "true");
        assert_eq!(entries[1].1, "GitHub Actions");
        let links = &entries[3].1;
        assert!(links.starts_with("<?xml version=\"1.0\" encoding=\"utf-16\"?>"));
        assert!(links.contains("<Name>GitHub - PR</Name>"));
        // `&amp;lt;` in the file is `&lt;` in the value (one level of decoding).
        assert!(links.contains("(?&lt;!pull request |pr[ _]?)"));
        let (settings, report) = import_original_settings(&entries, &default_app_settings());
        assert_eq!(settings, default_app_settings());
        assert_eq!(report.unmapped.len(), 4);
    }
}
