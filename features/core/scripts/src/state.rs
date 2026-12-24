//! The scripts slice.

use std::sync::Arc;

use gx_kernel::Slice;
use gx_platform::KeyValueStore;
use gx_scripts_model::{ScriptDefinition, ScriptEvent, ScriptsFile};

use crate::run::LastRun;

/// The script list, load/save problems and the last run.
#[derive(Clone)]
pub struct ScriptsState {
    file: ScriptsFile,
    load_error: Option<String>,
    save_error: Option<String>,
    store: Arc<dyn KeyValueStore>,
    counter: u64,
    last_run: Option<LastRun>,
    runs: u64,
}

impl Slice for ScriptsState {}

impl ScriptsState {
    pub(crate) fn new(file: ScriptsFile, load_error: Option<String>, store: Arc<dyn KeyValueStore>) -> Self {
        Self {
            file,
            load_error,
            save_error: None,
            store,
            counter: 0,
            last_run: None,
            runs: 0,
        }
    }

    /// Every script, in definition order.
    pub fn scripts(&self) -> &[ScriptDefinition] {
        &self.file.scripts
    }

    /// Every enabled script bound to `event`, in definition order (the desktop runs them one after another).
    pub fn for_event(&self, event: ScriptEvent) -> Vec<&ScriptDefinition> {
        self.file
            .scripts
            .iter()
            .filter(|s| s.enabled && s.event == Some(event))
            .collect()
    }

    /// Why the stored list could not be read (the file is untouched).
    pub fn load_error(&self) -> Option<&str> {
        self.load_error.as_deref()
    }

    /// Why the last save failed.
    pub fn save_error(&self) -> Option<&str> {
        self.save_error.as_deref()
    }

    /// The result of the last `scripts.run`.
    pub fn last_run(&self) -> Option<&LastRun> {
        self.last_run.as_ref()
    }

    /// How many runs have ended: a larger number than before a run means that run's answer is here.
    pub fn runs(&self) -> u64 {
        self.runs
    }

    pub(crate) fn file(&self) -> &ScriptsFile {
        &self.file
    }

    pub(crate) fn file_mut(&mut self) -> &mut ScriptsFile {
        // A change starts clean: an old save error no longer applies.
        self.save_error = None;
        &mut self.file
    }

    pub(crate) fn store(&self) -> Arc<dyn KeyValueStore> {
        Arc::clone(&self.store)
    }

    pub(crate) fn set_save_error(&mut self, error: Option<String>) {
        self.save_error = error;
    }

    pub(crate) fn set_last_run(&mut self, run: LastRun) {
        self.last_run = Some(run);
        self.runs += 1;
    }

    /// A fresh id: time in base 36 and a counter; never an id the list already has.
    pub(crate) fn next_id(&mut self, now_ms: i64) -> String {
        loop {
            self.counter += 1;
            let id = format!(
                "script-{}-{:06x}",
                to_base36(u64::try_from(now_ms).unwrap_or(0)),
                self.counter
            );
            if !self.file.scripts.iter().any(|s| s.id == id) {
                return id;
            }
        }
    }
}

/// `n` in base 36, lower case.
fn to_base36(mut n: u64) -> String {
    if n == 0 {
        return "0".into();
    }
    let mut digits = Vec::new();
    while n > 0 {
        // The remainder is below 36, so the digit lookup and the cast cannot fail.
        let d = u8::try_from(n % 36).unwrap_or(0);
        digits.push(if d < 10 { b'0' + d } else { b'a' + d - 10 });
        n /= 36;
    }
    digits.reverse();
    String::from_utf8(digits).unwrap_or_default()
}
