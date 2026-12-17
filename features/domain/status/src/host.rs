//! The service that owns the OS watchers of the open repositories (the `status` feature only asks it).
//!
//! A watch reports from its own thread, so it needs a way into the dispatcher: the composition root binds the
//! kernel's inbox once ([`RepoWatchHost::bind`]); until then watches report nowhere (nothing is lost that mattered:
//! no repository can have been opened before the kernel exists). Everything a watch reports is posted as the
//! command `status.touched` with origin `Watch`, so it meets the same policy as any other request (I3).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use gx_contracts::Origin;
use gx_kernel::{CommandRequest, InboxHandle, SessionId};
use gx_platform::{LoadIgnoredFolders, OnRepoChange, RepoWatch, RepoWatchStarter};
use serde_json::json;

use crate::COMMAND_TOUCHED;

/// What the host shares between its clones.
struct Inner {
    starter: RepoWatchStarter,
    inbox: Mutex<Option<InboxHandle>>,
    watches: Mutex<HashMap<u64, RepoWatch>>,
    window_visible: Mutex<bool>,
}

/// The watchers of every open repository. Cheap to clone; register one in the kernel's services.
#[derive(Clone)]
pub struct RepoWatchHost {
    inner: Arc<Inner>,
}

impl RepoWatchHost {
    /// A host that starts watches with `starter` (the real one is [`gx_platform::native_repo_watch_starter`]).
    pub fn new(starter: RepoWatchStarter) -> Self {
        Self {
            inner: Arc::new(Inner {
                starter,
                inbox: Mutex::new(None),
                watches: Mutex::new(HashMap::new()),
                window_visible: Mutex::new(true),
            }),
        }
    }

    /// Gives the host the way into the dispatcher (call once, right after the kernel is built).
    pub fn bind(&self, inbox: InboxHandle) {
        *self.inner.inbox.lock().unwrap_or_else(PoisonError::into_inner) = Some(inbox);
    }

    /// Starts watching `session`'s folder (replacing a watch that already exists for it).
    pub fn start(&self, session: SessionId, working_dir: &std::path::Path, load_ignored: LoadIgnoredFolders) {
        // 1. Whatever the watch sees is posted as `status.touched` for that session.
        let inner = Arc::clone(&self.inner);
        let on_change: OnRepoChange = Arc::new(move |reason| {
            let inbox = inner.inbox.lock().unwrap_or_else(PoisonError::into_inner).clone();
            if let Some(inbox) = inbox {
                inbox.post(
                    CommandRequest::new(COMMAND_TOUCHED, Origin::Watch)
                        .with_params(json!({ "reason": reason }))
                        .on_repo(session),
                );
            }
        });
        let watch = (self.inner.starter)(working_dir, load_ignored, on_change);
        // 2. A new watch starts with the window state the app has now.
        watch.set_window_visible(
            *self
                .inner
                .window_visible
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        // 3. Stored; an older watch for the same session is stopped (dropped).
        let old = self
            .inner
            .watches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(session.0, watch);
        if let Some(old) = old {
            old.stop();
        }
    }

    /// Stops and forgets the watch of `session`.
    pub fn stop(&self, session: SessionId) {
        let watch = self
            .inner
            .watches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&session.0);
        if let Some(watch) = watch {
            watch.stop();
        }
    }

    /// Looks at the repository now (window focus, wake from sleep); the findings arrive as `status.touched`.
    pub fn check_now(&self, session: SessionId) -> bool {
        let watches = self.inner.watches.lock().unwrap_or_else(PoisonError::into_inner);
        watches.get(&session.0).is_some_and(RepoWatch::check_now)
    }

    /// Tells every watch (and every later one) whether a window is visible: fallback polls sleep while none is.
    pub fn set_window_visible(&self, visible: bool) {
        *self
            .inner
            .window_visible
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = visible;
        for watch in self
            .inner
            .watches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
        {
            watch.set_window_visible(visible);
        }
    }

    /// How many repositories are watched.
    pub fn count(&self) -> usize {
        self.inner
            .watches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }
}
