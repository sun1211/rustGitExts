//! A [`GitRunner`] whose git is still being looked for: the search runs four short processes one after the other, and the first frame needs
//! none of them (RES-S1). The first call that needs git waits for the answer.

use std::sync::{Arc, OnceLock};

use gx_contracts::{
    CancelToken, ExitStatus, GitOutput, GitRequest, GitRunError, GitRunner, GitRunnerInfo, GitStream,
};

use crate::StdGitRunner;

/// What the search and its readers share.
#[derive(Default)]
struct Search {
    /// Set once: the runner, or `None` when this machine has no git.
    found: OnceLock<Option<StdGitRunner>>,
    /// Called when the search has ended.
    ended: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

/// Runs git as soon as it is found.
#[derive(Clone)]
pub struct LateGitRunner {
    search: Arc<Search>,
}

impl LateGitRunner {
    /// Starts `discover` on a thread of its own and returns at once.
    pub fn start(discover: impl FnOnce() -> Option<StdGitRunner> + Send + 'static) -> Self {
        let search = Arc::new(Search::default());
        let of_thread = Arc::clone(&search);
        std::thread::spawn(move || {
            // 1. A search that panics must not leave every git call waiting for ever: it counts as "no git".
            let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(discover)).unwrap_or(None);
            let _ = of_thread.found.set(found);
            // 2. Only now, so whoever is told finds the answer.
            if let Some(ended) = of_thread.ended.get() {
                ended();
            }
        });
        Self { search }
    }

    /// Calls `tell` when the search has ended, at once when it already has (then possibly twice). The first call counts.
    pub fn when_ended(&self, tell: impl Fn() + Send + Sync + 'static) {
        let _ = self.search.ended.set(Box::new(tell));
        // The thread may have ended just before the line above, and then told nobody.
        if self.search.found.get().is_some() {
            if let Some(ended) = self.search.ended.get() {
                ended();
            }
        }
    }

    /// True once it is known that this machine has no git; does not wait.
    pub fn is_missing(&self) -> bool {
        matches!(self.search.found.get(), Some(None))
    }

    /// Waits for the end of the search; true when there is a git.
    pub fn wait(&self) -> bool {
        self.search.found.wait().is_some()
    }

    fn git(&self) -> Result<&StdGitRunner, GitRunError> {
        let found = self.search.found.wait().as_ref();
        found.ok_or_else(|| GitRunError::Spawn("git was not found".to_owned()))
    }
}

impl GitRunner for LateGitRunner {
    fn run(&self, request: &GitRequest, cancel: &CancelToken) -> Result<GitOutput, GitRunError> {
        self.git()?.run(request, cancel)
    }

    fn stream(
        &self,
        request: &GitRequest,
        cancel: &CancelToken,
        sink: GitStream<'_>,
    ) -> Result<ExitStatus, GitRunError> {
        self.git()?.stream(request, cancel, sink)
    }

    fn info(&self) -> GitRunnerInfo {
        self.git().map_or_else(
            |_| GitRunnerInfo {
                git_version: String::new(),
            },
            GitRunner::info,
        )
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    const PROBE: Duration = Duration::from_millis(200);

    fn version_request() -> GitRequest {
        GitRequest {
            argv: vec!["--version".into()],
            cwd: std::env::temp_dir(),
            ..Default::default()
        }
    }

    // Spec (RES-S1): the start goes on while git is looked for, and a command that needs git waits for the end of it.
    #[test]
    fn a_command_that_needs_git_waits_for_the_probe() {
        let started = Instant::now();
        let git = LateGitRunner::start(|| {
            std::thread::sleep(PROBE);
            Some(StdGitRunner::new("git", "git version 9", Vec::new()))
        });
        assert!(started.elapsed() < PROBE, "the start waited for the search");
        assert!(!git.is_missing(), "not known yet is not missing");
        let out = git.run(&version_request(), &CancelToken::new()).unwrap();
        assert!(started.elapsed() >= PROBE);
        assert!(out.stdout.starts_with(b"git version"));
        assert_eq!(git.info().git_version, "git version 9");
    }

    #[test]
    fn without_git_every_call_fails_and_nobody_waits_for_ever() {
        for discover in [|| None, || panic!("on purpose")] {
            let git = LateGitRunner::start(discover);
            assert!(!git.wait());
            assert!(git.is_missing());
            let failed = git.run(&version_request(), &CancelToken::new());
            assert!(matches!(failed, Err(GitRunError::Spawn(_))));
        }
    }

    #[test]
    fn the_end_of_the_search_is_told_before_and_after_it() {
        for already_ended in [false, true] {
            let (go, wait) = mpsc::channel::<()>();
            let git = LateGitRunner::start(move || {
                let _ = wait.recv();
                None
            });
            if already_ended {
                go.send(()).unwrap();
                git.wait();
            }
            let (told, end) = mpsc::channel();
            let told = std::sync::Mutex::new(told);
            let look = git.clone();
            git.when_ended(move || {
                let _ = told.lock().unwrap().send(look.is_missing());
            });
            let _ = go.send(());
            assert_eq!(end.recv_timeout(Duration::from_secs(5)), Ok(true));
        }
    }
}
