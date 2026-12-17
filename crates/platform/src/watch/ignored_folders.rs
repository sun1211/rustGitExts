//! The folders git ignores (`dist/`, `build/`, `.next/`, `.venv/`), kept current for a working-tree watcher. A build
//! writes thousands of files there, and each pause in it used to cost a status of the whole tree for an unchanged answer.
//!
//! The list comes from one `git ls-files --directory` (`load`), which only names folders that EXIST when it runs, so it
//! is read again, debounced, when the ignore rules change (`rules_changed`) and when a batch of working-tree paths names
//! a top-level folder that did not exist at the last read (`note_batch`). Until the first read finishes nothing is
//! skipped; a failed read keeps the last list. Folders deeper than the top level are not detected this way.
//!
//! Ported: `$SRC` `packages/node/src/ignored-folders.ts`. One worker thread does every read, so reads never overlap and
//! a trigger that arrives meanwhile reads again afterwards. `load` and the directory listing are injected.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::git_paths::top_level_folder_names;

/// After a trigger, the list is read again once this long has passed (a build keeps writing while it starts).
pub const IGNORED_FOLDERS_RELOAD: Duration = Duration::from_millis(2000);

/// Reads the ignored folders from git. Give it the repository's background view so it never competes with the user's reads.
pub type LoadIgnored = Arc<dyn Fn() -> Result<Vec<String>, String> + Send + Sync>;
/// Names the entries of a directory (tests inject one).
pub type ListEntries = Arc<dyn Fn(&Path) -> io::Result<Vec<String>> + Send + Sync>;

/// What `IgnoredFolders` needs.
pub struct IgnoredFoldersOptions {
    /// The repository's working directory.
    pub working_dir: PathBuf,
    /// The git read.
    pub load: LoadIgnored,
    /// Quiet period before a read after a trigger.
    pub reload_delay: Duration,
    /// Directory listing; `None` = `std::fs::read_dir`.
    pub list_entries: Option<ListEntries>,
}

#[derive(Default)]
struct State {
    folders: Arc<Vec<String>>,
    /// The top-level names that existed at the last read; `None` until the first one has finished.
    known: Option<HashSet<String>>,
    /// Names that arrived before the first read finished: compared with its listing once it has.
    early: HashSet<String>,
    /// When the next read is due (re-armed by every trigger: a debounce).
    deadline: Option<Instant>,
    /// A read is wanted right now (`start`).
    read_now: bool,
    stopped: bool,
}

struct Shared {
    options: IgnoredFoldersOptions,
    state: Mutex<State>,
    wake: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Arms (or re-arms) the read timer.
    fn schedule(&self, state: &mut State) {
        if state.stopped {
            return;
        }
        state.deadline = Some(Instant::now() + self.options.reload_delay);
        self.wake.notify_all();
    }

    fn list_top_level(&self) -> Vec<String> {
        let result = match &self.options.list_entries {
            Some(list) => list(&self.options.working_dir),
            None => std::fs::read_dir(&self.options.working_dir).map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
            }),
        };
        // Cannot list the folder: every name then counts as new once, which costs one extra read per name, never a missed one.
        result.unwrap_or_default()
    }

    /// One read. The listing goes first: a folder created while git runs is then not in it, so its events ask for
    /// another read instead of being taken for old.
    fn read_once(&self) {
        let names = self.list_top_level();
        // The list is an optimization: without it nothing is skipped. A failed re-read keeps the last list.
        let Ok(folders) = (self.options.load)() else {
            return;
        };
        let mut state = self.lock();
        if state.stopped {
            return;
        }
        state.folders = Arc::new(folders);
        let known: HashSet<String> = names.into_iter().collect();
        // What arrived before this first read finished: anything the listing did not have is new.
        let unseen: Vec<String> = state
            .early
            .iter()
            .filter(|n| !known.contains(*n))
            .cloned()
            .collect();
        state.early.clear();
        state.known = Some(known);
        if !unseen.is_empty() {
            if let Some(known) = state.known.as_mut() {
                known.extend(unseen);
            }
            self.schedule(&mut state);
        }
    }

    /// The worker: sleeps until a read is due, reads, repeats. One thread, so reads never overlap.
    fn run(&self) {
        let mut state = self.lock();
        loop {
            if state.stopped {
                return;
            }
            let now = Instant::now();
            let due = state.read_now || state.deadline.is_some_and(|d| d <= now);
            if due {
                state.read_now = false;
                state.deadline = None;
                drop(state);
                self.read_once();
                state = self.lock();
                continue;
            }
            // Nothing due: sleep to the deadline, or until a trigger wakes the worker.
            state = match state.deadline {
                Some(deadline) => {
                    self.wake
                        .wait_timeout(state, deadline.saturating_duration_since(now))
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
                None => self.wake.wait(state).unwrap_or_else(PoisonError::into_inner),
            };
        }
    }
}

/// The ignored-folder list of one working tree.
pub struct IgnoredFolders {
    shared: Arc<Shared>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl IgnoredFolders {
    /// Creates it (no thread yet; [`IgnoredFolders::start`] starts the worker and the first read).
    pub fn new(options: IgnoredFoldersOptions) -> Self {
        let shared = Arc::new(Shared {
            options,
            state: Mutex::new(State::default()),
            wake: Condvar::new(),
        });
        Self {
            shared,
            worker: Mutex::new(None),
        }
    }

    /// The current list, for the watcher's ignore paths. A new list takes effect on the next event.
    pub fn paths(&self) -> Arc<Vec<String>> {
        Arc::clone(&self.shared.lock().folders)
    }

    /// The first read (nothing is skipped until it has finished).
    pub fn start(&self) {
        let mut worker = self.worker.lock().unwrap_or_else(PoisonError::into_inner);
        if worker.is_some() {
            return;
        }
        {
            let mut state = self.shared.lock();
            if state.stopped {
                return;
            }
            state.read_now = true;
        }
        let shared = Arc::clone(&self.shared);
        *worker = Some(std::thread::spawn(move || shared.run()));
    }

    /// The ignore rules may have changed: read again after the quiet period.
    pub fn rules_changed(&self) {
        let mut state = self.shared.lock();
        self.shared.schedule(&mut state);
    }

    /// A batch of working-tree paths arrived: read again when it names a top-level folder that did not exist before.
    pub fn note_batch(&self, paths: &[String]) {
        let mut state = self.shared.lock();
        let mut is_new_folder = false;
        for name in top_level_folder_names(paths) {
            match state.known.as_mut() {
                None => {
                    state.early.insert(name);
                }
                Some(known) => {
                    // Known from now on, so a long build asks for one read, not one per event.
                    if known.insert(name) {
                        is_new_folder = true;
                    }
                }
            }
        }
        if is_new_folder {
            self.shared.schedule(&mut state);
        }
    }

    /// Stops the worker and waits for it (a read in progress finishes first). Idempotent.
    pub fn stop(&self) {
        {
            let mut state = self.shared.lock();
            state.stopped = true;
            state.deadline = None;
            self.shared.wake.notify_all();
        }
        let handle = self.worker.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }
}

impl Drop for IgnoredFolders {
    fn drop(&mut self) {
        self.stop();
    }
}
