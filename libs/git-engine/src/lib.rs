//! L1 library `git-engine`: runs `GitCommand`s through the contracts `GitRunner` and turns the output into
//! `git-model` values (architect §4.3). Synchronous: callers run it on an Io-pool thread (SD3: no async runtime).
//! Ported: $SRC packages/core/src/git/{module,execution,log-stream,read-slots}.ts.

pub mod engine;
pub mod execution;
pub mod log_stream;
pub mod module;
pub mod read_slots;

pub use engine::{
    BlameRequest, CliGitRepository, DiffRequest, DiffResult, EngineCapabilities, EngineCapabilityLevel,
    EngineFeature, GitRepository, OperationResult, OperationResultKind, OperationSink,
};
pub use execution::{run_git, CommandCache, RunGitOptions, RunGitResult};
pub use log_stream::{GitLogStream, RevisionStream};
pub use module::{ExecuteOptions, GitModule};
pub use read_slots::{ReadPermit, ReadPriority, ReadSlots, MAX_BACKGROUND_READS};

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Locks a mutex and keeps going if another thread panicked while holding it: every guarded value here is plain
/// data that stays consistent between statements, and a poisoned lock must not take the whole repository down.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
