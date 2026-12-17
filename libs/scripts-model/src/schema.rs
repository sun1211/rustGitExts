//! Script definitions: the fields the Scripts UI and the scripts service need (reduced from the original's settings-XML
//! `ScriptInfo`). Ported: $SRC `features/scripts/schema.ts` (a zod schema; each rule below mirrors a zod rule).
//!
//! Deviation from `$SRC`, which drops the WHOLE list when any entry is invalid (and the next save then overwrites the
//! file, losing every script): an entry that does not fit the schema is kept aside in [`ScriptsFile::rejected`], exactly
//! as stored, and written back; the entries that do fit are returned. Keys this version does not know are kept per
//! script too (ARCHITECTURE §13 codec rule), where zod strips them.

use crate::events::ScriptEvent;
use serde_json::{Map, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct ScriptDefinition {
    pub id: String,
    /// Not empty.
    pub name: String,
    /// The executable (`{token}`s allowed, same as `arguments`). Not empty.
    pub command: String,
    pub arguments: String,
    /// `None` = manual-run only (still listed in the Scripts UI, never auto-fires).
    pub event: Option<ScriptEvent>,
    pub enabled: bool,
    /// Convention §11.4: a script that runs on a `Before*` event can be destructive, so confirm by default.
    pub ask_confirmation: bool,
    pub run_in_background: bool,
    /// Keys this version does not know.
    pub extra: Map<String, Value>,
}

/// The decoded `scripts.json` value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptsFile {
    pub scripts: Vec<ScriptDefinition>,
    /// Entries that do not fit the schema, as stored.
    pub rejected: Vec<Value>,
}

const KNOWN_KEYS: &[&str] = &[
    "id",
    "name",
    "command",
    "arguments",
    "event",
    "enabled",
    "askConfirmation",
    "runInBackground",
];

/// A required string.
fn required_text(object: &Map<String, Value>, key: &str) -> Option<String> {
    object.get(key)?.as_str().map(str::to_string)
}

/// An optional boolean with a default; a present value of another type is invalid.
fn bool_or(object: &Map<String, Value>, key: &str, default: bool) -> Option<bool> {
    match object.get(key) {
        None => Some(default),
        Some(Value::Bool(b)) => Some(*b),
        Some(_) => None,
    }
}

fn decode_script(entry: &Value) -> Option<ScriptDefinition> {
    let object = entry.as_object()?;
    let id = required_text(object, "id")?;
    let name = required_text(object, "name").filter(|n| !n.is_empty())?;
    let command = required_text(object, "command").filter(|c| !c.is_empty())?;
    let arguments = match object.get("arguments") {
        None => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(_) => return None,
    };
    let event = match object.get("event") {
        None => None,
        Some(Value::String(text)) => Some(ScriptEvent::parse(text)?),
        Some(_) => return None,
    };
    Some(ScriptDefinition {
        id,
        name,
        command,
        arguments,
        event,
        enabled: bool_or(object, "enabled", true)?,
        ask_confirmation: bool_or(object, "askConfirmation", true)?,
        run_in_background: bool_or(object, "runInBackground", false)?,
        extra: object
            .iter()
            .filter(|(k, _)| !KNOWN_KEYS.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    })
}

/// Parses the stored text. `None` (no file yet) is an empty list; text that is not JSON is an error (`JSON.parse`
/// throws in `$SRC`); JSON that is not an array is an empty list.
pub fn parse_script_definitions(json: Option<&str>) -> Result<ScriptsFile, String> {
    let Some(text) = json else {
        return Ok(ScriptsFile::default());
    };
    let root: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let Value::Array(entries) = root else {
        return Ok(ScriptsFile::default());
    };
    let mut file = ScriptsFile::default();
    for entry in entries {
        match decode_script(&entry) {
            Some(script) => file.scripts.push(script),
            None => file.rejected.push(entry),
        }
    }
    Ok(file)
}

fn encode_script(script: &ScriptDefinition) -> Value {
    let mut object = Map::new();
    object.insert("id".into(), Value::from(script.id.as_str()));
    object.insert("name".into(), Value::from(script.name.as_str()));
    object.insert("command".into(), Value::from(script.command.as_str()));
    object.insert("arguments".into(), Value::from(script.arguments.as_str()));
    if let Some(event) = script.event {
        object.insert("event".into(), Value::from(event.as_str()));
    }
    object.insert("enabled".into(), Value::Bool(script.enabled));
    object.insert("askConfirmation".into(), Value::Bool(script.ask_confirmation));
    object.insert("runInBackground".into(), Value::Bool(script.run_in_background));
    for (key, value) in &script.extra {
        object.insert(key.clone(), value.clone());
    }
    Value::Object(object)
}

/// The text to store: the scripts, then the entries this version rejected (so a rewrite never drops them).
pub fn encode_script_definitions(file: &ScriptsFile) -> String {
    let mut all: Vec<Value> = file.scripts.iter().map(encode_script).collect();
    all.extend(file.rejected.iter().cloned());
    Value::Array(all).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> ScriptsFile {
        parse_script_definitions(Some(text)).unwrap_or_default()
    }

    #[test]
    fn scripts_schema_applies_the_defaults() {
        let file = parse(r#"[{"id":"1","name":"n","command":"echo"}]"#);
        let script = &file.scripts[0];
        assert_eq!(script.arguments, "");
        assert_eq!(script.event, None);
        assert!(script.enabled && script.ask_confirmation && !script.run_in_background);
        assert!(file.rejected.is_empty());
    }

    #[test]
    fn scripts_schema_round_trips() {
        let text = r#"[{"id":"1","name":"n","command":"echo","arguments":"a b","event":"BeforePush","enabled":false,"askConfirmation":false,"runInBackground":true}]"#;
        let file = parse(text);
        assert_eq!(file.scripts[0].event, Some(ScriptEvent::BeforePush));
        let again = parse(&encode_script_definitions(&file));
        assert_eq!(again, file);
    }

    // Edge (P2-04): a bad entry no longer costs the others; unknown keys and rejected entries are written back.
    #[test]
    fn scripts_schema_edge_keeps_good_entries_unknown_keys_and_rejected_entries() {
        let text = r#"[{"id":"1","name":"ok","command":"a","icon":"star"},{"id":"2","name":"","command":"b"},{"id":"3","name":"x","command":"c","event":"Nope"},{"id":"4","name":"y","command":"d","enabled":"yes"},5,{"id":"5","name":"z","command":"é 😀","arguments":null}]"#;
        let file = parse(text);
        assert_eq!(file.scripts.len(), 1);
        assert_eq!(file.scripts[0].extra.get("icon"), Some(&Value::from("star")));
        assert_eq!(file.rejected.len(), 5);
        let written = encode_script_definitions(&file);
        assert_eq!(parse(&written), file);
        assert!(written.contains("\"Nope\""));
    }

    #[test]
    fn scripts_schema_missing_or_non_array_is_empty_and_bad_json_is_an_error() {
        assert_eq!(parse_script_definitions(None), Ok(ScriptsFile::default()));
        assert_eq!(parse("{}"), ScriptsFile::default());
        assert_eq!(parse("null"), ScriptsFile::default());
        assert!(parse_script_definitions(Some("[{")).is_err());
        assert_eq!(encode_script_definitions(&ScriptsFile::default()), "[]");
    }
}
