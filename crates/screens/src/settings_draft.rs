//! The Settings dialog's draft of the app settings (`settings/settings-dialog.tsx`: `saved`, `draft`, `isDirty`, `save`).
//!
//! The dialog edits a copy of the stored settings. Every control reads from the copy (`readSetting`) and writes to it
//! (`buildSettingPatch`, merged shallowly as `{ ...settings, ...patch }`); OK and Apply send the copy to the core, Cancel throws it away.
//! This module is the copy and nothing else: it draws nothing and sends nothing, so every rule below is a unit test.

use gx_settings_model::{
    build_setting_patch, decode_app_settings, default_app_settings, encode_app_settings, read_setting,
    AppSettings, SettingDef, SettingValue, SettingsPageDef,
};
use serde_json::{Map, Value};

/// The edited copy of the settings, next to what was last saved.
#[derive(Clone, Debug)]
pub struct Draft {
    /// The settings as last saved (what the core held when the dialog opened, or what the last Apply wrote), as a JSON object.
    saved: Map<String, Value>,
    /// The copy the controls edit.
    current: Map<String, Value>,
    /// `current` decoded, so a control reads its value without decoding the whole copy on every frame.
    settings: AppSettings,
    /// Whether an edit happened since the dialog opened or the last save. The original compares `draft !== saved` by reference, and
    /// every change builds a new object, so ticking a box and unticking it again still leaves Apply on.
    edited: bool,
}

/// `settings` as the JSON object the core stores.
fn object_of(settings: &AppSettings) -> Map<String, Value> {
    // 1. The encoder writes the whole settings (known sections and unknown keys) as the text the store holds.
    match serde_json::from_str::<Value>(&encode_app_settings(settings)) {
        Ok(Value::Object(map)) => map,
        // 2. It always writes an object; anything else cannot happen, and an empty copy is the safe reading of it.
        _ => Map::new(),
    }
}

/// The settings `merged` stands for, or `None` when the schema refuses them. The decoder answers a violation anywhere with the defaults for
/// everything, so a result that is the defaults while `merged` is not is a refusal (the core's `settings.update` checks the same way).
fn accepted(merged: &Map<String, Value>) -> Option<AppSettings> {
    let text = Value::Object(merged.clone()).to_string();
    // 1. Text that does not decode at all is refused.
    let next = decode_app_settings(Some(&text)).ok()?;
    // 2. The defaults are right only when the copy really is the defaults.
    let defaults = encode_app_settings(&default_app_settings());
    let reset = encode_app_settings(&next) == defaults
        && serde_json::from_str::<Value>(&defaults).ok() != Some(Value::Object(merged.clone()));
    if reset {
        None
    } else {
        Some(next)
    }
}

impl Draft {
    /// A clean copy of `saved`.
    pub fn new(saved: &AppSettings) -> Self {
        let object = object_of(saved);
        Self {
            saved: object.clone(),
            current: object,
            settings: saved.clone(),
            edited: false,
        }
    }

    /// The value a control shows (`readSetting`: the stored value, or the registry's default).
    pub fn value(&self, def: &SettingDef) -> SettingValue {
        read_setting(&self.settings, def)
    }

    /// A control changed to `value` (`buildSettingPatch`). Returns whether the copy took it: a value the schema refuses (a font size of 9)
    /// leaves the copy as it was, because the core would refuse it too and the dialog could not tell the user why.
    pub fn set(&mut self, def: &SettingDef, value: SettingValue) -> bool {
        // 1. The patch for this one setting, merged over the copy at the top level (a typed section is replaced whole).
        let Value::Object(patch) = build_setting_patch(&self.settings, def, &value) else {
            return false;
        };
        let mut merged = self.current.clone();
        for (key, part) in patch {
            merged.insert(key, part);
        }
        // 2. Only a copy the schema accepts replaces the old one.
        let Some(next) = accepted(&merged) else {
            return false;
        };
        self.current = merged;
        self.settings = next;
        self.edited = true;
        true
    }

    /// Whether OK would write anything and Apply is on (`isDirty`).
    pub fn is_dirty(&self) -> bool {
        self.edited
    }

    /// What to send to `settings.update`: the top-level sections that differ from what was saved (the core replaces whole sections, so a
    /// changed field travels with the rest of its section). The original sends the whole copy; sending the changed sections gives the
    /// same stored result and cannot overwrite a section that something else changed while the dialog was open.
    pub fn patch(&self) -> Value {
        let mut patch = Map::new();
        for (key, part) in &self.current {
            // 1. A section the saved copy lacks, or holds with another value, is part of the change.
            if self.saved.get(key) != Some(part) {
                patch.insert(key.clone(), part.clone());
            }
        }
        Value::Object(patch)
    }

    /// The copy is written: it is what was saved now, and the dialog is clean again.
    pub fn mark_saved(&mut self) {
        self.saved = self.current.clone();
        self.edited = false;
    }

    /// Whether the core holds exactly this copy (the write has been taken).
    pub fn matches(&self, settings: &AppSettings) -> bool {
        object_of(settings) == self.current
    }

    /// Whether `def` can be edited: a setting with `enabledBy` waits for the boolean next to it on the same page to be on
    /// (`isDisabledByDependency`).
    pub fn enabled(&self, page: &SettingsPageDef, def: &SettingDef) -> bool {
        // 1. No dependency: always editable.
        let Some(controller) = def.enabled_by.as_deref().filter(|key| !key.is_empty()) else {
            return true;
        };
        // 2. A controller that is not on the page cannot hold it back.
        let found = page
            .groups
            .iter()
            .flat_map(|group| group.settings.iter())
            .find(|candidate| candidate.key == controller);
        let Some(found) = found else {
            return true;
        };
        // 3. The controller must be on; any other value holds the setting back.
        self.value(found) == SettingValue::Bool(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_settings_model::{get_all_setting_defs, settings_pages};

    fn def(key: &str) -> &'static SettingDef {
        get_all_setting_defs()
            .into_iter()
            .find(|d| d.key == key)
            .unwrap_or_else(|| panic!("no setting {key}"))
    }

    fn page(id: &str) -> &'static SettingsPageDef {
        settings_pages().iter().find(|p| p.id == id).expect("page")
    }

    fn fresh() -> Draft {
        Draft::new(&default_app_settings())
    }

    /// Spec: `isDirty = draft !== saved` starts false and `read` gives the registry default for an unset key.
    #[test]
    fn a_new_draft_is_clean_and_reads_the_registry_defaults() {
        let draft = fresh();
        assert!(!draft.is_dirty());
        assert_eq!(draft.patch(), Value::Object(Map::new()));
        assert_eq!(
            draft.value(def("general.startWithRecent")),
            SettingValue::Bool(false)
        );
        assert_eq!(
            draft.value(def("appearance.fontSizePx")),
            SettingValue::Number(13.0)
        );
    }

    /// Spec: a change reads back at once and turns Apply on.
    #[test]
    fn a_change_reads_back_and_makes_the_draft_dirty() {
        let mut draft = fresh();
        assert!(draft.set(def("general.startWithRecent"), SettingValue::Bool(true)));
        assert_eq!(
            draft.value(def("general.startWithRecent")),
            SettingValue::Bool(true)
        );
        assert!(draft.is_dirty());
    }

    /// Spec: `draft !== saved` is a reference comparison and every change builds a new object, so putting a value back leaves Apply on.
    #[test]
    fn putting_a_value_back_still_leaves_the_draft_dirty() {
        let mut draft = fresh();
        draft.set(def("general.startWithRecent"), SettingValue::Bool(true));
        draft.set(def("general.startWithRecent"), SettingValue::Bool(false));
        assert!(draft.is_dirty());
    }

    /// Spec: a typed field rewrites its whole section (`buildSettingPatch`), a plain key lands in the `values` map; the patch sent holds
    /// only the sections that changed.
    #[test]
    fn the_patch_holds_only_the_changed_sections() {
        let mut draft = fresh();
        draft.set(def("confirmations.amend"), SettingValue::Bool(false));
        let patch = draft.patch();
        let keys: Vec<&String> = patch.as_object().expect("object").keys().collect();
        assert_eq!(keys, ["confirmations"]);
        // 1. The section travels whole: the untouched fields keep their values inside it.
        assert_eq!(patch["confirmations"]["amend"], Value::Bool(false));
        assert!(patch["confirmations"].as_object().expect("section").len() > 1);
        // 2. A plain key goes to `values`.
        let mut other = fresh();
        other.set(def("general.startWithRecent"), SettingValue::Bool(true));
        assert_eq!(
            other.patch()["values"]["general.startWithRecent"],
            Value::Bool(true)
        );
    }

    /// Spec: after a save the copy is what was saved, so there is nothing left to send and Apply goes off.
    #[test]
    fn a_saved_draft_is_clean_again() {
        let mut draft = fresh();
        draft.set(def("appearance.fontSizePx"), SettingValue::Number(15.0));
        draft.mark_saved();
        assert!(!draft.is_dirty());
        assert_eq!(draft.patch(), Value::Object(Map::new()));
        assert_eq!(
            draft.value(def("appearance.fontSizePx")),
            SettingValue::Number(15.0)
        );
    }

    /// Spec: the core holding what the draft holds is how the dialog knows a write was taken.
    #[test]
    fn the_draft_matches_the_core_once_the_core_holds_it() {
        let mut draft = fresh();
        let before = default_app_settings();
        assert!(draft.matches(&before));
        draft.set(def("browse.terminalApp"), SettingValue::Text("iTerm".into()));
        assert!(!draft.matches(&before));
        let mut after = Draft::new(&before);
        after.set(def("browse.terminalApp"), SettingValue::Text("iTerm".into()));
        assert!(draft.matches(&decode_app_settings(Some(&encode_app_settings(&after.settings))).unwrap()));
    }

    /// Spec (`appearance.fontSizePx` is an integer from 10 to 24): a value the schema refuses is not taken, and nothing becomes dirty.
    #[test]
    fn a_value_the_schema_refuses_is_not_taken() {
        let mut draft = fresh();
        assert!(!draft.set(def("appearance.fontSizePx"), SettingValue::Number(9.0)));
        assert!(!draft.set(def("appearance.fontSizePx"), SettingValue::Number(25.0)));
        assert!(!draft.set(def("appearance.fontSizePx"), SettingValue::Number(13.5)));
        assert!(!draft.is_dirty());
        assert_eq!(
            draft.value(def("appearance.fontSizePx")),
            SettingValue::Number(13.0)
        );
        // 1. The edges are fine.
        assert!(draft.set(def("appearance.fontSizePx"), SettingValue::Number(10.0)));
        assert!(draft.set(def("appearance.fontSizePx"), SettingValue::Number(24.0)));
    }

    /// Spec (`isDisabledByDependency`): "Check for release candidate versions" waits for "Check for updates weekly"; a setting with no
    /// dependency is always editable.
    #[test]
    fn a_dependent_setting_waits_for_its_controller() {
        let mut draft = fresh();
        let advanced = page("advanced");
        let child = def("advanced.checkForRc");
        assert!(!draft.enabled(advanced, child));
        assert!(draft.enabled(advanced, def("advanced.checkForUpdates")));
        draft.set(def("advanced.checkForUpdates"), SettingValue::Bool(true));
        assert!(draft.enabled(advanced, child));
        draft.set(def("advanced.checkForUpdates"), SettingValue::Bool(false));
        assert!(!draft.enabled(advanced, child));
    }

    /// Spec: values already stored are what the controls show when the dialog opens.
    #[test]
    fn stored_values_are_what_a_new_draft_shows() {
        let stored = decode_app_settings(Some(
            r#"{"confirmations":{"amend":false},"values":{"browse.terminalApp":"Warp"}}"#,
        ))
        .unwrap();
        let draft = Draft::new(&stored);
        assert_eq!(draft.value(def("confirmations.amend")), SettingValue::Bool(false));
        assert_eq!(
            draft.value(def("browse.terminalApp")),
            SettingValue::Text("Warp".into())
        );
        assert!(!draft.is_dirty());
    }
}
