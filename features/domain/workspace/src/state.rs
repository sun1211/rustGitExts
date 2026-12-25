//! The workspace feature's state and the selectors the UI and other features read.

use gx_contracts::RepoSessionInfo;
use gx_kernel::{ReadView, SessionId, Slice};

use crate::parking::Parking;

/// Why the last `workspace.open` failed (the UI shows the translated key).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenFailure {
    /// The folder that was asked for.
    pub path: String,
    /// Catalogue key: `workspace.folderMissing` or `workspace.notARepository`.
    pub key: String,
}

/// One repository found by a scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundRepo {
    /// Folder of the repository.
    pub path: String,
    /// Its name.
    pub name: String,
}

/// The last scan of a folder for repositories.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScanView {
    /// The folder that was searched.
    pub root: String,
    /// What was found, sorted by name.
    pub repositories: Vec<FoundRepo>,
    /// `results`, `folders` or `time` when a limit ended the walk early (the list may be incomplete).
    pub truncated_by: Option<String>,
    /// Folders read.
    pub folders_visited: usize,
    /// True while a scan runs.
    pub running: bool,
}

/// What the Dashboard needs to draw its rows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DashboardView {
    /// The home folder (shown as `~`).
    pub home: String,
    /// Folders that no longer exist.
    pub missing: Vec<String>,
    /// Current branch of each folder that has one (a detached HEAD or a non-repository is left out).
    pub branches: Vec<(String, String)>,
}

/// The outcome of the last `git init`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitView {
    /// The folder that was initialised.
    pub path: String,
    /// Redacted reason when it failed.
    pub error: Option<String>,
}

/// The workspace state (app scope; the sessions themselves are kernel sessions with a `RepoSessionInfo`).
#[derive(Clone)]
pub struct WorkspaceState {
    pub(crate) parking: Parking,
    /// Counts what the person chose to look at (a repository, the Dashboard): an open that ends after a later choice stays behind it.
    pub(crate) choice: u64,
    pub(crate) last_error: Option<OpenFailure>,
    /// How many opens were refused so far (a screen tells the person once per refusal, also for the same folder).
    pub(crate) failures: u64,
    pub(crate) scan: Option<ScanView>,
    /// How many scans were answered so far: a screen that asked for one waits until this grows, so the answer to an older scan of the
    /// same folder is not taken for its own.
    pub(crate) scans_finished: u64,
    pub(crate) dashboard: Option<DashboardView>,
    pub(crate) init: Option<InitView>,
}

impl Slice for WorkspaceState {}

impl WorkspaceState {
    /// The last open failure; cleared by the next successful open.
    pub fn last_error(&self) -> Option<&OpenFailure> {
        self.last_error.as_ref()
    }
    /// The number of refused opens since the app started.
    pub fn open_failures(&self) -> u64 {
        self.failures
    }
    /// The last scan.
    pub fn scan(&self) -> Option<&ScanView> {
        self.scan.as_ref()
    }
    /// The number of scans that were answered since the app started (a cancelled one, replaced by a newer scan, is not counted).
    pub fn scans_finished(&self) -> u64 {
        self.scans_finished
    }
    /// The last Dashboard lookup.
    pub fn dashboard(&self) -> Option<&DashboardView> {
        self.dashboard.as_ref()
    }
    /// The last `git init`.
    pub fn init(&self) -> Option<&InitView> {
        self.init.as_ref()
    }
    /// True when the session's streams or index were released in the background or while idle.
    pub fn is_released(&self, id: SessionId) -> bool {
        self.parking.is_released(id)
    }
}

/// Every open repository with its folder, oldest first (the multi-repo sidebar's row list).
pub fn list_open(view: &ReadView<'_>) -> Vec<(SessionId, String)> {
    view.sessions()
        .into_iter()
        .filter_map(|id| {
            view.session::<RepoSessionInfo>(id)
                .map(|info| (id, info.working_dir.clone()))
        })
        .collect()
}

/// The open session of `path`, whether or not it is the current one.
pub fn find_session(view: &ReadView<'_>, path: &str) -> Option<SessionId> {
    list_open(view)
        .into_iter()
        .find(|(_, p)| p == path)
        .map(|(id, _)| id)
}

/// The folder of the current repository (`None` on the Dashboard).
pub fn current_path(view: &ReadView<'_>) -> Option<String> {
    let id = view.active_session()?;
    view.session::<RepoSessionInfo>(id)
        .map(|info| info.working_dir.clone())
}
