//! L3 core feature `hotkeys`: the effective keymap (platform defaults + the user's overrides) and key resolution.
//! Ported: `$SRC` `packages/core/src/services/hotkey-service.ts` (`getKeymap`, `setHotkeyBinding`, `resetHotkeys`;
//! `resolve` becomes the selector [`HotkeyState::resolve`]). Only the user's overrides are stored (`hotkeys.json`, key
//! `gitext.hotkeys`): defaults differ per platform and evolve, so they are never persisted.
//!
//! Decisions (recorded for review): a binding with an empty key is refused; entries of the stored array this version
//! does not understand are kept when the file is rewritten (the model's `StoredHotkeys.unknown`).

use std::sync::Arc;

use gx_contracts::Origin;
use gx_hotkeys_model::{
    decode_stored_hotkeys, default_hotkeys_for, drop_default_entries, encode_stored_hotkeys, merge_keymap,
    resolve_hotkey, set_hotkey_binding, HotkeyBinding, HotkeyCommand, HotkeyDefinition, HotkeyPlatform,
    HotkeyScope, KeyInput, StoredHotkeys,
};
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    Slice,
};
use gx_platform::KeyValueStore;
use serde::Deserialize;
use serde_json::Value;

/// The key of the overrides inside `hotkeys.json` (as in `$SRC`).
pub const STORAGE_KEY: &str = "gitext.hotkeys";
/// Emitted after the keymap changed (native menu accelerators follow it).
pub const CHANGED_EVENT: &str = "Hotkeys.Changed";

/// The feature.
pub struct HotkeysFeature {
    store: Arc<dyn KeyValueStore>,
    platform: HotkeyPlatform,
}

impl HotkeysFeature {
    /// Reads the stored overrides now; nothing is written until the first change.
    pub fn new(store: Arc<dyn KeyValueStore>, platform: HotkeyPlatform) -> Self {
        Self { store, platform }
    }
}

/// The overrides, the platform and the store handle.
#[derive(Clone)]
pub struct HotkeyState {
    overrides: StoredHotkeys,
    platform: HotkeyPlatform,
    save_error: Option<String>,
    store: Arc<dyn KeyValueStore>,
}

impl Slice for HotkeyState {}

impl HotkeyState {
    /// The effective keymap: platform defaults with the overrides applied.
    pub fn keymap(&self) -> Vec<HotkeyDefinition> {
        merge_keymap(default_hotkeys_for(self.platform), &self.overrides.known)
    }

    /// The command bound to `event` in `scope`, if any.
    pub fn resolve(&self, event: &KeyInput, scope: HotkeyScope) -> Option<HotkeyCommand> {
        resolve_hotkey(event, scope, self.platform, &self.keymap())
    }

    /// Only what the user changed.
    pub fn overrides(&self) -> &[HotkeyDefinition] {
        &self.overrides.known
    }

    /// Why the last save failed.
    pub fn save_error(&self) -> Option<&str> {
        self.save_error.as_deref()
    }
}

impl Feature for HotkeysFeature {
    fn id(&self) -> &'static str {
        "hotkeys"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Core
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        // 1. Load: missing, not JSON or not an array means no overrides. Older builds stored the whole keymap, so the
        //    entries equal to the shipped defaults are dropped and the rest count as the user's own choices.
        let mut stored = decode_stored_hotkeys(self.store.get(STORAGE_KEY).as_deref());
        stored.known = drop_default_entries(&stored.known);
        installer.slice(HotkeyState {
            overrides: stored,
            platform: self.platform,
            save_error: None,
            store: Arc::clone(&self.store),
        })?;
        installer.command::<SetBinding>()?;
        installer.command::<Reset>()?;
        installer.command::<SaveFailed>()?;
        installer.strings(&[("hotkeys.emptyKey", "A key is needed for the shortcut")]);
        Ok(())
    }
}

/// The wire form of a binding (`mod` is the JSON name of Cmd/Ctrl).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BindingParams {
    key: String,
    #[serde(default, rename = "mod")]
    mod_key: bool,
    #[serde(default)]
    shift: bool,
    #[serde(default)]
    alt: bool,
    #[serde(default)]
    allow_in_text_fields: bool,
}

#[derive(Debug, Deserialize)]
struct SetBindingParams {
    scope: String,
    command: String,
    binding: BindingParams,
}

/// Writes the overrides after the commit and reports a failure as a command.
fn persist(ctx: &mut Ctx<'_>) -> Result<(), CommandError> {
    let state = ctx.slice::<HotkeyState>()?;
    let (text, store) = (encode_stored_hotkeys(&state.overrides), Arc::clone(&state.store));
    ctx.effect("hotkeys.persist", move |_services| {
        match store.set(STORAGE_KEY, &text) {
            Ok(()) => None,
            Err(error) => Some(
                CommandRequest::new(SaveFailed::ID, Origin::Event)
                    .with_params(Value::String(error.to_string())),
            ),
        }
    });
    ctx.emit(CHANGED_EVENT, None, Value::Null);
    Ok(())
}

/// `hotkeys.setBinding`.
struct SetBinding;

impl Command for SetBinding {
    const ID: &'static str = "hotkeys.setBinding";
    type Params = SetBindingParams;
    type Output = Vec<Value>;
    fn metadata() -> CommandMeta {
        CommandMeta::basic("hotkeys.setBinding")
    }
    fn run(ctx: &mut Ctx<'_>, p: SetBindingParams) -> Result<Vec<Value>, CommandError> {
        // 1. Decode the names; an unknown scope or command is a bad request, not a silent no-op.
        let scope = HotkeyScope::parse(&p.scope)
            .ok_or_else(|| CommandError::InvalidParams(format!("unknown scope: {}", p.scope)))?;
        let command = HotkeyCommand::parse(&p.command)
            .ok_or_else(|| CommandError::InvalidParams(format!("unknown command: {}", p.command)))?;
        // 2. A chord needs a key.
        if p.binding.key.is_empty() {
            return Err(CommandError::Failed {
                key: "hotkeys.emptyKey".into(),
                detail: String::new(),
            });
        }
        let binding = HotkeyBinding {
            key: p.binding.key,
            mod_key: p.binding.mod_key,
            shift: p.binding.shift,
            alt: p.binding.alt,
            allow_in_text_fields: p.binding.allow_in_text_fields,
        };
        // 3. Replace the override for (scope, command); the new entry goes last.
        let state = ctx.slice_mut::<HotkeyState>()?;
        state.overrides.known = set_hotkey_binding(&state.overrides.known, scope, command, binding);
        state.save_error = None;
        persist(ctx)?;
        Ok(keymap_json(ctx.slice::<HotkeyState>()?))
    }
}

/// `hotkeys.reset`: discards every override.
struct Reset;

impl Command for Reset {
    const ID: &'static str = "hotkeys.reset";
    type Params = ();
    type Output = Vec<Value>;
    fn metadata() -> CommandMeta {
        CommandMeta {
            destructive: true,
            ..CommandMeta::basic("hotkeys.reset")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<Vec<Value>, CommandError> {
        let state = ctx.slice_mut::<HotkeyState>()?;
        // Entries this version does not understand go too: "reset" means the file holds no overrides afterwards.
        state.overrides = StoredHotkeys::default();
        state.save_error = None;
        persist(ctx)?;
        Ok(keymap_json(ctx.slice::<HotkeyState>()?))
    }
}

/// `hotkeys.saveFailed`: only the persist effect sends it.
struct SaveFailed;

impl Command for SaveFailed {
    const ID: &'static str = "hotkeys.saveFailed";
    type Params = String;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Event],
            ..CommandMeta::basic("hotkeys.saveFailed")
        }
    }
    fn run(ctx: &mut Ctx<'_>, reason: String) -> Result<(), CommandError> {
        ctx.slice_mut::<HotkeyState>()?.save_error = Some(reason);
        Ok(())
    }
}

/// The keymap as JSON for a caller of the command (`getKeymap` result shape).
fn keymap_json(state: &HotkeyState) -> Vec<Value> {
    state
        .keymap()
        .iter()
        .map(|d| {
            let mut binding = serde_json::Map::new();
            binding.insert("key".into(), Value::from(d.binding.key.as_str()));
            for (name, on) in
                [("mod", d.binding.mod_key), ("shift", d.binding.shift), ("alt", d.binding.alt), ("allowInTextFields", d.binding.allow_in_text_fields)]
            {
                if on {
                    binding.insert(name.into(), Value::Bool(true));
                }
            }
            serde_json::json!({ "scope": d.scope.as_str(), "command": d.command.as_str(), "binding": binding })
        })
        .collect()
}
