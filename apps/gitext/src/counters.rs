//! Counters behind `app.metrics` (e2e builds only, RES-M3). Names and numbers; no repository content.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use gx_contracts::{
    CancelToken, ExitStatus, GitOutput, GitRequest, GitRunError, GitRunner, GitRunnerInfo, GitStream,
};
use gx_feature_status::RepoWatchHost;

/// How many frames the frame-time figure looks back: four seconds at 60 a second.
const FRAMES: usize = 240;

/// What is counted outside the kernel's state. Clones share the numbers.
#[derive(Clone, Default)]
pub struct Counters {
    started: Arc<AtomicU64>,
    running: Arc<AtomicU64>,
    fallbacks: Arc<AtomicU64>,
    pub watches: Option<RepoWatchHost>,
}

impl Counters {
    /// Processor time of the newest frames, in milliseconds → the value 95 % of them stay under.
    pub fn p95(times: &VecDeque<f32>) -> f64 {
        let mut sorted: Vec<f32> = times.iter().copied().collect();
        sorted.sort_by(f32::total_cmp);
        let rank = (sorted.len() * 95).div_ceil(100).max(1) - 1;
        sorted.get(rank).copied().map_or(0.0, f64::from)
    }

    /// Adds a frame's time and forgets the oldest one.
    pub fn frame(times: &mut VecDeque<f32>, seconds: Option<f32>) {
        times.extend(seconds.map(|s| s * 1000.0));
        while times.len() > FRAMES {
            times.pop_front();
        }
    }

    /// Called when a watch falls back to polling.
    pub fn on_fallback(&self) -> gx_platform::OnFallback {
        let fallbacks = Arc::clone(&self.fallbacks);
        Arc::new(move |_part: &str| {
            fallbacks.fetch_add(1, Ordering::Relaxed);
        })
    }

    /// The numbers by name, each present from the start.
    pub fn numbers(&self) -> [(&'static str, u64); 4] {
        let read = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
        [
            ("git_processes_started", read(&self.started)),
            ("git_processes_running", read(&self.running)),
            ("watcher_fallbacks", read(&self.fallbacks)),
            (
                "watchers_running",
                self.watches.as_ref().map_or(0, |host| host.count() as u64),
            ),
        ]
    }

    /// Counts one git process while `work` runs it.
    fn count<T>(&self, work: impl FnOnce() -> T) -> T {
        self.started.fetch_add(1, Ordering::Relaxed);
        self.running.fetch_add(1, Ordering::Relaxed);
        let done = work();
        self.running.fetch_sub(1, Ordering::Relaxed);
        done
    }
}

/// The real runner with every process counted. It sits below the Command log, so the two count on their own.
pub struct CountingGitRunner<R> {
    pub inner: R,
    pub counters: Counters,
}

impl<R: GitRunner> GitRunner for CountingGitRunner<R> {
    fn run(&self, req: &GitRequest, cancel: &CancelToken) -> Result<GitOutput, GitRunError> {
        self.counters.count(|| self.inner.run(req, cancel))
    }

    fn stream(
        &self,
        req: &GitRequest,
        cancel: &CancelToken,
        sink: GitStream<'_>,
    ) -> Result<ExitStatus, GitRunError> {
        self.counters.count(|| self.inner.stream(req, cancel, sink))
    }

    fn info(&self) -> GitRunnerInfo {
        self.inner.info()
    }
}
