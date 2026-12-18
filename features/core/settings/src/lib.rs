//! L3 core feature `settings`: the app settings (`settings.json`, key `gitext.settings`) and the git config scopes.
//! Ported: `$SRC` `packages/core/src/services/settings-service.ts` (`getSettings`, `updateSettings`) and the
//! `ConfigService` of `repo-config-service.ts` (`setConfig`, `unsetConfig`, `getConfigEntries`).
//!
//! Reads are selectors on [`SettingsState`] (`view.slice::<SettingsState>()`); writes are the commands below.
//! Decisions (recorded for review): the stored text is written after the commit as an effect, and a failed write is
//! shown as `save_error` (the in-memory value stays, as in `$SRC` where `current` is set before `store.set`); a patch
//! that does not match the schema is refused instead of silently resetting to defaults.

mod config;
mod state;

use std::sync::Arc;

use gx_contracts::Origin;
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
};
use gx_platform::KeyValueStore;
use gx_settings_model::{decode_app_settings, default_app_settings, encode_app_settings};
use serde_json::Value;

pub use config::{ConfigEntryView, ConfigView};
pub use state::SettingsState;

/// The key of the settings blob inside `settings.json` (as in `$SRC`).
pub const STORAGE_KEY: &str = "gitext.settings";

/// The event emitted after settings were updated (payload: the saved settings as JSON).
pub const SAVED_EVENT: &str = "Settings.Saved";

/// The feature.
pub struct SettingsFeature {
    store: Arc<dyn KeyValueStore>,
}

impl SettingsFeature {
    /// Reads the stored settings now; the file is not written until the first update.
    pub fn new(store: Arc<dyn KeyValueStore>) -> Self {
        Self { store }
    }
}

impl Feature for SettingsFeature {
    fn id(&self) -> &'static str {
        "settings"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Core
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        // 1. Initial state from the stored blob: missing or schema-invalid gives defaults; text that is not JSON gives
        //    defaults plus a load error (the file is left as it is).
        let stored = self.store.get(STORAGE_KEY);
        let (settings, load_error) = match decode_app_settings(stored.as_deref()) {
            Ok(settings) => (settings, None),
            Err(error) => (default_app_settings(), Some(error.to_string())),
        };
        // 2. The slice keeps the store handle: the update effect writes through it.
        installer.slice(SettingsState::new(settings, load_error, Arc::clone(&self.store)))?;
        installer.command::<UpdateSettings>()?;
        installer.command::<SaveFailed>()?;
        config::install(installer)?;
        installer.strings(&[
            ("settings.title", "Settings"),
            ("settings.saveFailed", "Settings could not be saved"),
            (
                "settings.invalidPatch",
                "The settings change does not match the settings schema",
            ),
            ("settings.invalidConfigKey", "The git config key is not valid"),
            (
                "settings.configReadOnly",
                "The effective config is read-only: choose Local or Global to change a value",
            ),
            (
                "settings.noRepositoryPath",
                "A repository folder is needed for the local scope",
            ),
        ]);
        Ok(())
    }
}

/// `settings.update`: merges a patch (top-level keys replace, like `{ ...current, ...patch }`) and saves.
struct UpdateSettings;

impl Command for UpdateSettings {
    const ID: &'static str = "settings.update";
    type Params = Value;
    type Output = Value;
    fn metadata() -> CommandMeta {
        CommandMeta::basic("settings.update")
    }
    fn run(ctx: &mut Ctx<'_>, patch: Value) -> Result<Value, CommandError> {
        // 1. The patch must be a JSON object.
        let Value::Object(patch) = patch else {
            return Err(CommandError::InvalidParams(
                "settings patch must be an object".into(),
            ));
        };
        // 2. Merge into the current settings as JSON.
        let current = ctx.slice::<SettingsState>()?.settings().clone();
        let mut merged: Value = serde_json::from_str(&encode_app_settings(&current))
            .map_err(|e| CommandError::Internal(e.to_string()))?;
        if let Value::Object(map) = &mut merged {
            for (key, value) in patch {
                map.insert(key, value);
            }
        }
        // 3. Decode: a schema violation silently gives defaults, so compare to catch it and refuse instead.
        let text = merged.to_string();
        let next =
            decode_app_settings(Some(&text)).map_err(|e| CommandError::InvalidParams(e.to_string()))?;
        let defaults_text = encode_app_settings(&default_app_settings());
        let reset_to_defaults = encode_app_settings(&next) == defaults_text
            && serde_json::from_str::<Value>(&defaults_text).ok() != Some(merged.clone());
        if reset_to_defaults {
            return Err(CommandError::Failed {
                key: "settings.invalidPatch".into(),
                detail: String::new(),
            });
        }
        // 4. Store it, and write after the commit.
        let encoded = encode_app_settings(&next);
        let saved: Value =
            serde_json::from_str(&encoded).map_err(|e| CommandError::Internal(e.to_string()))?;
        ctx.slice_mut::<SettingsState>()?.set_settings(next);
        ctx.emit(SAVED_EVENT, None, saved.clone());
        let (to_write, store) = (encoded, ctx.slice::<SettingsState>()?.store());
        ctx.effect("settings.persist", move |_services| {
            match store.set(STORAGE_KEY, &to_write) {
                Ok(()) => None,
                // The write failed after the commit: report it as a command so the view can show it.
                Err(error) => Some(
                    CommandRequest::new(SaveFailed::ID, Origin::Event)
                        .with_params(Value::String(error.to_string())),
                ),
            }
        });
        Ok(saved)
    }
}

/// `settings.saveFailed`: the write after an update failed (only the effect sends it).
struct SaveFailed;

impl Command for SaveFailed {
    const ID: &'static str = "settings.saveFailed";
    type Params = String;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Event],
            ..CommandMeta::basic("settings.saveFailed")
        }
    }
    fn run(ctx: &mut Ctx<'_>, reason: String) -> Result<(), CommandError> {
        ctx.slice_mut::<SettingsState>()?.set_save_error(Some(reason));
        Ok(())
    }
}
