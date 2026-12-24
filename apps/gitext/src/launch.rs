//! What the command line, a second launch and a drop on the window ask of the running app (`$SRC` `apps/desktop/src/main/index.ts`):
//! one instance per data folder, the path of `gitext <verb> <path>` opened, and the verb carried out once that repository is current.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gx_contracts::Origin;
use gx_hotkeys_model::HotkeyCommand;
use gx_kernel::{CommandRequest, Kernel};
use gx_platform::{acquire_single_instance, forward_to_primary, Acquired};
use serde_json::{json, Value};

/// A second launch waits this long for the first one to publish its port.
const FORWARD_WAIT: Duration = Duration::from_secs(10);
/// A verb whose repository never became current (the open was refused) is forgotten after this long.
const VERB_WAIT: Duration = Duration::from_secs(30);

/// What a waiting verb does on one frame.
#[derive(Debug, PartialEq, Eq)]
pub enum Turn {
    Wait,
    Run(HotkeyCommand),
    /// Its repository never came: forget it.
    Forget,
}

/// The arguments another launch sent: its folder first, then its arguments.
pub struct Forwarded {
    pub cwd: String,
    pub args: Vec<String>,
}

/// The first instance's end: the lock (held while this lives), what later launches send, and the window to wake.
pub struct Instance {
    _lock: gx_platform::single_instance::PrimaryInstance,
    pub second: Receiver<Forwarded>,
    wake: Arc<Mutex<Option<eframe::egui::Context>>>,
}

impl Instance {
    /// The window a later launch has to wake; set once the window exists.
    pub fn wake_with(&self, ctx: &eframe::egui::Context) {
        if let Ok(mut slot) = self.wake.lock() {
            *slot = Some(ctx.clone());
        }
    }
}

/// Takes the lock of `data_dir`. `Ok(None)` means another instance holds it and now has this launch's arguments: exit.
/// A lock that cannot be taken at all (an unwritable folder) is an error the caller starts without.
pub fn single(data_dir: &Path, cwd: &str, args: &[String]) -> std::io::Result<Option<Instance>> {
    let (send, second) = channel();
    let wake: Arc<Mutex<Option<eframe::egui::Context>>> = Arc::default();
    let waker = Arc::clone(&wake);
    let on_second = Arc::new(move |message: Vec<String>| {
        // The first line is the other launch's folder, which its relative paths are relative to.
        let Some((cwd, args)) = message.split_first() else {
            return;
        };
        let _ = send.send(Forwarded {
            cwd: cwd.clone(),
            args: args.to_vec(),
        });
        if let Some(ctx) = waker.lock().ok().and_then(|slot| slot.clone()) {
            ctx.request_repaint();
        }
    });
    match acquire_single_instance(data_dir, on_second)? {
        Acquired::Primary(lock) => Ok(Some(Instance {
            _lock: lock,
            second,
            wake,
        })),
        Acquired::Secondary => {
            let mut message = vec![cwd.to_owned()];
            message.extend_from_slice(args);
            forward_to_primary(data_dir, &message, FORWARD_WAIT)?;
            Ok(None)
        }
    }
}

/// A verb that waits for its repository to be the current one.
pub struct Pending {
    command: HotkeyCommand,
    /// The repository's root: the folder above the asked path that holds `.git`.
    root: PathBuf,
    until: Instant,
    /// The repository was current on an earlier frame, so the screens have met it.
    seen: bool,
}

/// The verbs that run something after the repository opened (`DISPATCHABLE_VERB_COMMANDS`); the others only open it.
fn command_of(verb: &str) -> Option<HotkeyCommand> {
    match verb {
        "commit" => Some(HotkeyCommand::Commit),
        "fetch" => Some(HotkeyCommand::Fetch),
        "pull" => Some(HotkeyCommand::Pull),
        "push" => Some(HotkeyCommand::Push),
        "settings" => Some(HotkeyCommand::OpenSettings),
        _ => None,
    }
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_owned())
}

/// The nearest folder at or above `path` that holds `.git`; `path` itself when none does (a bare repository).
fn root_of(path: &Path) -> PathBuf {
    let path = canonical(path);
    path.ancestors()
        .find(|folder| folder.join(".git").exists())
        .map_or_else(|| path.clone(), Path::to_owned)
}

impl Pending {
    /// What an integration command answered (`{verb, path}`) as something to run later, if there is something to run.
    pub fn of(asked: &Value) -> Option<Self> {
        let command = command_of(asked.get("verb")?.as_str()?)?;
        let root = root_of(Path::new(asked.get("path")?.as_str()?));
        Some(Self {
            command,
            root,
            until: Instant::now() + VERB_WAIT,
            seen: false,
        })
    }

    /// One frame: the command runs once its repository has been current for a frame.
    pub fn frame(&mut self, current: Option<&str>) -> Turn {
        if Instant::now() >= self.until {
            return Turn::Forget;
        }
        if current.map(|path| canonical(Path::new(path))).as_deref() != Some(self.root.as_path()) {
            return Turn::Wait;
        }
        if !self.seen {
            self.seen = true;
            return Turn::Wait;
        }
        Turn::Run(self.command)
    }
}

/// Runs an integration command (`integration.cli`, `.secondInstance`, `.openFile`). It opens the path itself; the answer is what
/// is left to do once it is open. A refused request (a path with a line break) does nothing.
pub fn ask(kernel: &mut Kernel, command: &str, origin: Origin, params: Value) -> Option<Pending> {
    let asked = kernel
        .dispatch(CommandRequest::new(command, origin).with_params(params))
        .ok()?;
    Pending::of(&asked)
}

/// The parameters of `integration.cli` and `integration.secondInstance`.
pub fn arguments(args: &[String], cwd: &str) -> Value {
    json!({ "args": args, "cwd": cwd })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn only_the_five_verbs_run_something_and_only_after_a_frame_with_their_repository() {
        let folder = gx_test_support::TempRepo::in_folder("launch").unwrap();
        let root = folder.path().to_string_lossy().into_owned();
        std::fs::create_dir(folder.path().join("sub")).unwrap();
        let below = format!("{root}/sub");
        assert!(Pending::of(&json!({ "verb": "browse", "path": root })).is_none());
        assert!(Pending::of(&json!({ "verb": "clone", "path": root })).is_none());
        assert!(Pending::of(&Value::Null).is_none());
        let mut pending = Pending::of(&json!({ "verb": "commit", "path": below })).unwrap();
        assert_eq!(pending.frame(None), Turn::Wait);
        assert_eq!(pending.frame(Some("/elsewhere")), Turn::Wait);
        assert_eq!(pending.frame(Some(&root)), Turn::Wait);
        assert_eq!(pending.frame(Some(&root)), Turn::Run(HotkeyCommand::Commit));
        pending.until = Instant::now();
        assert_eq!(pending.frame(Some(&root)), Turn::Forget);
    }
}
