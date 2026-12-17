//! Jobs: work off the dispatcher thread, on the Io pool (git, disk, network) or the Cpu pool (graph layout, search).
//!
//! A job gets immutable inputs, returns the command that completes it, and reports progress through an atomic cell.
//! A job with a key replaces the previous job of the same key ("latest wins"): the old one is cancelled and its
//! completion is dropped if it still arrives (invariant I9).

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use gx_contracts::{CancelToken, GitRunner};

use crate::command::CommandRequest;
use crate::services::Services;

/// Which pool runs a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pool {
    /// Git processes, file reads, HTTP, repository scans.
    Io,
    /// Graph layout, search ranking, large diff models.
    Cpu,
}

/// Jobs with the same key replace each other.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct JobKey(pub String);

impl JobKey {
    /// A key from text such as `revisions/<repo>`.
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}

/// Progress of one job, 0 to 1000 (permille), shared with whoever shows it.
#[derive(Debug, Clone, Default)]
pub struct ProgressCell(Arc<AtomicU32>);

impl ProgressCell {
    /// Sets the progress; values above 1000 are clamped.
    pub fn set_permille(&self, value: u32) {
        self.0.store(value.min(1000), Ordering::Relaxed);
    }

    /// The last value set.
    pub fn permille(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }
}

/// What a running job can use.
pub struct JobEnv<'a> {
    /// Platform pieces registered by the composition root.
    pub services: &'a Services,
    /// The only way to run git (invariant I8). An `Arc` so a job can hand it to a `GitModule`.
    pub git: &'a Arc<dyn GitRunner>,
    /// Set when the job is replaced or the app shuts down; long work polls it.
    pub cancel: &'a CancelToken,
    /// Progress for the UI.
    pub progress: &'a ProgressCell,
}

/// The work of a job: returns the command that reports its result.
pub type JobFn = Box<dyn FnOnce(&JobEnv<'_>) -> CommandRequest + Send>;

/// A request for a job, made by a command.
pub struct JobSpec {
    /// Pool.
    pub pool: Pool,
    /// Replace-the-previous key, if any.
    pub key: Option<JobKey>,
    /// Name for logs and tests.
    pub name: &'static str,
    /// The work.
    pub run: JobFn,
}

/// Counts that let tests (and the idle check) prove "every job ends exactly once".
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct JobStats {
    /// Jobs started.
    pub spawned: usize,
    /// Completions delivered to the dispatcher.
    pub completed: usize,
    /// Completions dropped because a newer job of the same key exists.
    pub discarded: usize,
    /// Jobs whose token was cancelled before they finished.
    pub cancelled: usize,
    /// Jobs that panicked.
    pub failed: usize,
}

impl JobStats {
    /// Jobs that have ended in any way.
    pub fn ended(&self) -> usize {
        self.completed + self.discarded + self.cancelled + self.failed
    }
}

type Task = Box<dyn FnOnce() + Send>;

/// A fixed set of worker threads taking tasks from one queue.
pub(crate) struct ThreadPool {
    sender: Option<Sender<Task>>,
    workers: Vec<JoinHandle<()>>,
}

impl ThreadPool {
    pub(crate) fn new(threads: usize, name: &str) -> Self {
        let (sender, receiver) = mpsc::channel::<Task>();
        let receiver: Arc<Mutex<Receiver<Task>>> = Arc::new(Mutex::new(receiver));
        let workers = (0..threads.max(1))
            .map(|n| {
                let receiver = Arc::clone(&receiver);
                std::thread::Builder::new()
                    .name(format!("{name}-{n}"))
                    .spawn(move || loop {
                        // Take the next task; the lock is held only while waiting, never while running.
                        let task = receiver.lock().unwrap_or_else(PoisonError::into_inner).recv();
                        match task {
                            Ok(task) => task(),
                            Err(_) => return,
                        }
                    })
            })
            .filter_map(Result::ok)
            .collect();
        Self {
            sender: Some(sender),
            workers,
        }
    }

    pub(crate) fn execute(&self, task: Task) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(task);
        }
    }
}

impl Drop for ThreadPool {
    fn drop(&mut self) {
        // Closing the queue ends every worker once its current task is done.
        self.sender = None;
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}
