//! Performance marks (`GITEXT_PERF_LOG`, ARCHITECTURE §15): when each phase of a start and of an open was reached.
//! A line is a fixed name and the system time in milliseconds; no path, title, setting or repository content is ever written.

use std::fs::File;
use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use gx_feature_files::{FilesState, Request};
use gx_feature_revisions::RevisionsState;
use gx_feature_status::StatusState;
use gx_kernel::{ReadView, SessionId};

static LOG: OnceLock<Option<Mutex<File>>> = OnceLock::new();

/// The file of the marks; `None` when the variable is not set, which costs one read of the lock per mark.
fn log() -> Option<&'static Mutex<File>> {
    LOG.get_or_init(|| {
        let path = std::env::var_os("GITEXT_PERF_LOG").filter(|path| !path.is_empty())?;
        // A file that cannot be written turns the marks off; it must not keep the app from starting.
        // Appended: a second launch with the same variable must not empty the running app's file.
        let file = File::options().create(true).append(true).open(path);
        file.ok().map(Mutex::new)
    })
    .as_ref()
}

/// Writes one mark. The name is fixed in the code, so nothing of the person's can get into the file.
pub fn mark(name: &'static str) {
    let Some(mut file) = log().and_then(|file| file.lock().ok()) else {
        return;
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let _ = writeln!(file, "{name} {:.3}", now.as_secs_f64() * 1000.0);
}

/// Watches what the window has shown, for the marks that belong to a frame and not to a line of code.
#[derive(Default)]
pub struct Watch {
    drawn: bool,
    session: Option<SessionId>,
    rows: bool,
    status: bool,
    diff: Option<Request>,
}

impl Watch {
    /// The end of a frame: writes the marks of what this frame showed for the first time.
    pub fn frame(&mut self, view: &ReadView<'_>) {
        if log().is_none() {
            return;
        }
        if !std::mem::replace(&mut self.drawn, true) {
            mark("first_frame");
        }
        // 1. Another repository starts its own marks.
        let session = view.active_session();
        if session != self.session {
            *self = Self {
                drawn: true,
                session,
                ..Self::default()
            };
            if session.is_some() {
                mark("repo_opened");
            }
        }
        let Some(session) = session else {
            return;
        };
        // 2. Its first rows and its first status, once each.
        let page = view
            .session::<RevisionsState>(session)
            .and_then(|state| state.page());
        if page.is_some() && !std::mem::replace(&mut self.rows, true) {
            mark("first_rows");
        }
        let status = view
            .session::<StatusState>(session)
            .and_then(|state| state.snapshot());
        if status.is_some() && !std::mem::replace(&mut self.status, true) {
            mark("status_ready");
        }
        // 3. Every new diff.
        let files = view.session::<FilesState>(session);
        let diff = files.and_then(|state| {
            ["commitFileDiff", "fileDiff", "diffBetween"]
                .into_iter()
                .filter_map(|kind| state.answer(kind))
                .find(|answer| answer.result.is_ok())
        });
        if let Some(diff) = diff.filter(|answer| self.diff.as_ref() != Some(&answer.request)) {
            self.diff = Some(diff.request.clone());
            mark("diff_ready");
        }
    }
}
