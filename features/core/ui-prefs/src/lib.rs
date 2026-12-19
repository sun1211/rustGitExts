//! L3 core feature `ui-prefs`: the small choices a screen remembers between runs (which options are ticked, a message history, split
//! sizes). Ported: `$SRC` `apps/desktop/src/renderer/use-persisted-state.ts` (`usePersistedState`), which keeps them in the renderer's
//! `localStorage` under `gitext.ui.<key>`; the native app has no `localStorage`, so one JSON object holds them all under one key of
//! the key-value store (`ui.json`).
//!
//! Decisions (for review): (1) like the original, storage that is unreadable or holds junk is the same as nothing stored, and the next
//! save replaces it; (2) like the original ("Storage full/blocked: the preference just won't persist this session") a write that fails
//! is not an error for the screen: the value stays for this run; (3) a key must not be empty and a value must not be larger than 64 KiB
//! as JSON, so a screen cannot grow the file without bound; (4) the feature stores what it is given and does not look inside it.

use std::collections::BTreeMap;
use std::sync::Arc;

use gx_kernel::{
    Command, CommandError, CommandMeta, Ctx, Feature, FeatureKind, InstallError, Installer, Slice,
};
use gx_platform::KeyValueStore;
use serde::Deserialize;
use serde_json::Value;

/// The key of the store that holds the whole object.
pub const STORAGE_KEY: &str = "gitext.ui";

/// The largest value, as JSON text, one key may hold.
const MAX_VALUE_BYTES: usize = 64 * 1024;

/// The longest key.
const MAX_KEY_CHARS: usize = 200;

/// The feature.
pub struct UiPrefsFeature {
    store: Arc<dyn KeyValueStore>,
}

impl UiPrefsFeature {
    /// `store` is the UI preferences store (`ui.json`).
    pub fn new(store: Arc<dyn KeyValueStore>) -> Self {
        Self { store }
    }
}

/// What the screens remember.
#[derive(Clone)]
pub struct UiPrefsState {
    values: BTreeMap<String, Value>,
    store: Arc<dyn KeyValueStore>,
}

impl Slice for UiPrefsState {}

impl UiPrefsState {
    /// The value stored under `key`, or `None` when nothing was set (a screen then uses its own default).
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.values.get(key)
    }
}

/// Reads the stored object; junk of any kind is nothing.
fn decode(text: Option<&str>) -> BTreeMap<String, Value> {
    match text.and_then(|t| serde_json::from_str::<Value>(t).ok()) {
        Some(Value::Object(map)) => map.into_iter().collect(),
        _ => BTreeMap::new(),
    }
}

impl Feature for UiPrefsFeature {
    fn id(&self) -> &'static str {
        "ui-prefs"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Core
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        installer.slice(UiPrefsState {
            values: decode(self.store.get(STORAGE_KEY).as_deref()),
            store: Arc::clone(&self.store),
        })?;
        installer.command::<Set>()?;
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
struct SetParams {
    key: String,
    value: Value,
}

/// `uiPrefs.set`: remembers `value` under `key` and writes it.
struct Set;

impl Command for Set {
    const ID: &'static str = "uiPrefs.set";
    type Params = SetParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("uiPrefs.set")
    }
    fn run(ctx: &mut Ctx<'_>, p: SetParams) -> Result<(), CommandError> {
        // 1. A key that names nothing, or a value too big for a preference, is refused before anything changes.
        if p.key.trim().is_empty() || p.key.chars().count() > MAX_KEY_CHARS {
            return Err(CommandError::InvalidParams(
                "a preference key must be 1 to 200 characters".into(),
            ));
        }
        let size = serde_json::to_string(&p.value).map_or(usize::MAX, |t| t.len());
        if size > MAX_VALUE_BYTES {
            return Err(CommandError::InvalidParams(
                "a preference value must be at most 64 KiB".into(),
            ));
        }
        // 2. The same value again is not a change: nothing is written.
        let state = ctx.slice_mut::<UiPrefsState>()?;
        if state.values.get(&p.key) == Some(&p.value) {
            return Ok(());
        }
        state.values.insert(p.key, p.value);
        // 3. The whole object is written; a failing write loses nothing for this run (decision 2).
        let object = Value::Object(state.values.clone().into_iter().collect());
        let (text, store) = (object.to_string(), Arc::clone(&state.store));
        ctx.effect("uiPrefs.persist", move |_services| {
            let _ = store.set(STORAGE_KEY, &text);
            None
        });
        Ok(())
    }
}
