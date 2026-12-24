//! L3 core feature `scripts`: user script CRUD and running one with token substitution.
//! Ported: `$SRC` `packages/core/src/services/scripts-service.ts` (`listScripts`, `addScript`, `updateScript`,
//! `removeScript`, `runScript`; `listForEvent` is the selector [`ScriptsState::for_event`]). Scripts are stored in
//! `scripts.json` under `gitext.scripts`.
//!
//! Decisions (recorded for review): ids are `script-<time base36>-<counter>` (a command must be deterministic, so no
//! random part; the id is checked for uniqueness); `update` of an unknown id answers `null` and writes nothing (`$SRC`
//! rewrote the file anyway); the before/after-hook *running* belongs to the operations feature (P3-06), this feature
//! answers which scripts are bound to an event and turns them into its hooks ([`hooks_for`]).

mod hooks;
mod run;
mod state;

use std::sync::Arc;

use gx_contracts::Origin;
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
};
use gx_platform::KeyValueStore;
use gx_scripts_model::{
    encode_script_definitions, parse_script_definitions, ScriptDefinition, ScriptEvent, ScriptsFile,
};
use serde_json::{Map, Value};

pub use hooks::{events_of, hooks_for};
pub use run::LastRun;
pub use state::ScriptsState;

/// The key of the list inside `scripts.json` (as in `$SRC`).
pub const STORAGE_KEY: &str = "gitext.scripts";
/// Emitted after the list changed.
pub const CHANGED_EVENT: &str = "Scripts.Changed";

/// The feature.
pub struct ScriptsFeature {
    store: Arc<dyn KeyValueStore>,
}

impl ScriptsFeature {
    /// Reads the stored scripts now; nothing is written until the first change.
    pub fn new(store: Arc<dyn KeyValueStore>) -> Self {
        Self { store }
    }
}

impl Feature for ScriptsFeature {
    fn id(&self) -> &'static str {
        "scripts"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Core
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        // 1. Load: missing is an empty list; text that is not JSON is an empty list plus a load error (file untouched).
        let (file, load_error) = match parse_script_definitions(self.store.get(STORAGE_KEY).as_deref()) {
            Ok(file) => (file, None),
            Err(error) => (ScriptsFile::default(), Some(error)),
        };
        installer.slice(ScriptsState::new(file, load_error, Arc::clone(&self.store)))?;
        installer.command::<Add>()?;
        installer.command::<Update>()?;
        installer.command::<Remove>()?;
        installer.command::<SaveFailed>()?;
        run::install(installer)?;
        installer.strings(&[
            ("scripts.invalid", "A script needs a name and a command"),
            ("scripts.notFound", "There is no script with this id"),
            ("scripts.unsupported", "This platform cannot run scripts"),
            ("scripts.unknownEvent", "The script event is not known"),
        ]);
        Ok(())
    }
}

/// The script as JSON (the shape the UI reads).
pub(crate) fn script_json(script: &ScriptDefinition) -> Value {
    let file = ScriptsFile {
        scripts: vec![script.clone()],
        rejected: Vec::new(),
    };
    serde_json::from_str::<Vec<Value>>(&encode_script_definitions(&file))
        .ok()
        .and_then(|mut list| list.pop())
        .unwrap_or(Value::Null)
}

/// Writes the list after the commit and reports a failure as a command.
pub(crate) fn persist(ctx: &mut Ctx<'_>) -> Result<(), CommandError> {
    let state = ctx.slice::<ScriptsState>()?;
    let (text, store) = (encode_script_definitions(state.file()), state.store());
    ctx.effect("scripts.persist", move |_services| {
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

/// Reads an optional text field of a patch: absent is `None`; a non-text value is invalid.
fn text_field(object: &Map<String, Value>, key: &str) -> Result<Option<String>, CommandError> {
    match object.get(key) {
        None => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(CommandError::InvalidParams(format!("{key} must be text"))),
    }
}

/// Reads an optional boolean field of a patch.
fn bool_field(object: &Map<String, Value>, key: &str) -> Result<Option<bool>, CommandError> {
    match object.get(key) {
        None => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(CommandError::InvalidParams(format!(
            "{key} must be true or false"
        ))),
    }
}

/// Applies the fields of `object` to `script` (all or nothing: nothing is changed when a field is invalid).
fn apply_fields(script: &mut ScriptDefinition, object: &Map<String, Value>) -> Result<(), CommandError> {
    let mut next = script.clone();
    // 1. Text fields; a name or command may not become empty.
    if let Some(name) = text_field(object, "name")? {
        next.name = name;
    }
    if let Some(command) = text_field(object, "command")? {
        next.command = command;
    }
    if let Some(arguments) = text_field(object, "arguments")? {
        next.arguments = arguments;
    }
    if next.name.is_empty() || next.command.is_empty() {
        return Err(CommandError::Failed {
            key: "scripts.invalid".into(),
            detail: String::new(),
        });
    }
    // 2. The event: a name, or null for "manual run only".
    match object.get("event") {
        None => {}
        Some(Value::Null) => next.event = None,
        Some(Value::String(text)) => {
            next.event = Some(ScriptEvent::parse(text).ok_or_else(|| CommandError::Failed {
                key: "scripts.unknownEvent".into(),
                detail: text.clone(),
            })?);
        }
        Some(_) => return Err(CommandError::InvalidParams("event must be a name or null".into())),
    }
    // 3. Flags.
    if let Some(enabled) = bool_field(object, "enabled")? {
        next.enabled = enabled;
    }
    if let Some(ask) = bool_field(object, "askConfirmation")? {
        next.ask_confirmation = ask;
    }
    if let Some(background) = bool_field(object, "runInBackground")? {
        next.run_in_background = background;
    }
    *script = next;
    Ok(())
}

/// `scripts.add`: all fields except the id.
struct Add;

impl Command for Add {
    const ID: &'static str = "scripts.add";
    type Params = Map<String, Value>;
    type Output = Value;
    fn metadata() -> CommandMeta {
        CommandMeta::basic("scripts.add")
    }
    fn run(ctx: &mut Ctx<'_>, fields: Map<String, Value>) -> Result<Value, CommandError> {
        let now = ctx.now_ms();
        let state = ctx.slice_mut::<ScriptsState>()?;
        // 1. A new script starts from the schema defaults, then the given fields apply (name and command are required).
        let mut script = ScriptDefinition {
            id: state.next_id(now),
            name: String::new(),
            command: String::new(),
            arguments: String::new(),
            event: None,
            enabled: true,
            ask_confirmation: true,
            run_in_background: false,
            extra: Map::new(),
        };
        apply_fields(&mut script, &fields)?;
        // 2. Append and write.
        let added = script_json(&script);
        state.file_mut().scripts.push(script);
        persist(ctx)?;
        Ok(added)
    }
}

/// `scripts.update`.
struct Update;

impl Command for Update {
    const ID: &'static str = "scripts.update";
    type Params = Map<String, Value>;
    type Output = Value;
    fn metadata() -> CommandMeta {
        CommandMeta::basic("scripts.update")
    }
    fn run(ctx: &mut Ctx<'_>, fields: Map<String, Value>) -> Result<Value, CommandError> {
        // 1. The id selects the script; the other fields are the patch.
        let id =
            text_field(&fields, "id")?.ok_or_else(|| CommandError::InvalidParams("id is required".into()))?;
        let state = ctx.slice_mut::<ScriptsState>()?;
        let Some(script) = state.file_mut().scripts.iter_mut().find(|s| s.id == id) else {
            // An unknown id changes nothing and writes nothing.
            return Ok(Value::Null);
        };
        // 2. Apply (all or nothing), write.
        apply_fields(script, &fields)?;
        let updated = script_json(script);
        persist(ctx)?;
        Ok(updated)
    }
}

/// `scripts.remove`.
struct Remove;

impl Command for Remove {
    const ID: &'static str = "scripts.remove";
    type Params = String;
    type Output = bool;
    fn metadata() -> CommandMeta {
        CommandMeta {
            destructive: true,
            ..CommandMeta::basic("scripts.remove")
        }
    }
    fn run(ctx: &mut Ctx<'_>, id: String) -> Result<bool, CommandError> {
        let state = ctx.slice_mut::<ScriptsState>()?;
        let before = state.file().scripts.len();
        state.file_mut().scripts.retain(|s| s.id != id);
        let removed = state.file().scripts.len() != before;
        // Writing an unchanged list would only touch the file.
        if removed {
            persist(ctx)?;
        }
        Ok(removed)
    }
}

/// `scripts.saveFailed`: only the persist effect sends it.
struct SaveFailed;

impl Command for SaveFailed {
    const ID: &'static str = "scripts.saveFailed";
    type Params = String;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Event],
            ..CommandMeta::basic("scripts.saveFailed")
        }
    }
    fn run(ctx: &mut Ctx<'_>, reason: String) -> Result<(), CommandError> {
        ctx.slice_mut::<ScriptsState>()?.set_save_error(Some(reason));
        Ok(())
    }
}
