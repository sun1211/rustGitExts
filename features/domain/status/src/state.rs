//! The per-repository status state.

use gx_git_model::models::repo_state::RepoState;
use gx_git_model::models::status::GitItemStatus;
use gx_kernel::Slice;
use gx_repo_model::reasons::RepoChangedReason;

/// What the last read of the status found.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusSnapshot {
    /// The changed files.
    pub files: Vec<GitItemStatus>,
    /// When the read started (the kernel clock, milliseconds).
    pub refreshed_at: i64,
}

/// Status and change-notification state of one repository session.
#[derive(Debug, Clone, Default)]
pub struct StatusState {
    pub(crate) snapshot: Option<StatusSnapshot>,
    pub(crate) last_error: Option<String>,
    /// The reason waiting for its debounce.
    pub(crate) pending: Option<RepoChangedReason>,
    /// The tab is in the background: changes are held, not announced.
    pub(crate) paused: bool,
    /// The strongest reason seen while paused.
    pub(crate) held: Option<RepoChangedReason>,
    /// True once the OS watchers of this repository are open.
    pub(crate) watching: bool,
    /// Merge, rebase, ... as of the last read.
    pub(crate) repo_state: Option<RepoState>,
    /// The checked-out branch as of the last read (`None`: detached or unknown).
    pub(crate) branch: Option<String>,
    /// A full read was asked for and has not answered yet.
    pub(crate) owes_full: bool,
}

impl Slice for StatusState {}

impl StatusState {
    /// The last good snapshot (none before the first read).
    pub fn snapshot(&self) -> Option<&StatusSnapshot> {
        self.snapshot.as_ref()
    }
    /// Why the last read failed; cleared by the next good read.
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }
    /// True while a tab's changes are held (it is in the background).
    pub fn is_paused(&self) -> bool {
        self.paused
    }
    /// The reason waiting for the end of the debounce.
    pub fn pending(&self) -> Option<RepoChangedReason> {
        self.pending
    }
    /// The strongest reason held while paused.
    pub fn held(&self) -> Option<RepoChangedReason> {
        self.held
    }
    /// Merge, rebase, ... as of the last read.
    pub fn repo_state(&self) -> Option<RepoState> {
        self.repo_state
    }
    /// The checked-out branch as of the last read.
    pub fn branch(&self) -> Option<&str> {
        self.branch.as_deref()
    }
    /// True once the OS watchers are open.
    pub fn is_watching(&self) -> bool {
        self.watching
    }
}
