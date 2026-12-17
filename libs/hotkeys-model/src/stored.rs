//! The stored user overrides of the keymap (`hotkeys.json` holds them under the key `gitext.hotkeys`, as a JSON array
//! of definitions). Ported: $SRC `services/hotkey-service.ts` (`decodeStored`, and the constructor's filter that drops
//! entries equal to the shipped Windows/Linux defaults).
//!
//! Deviation from `$SRC`, which casts whatever the array holds: here an entry whose scope or command this version does
//! not know is kept aside (so rewriting the file does not lose it) and never used for resolution.

use crate::commands::{HotkeyCommand, HotkeyScope};
use crate::keymap::{default_hotkeys, HotkeyBinding, HotkeyDefinition};
use serde_json::{Map, Value};

/// The decoded overrides: the definitions this version understands and the raw entries it does not.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StoredHotkeys {
    pub known: Vec<HotkeyDefinition>,
    /// Entries with an unknown scope or command, or a malformed binding, exactly as stored.
    pub unknown: Vec<Value>,
}

/// A JSON boolean field, `false` when absent or not a boolean.
fn flag(object: &Map<String, Value>, key: &str) -> bool {
    object.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn decode_entry(entry: &Value) -> Option<HotkeyDefinition> {
    let object = entry.as_object()?;
    let scope = HotkeyScope::parse(object.get("scope")?.as_str()?)?;
    let command = HotkeyCommand::parse(object.get("command")?.as_str()?)?;
    let binding = object.get("binding")?.as_object()?;
    // The key is required and must be text; the modifier flags default to off.
    let key = binding.get("key")?.as_str()?.to_string();
    Some(HotkeyDefinition {
        scope,
        command,
        binding: HotkeyBinding {
            key,
            mod_key: flag(binding, "mod"),
            shift: flag(binding, "shift"),
            alt: flag(binding, "alt"),
            allow_in_text_fields: flag(binding, "allowInTextFields"),
        },
    })
}

/// Decodes the stored text; missing, not JSON, or not an array all mean "no overrides" (as `$SRC`).
pub fn decode_stored_hotkeys(json: Option<&str>) -> StoredHotkeys {
    let Some(text) = json else {
        return StoredHotkeys::default();
    };
    let Ok(Value::Array(entries)) = serde_json::from_str::<Value>(text) else {
        return StoredHotkeys::default();
    };
    let mut stored = StoredHotkeys::default();
    for entry in entries {
        match decode_entry(&entry) {
            Some(def) => stored.known.push(def),
            None => stored.unknown.push(entry),
        }
    }
    stored
}

fn encode_definition(def: &HotkeyDefinition) -> Value {
    let mut binding = Map::new();
    binding.insert("key".into(), Value::from(def.binding.key.as_str()));
    // Flags are written only when on (the absent form `$SRC` writes).
    for (name, on) in [
        ("mod", def.binding.mod_key),
        ("shift", def.binding.shift),
        ("alt", def.binding.alt),
        ("allowInTextFields", def.binding.allow_in_text_fields),
    ] {
        if on {
            binding.insert(name.into(), Value::Bool(true));
        }
    }
    let mut object = Map::new();
    object.insert("scope".into(), Value::from(def.scope.as_str()));
    object.insert("command".into(), Value::from(def.command.as_str()));
    object.insert("binding".into(), Value::Object(binding));
    Value::Object(object)
}

/// The text to store: the known overrides, then the entries this version did not understand.
pub fn encode_stored_hotkeys(stored: &StoredHotkeys) -> String {
    let mut all: Vec<Value> = stored.known.iter().map(encode_definition).collect();
    all.extend(stored.unknown.iter().cloned());
    Value::Array(all).to_string()
}

/// Older builds persisted the whole keymap; keeps only the entries that differ from the shipped Windows/Linux defaults,
/// so they still count as the user's own choices.
pub fn drop_default_entries(known: &[HotkeyDefinition]) -> Vec<HotkeyDefinition> {
    known
        .iter()
        .filter(|def| {
            !default_hotkeys().iter().any(|d| {
                d.scope == def.scope
                    && d.command == def.command
                    && d.binding.key == def.binding.key
                    && d.binding.mod_key == def.binding.mod_key
                    && d.binding.shift == def.binding.shift
                    && d.binding.alt == def.binding.alt
            })
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Edge (P2-04): an unknown command id in hotkeys.json is kept aside, never resolved, and written back.
    #[test]
    fn hotkeys_stored_keeps_an_unknown_command_id_and_writes_it_back() {
        let text = r#"[{"scope":"Browse","command":"refresh","binding":{"key":"F9"}},{"scope":"Browse","command":"futureCommand","binding":{"key":"Q","mod":true}},{"scope":"Nowhere","command":"refresh","binding":{"key":"Z"}},"junk",{"scope":"Browse","command":"pull","binding":{"mod":true}}]"#;
        let stored = decode_stored_hotkeys(Some(text));
        assert_eq!(stored.known.len(), 1);
        assert_eq!(stored.known[0].binding.key, "F9");
        // Unknown command, unknown scope, a non-object entry and a binding without a key.
        assert_eq!(stored.unknown.len(), 4);
        let written = encode_stored_hotkeys(&stored);
        let again = decode_stored_hotkeys(Some(&written));
        assert_eq!(again, stored);
        assert!(written.contains("futureCommand"));
    }

    #[test]
    fn hotkeys_stored_missing_or_broken_means_no_overrides() {
        assert_eq!(decode_stored_hotkeys(None), StoredHotkeys::default());
        for text in ["", "{", "{}", "null", "5", r#""x""#] {
            assert_eq!(
                decode_stored_hotkeys(Some(text)),
                StoredHotkeys::default(),
                "{text}"
            );
        }
        assert_eq!(encode_stored_hotkeys(&StoredHotkeys::default()), "[]");
    }

    #[test]
    fn hotkeys_stored_drops_entries_equal_to_the_windows_linux_defaults_only() {
        let text = r#"[{"scope":"Browse","command":"refresh","binding":{"key":"F5"}},{"scope":"Browse","command":"refresh","binding":{"key":"F5","shift":true}},{"scope":"Browse","command":"push","binding":{"key":"ArrowUp","mod":true,"allowInTextFields":true}}]"#;
        let stored = decode_stored_hotkeys(Some(text));
        let kept = drop_default_entries(&stored.known);
        // The first and third equal a default (the text-field flag is not part of the comparison); the second differs.
        assert_eq!(kept.len(), 1);
        assert!(kept[0].binding.shift);
    }
}
