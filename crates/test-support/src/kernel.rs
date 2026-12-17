//! The test kernel (P3-01): a kernel with the chosen features, a fake clock and a recording `GitRunner` over real git.
//! Tests run commands, wait until settled and check both the store and the real repository.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use gx_contracts::{
    CancelToken, ExitStatus, GitOutput, GitRequest, GitRunError, GitRunner, GitRunnerInfo, GitStream, Origin,
};
use gx_kernel::{CommandError, CommandRequest, Feature, Kernel, KernelConfig, Services};
use gx_platform::Clock;
use serde_json::Value;

use crate::ProcessGitRunner;

/// A clock tests move by hand.
#[derive(Debug, Default)]
pub struct FakeClock(AtomicI64);

impl FakeClock {
    /// Starts at `start_ms`.
    pub fn new(start_ms: i64) -> Self {
        Self(AtomicI64::new(start_ms))
    }

    /// Moves time forward.
    pub fn advance(&self, ms: i64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Clock for FakeClock {
    fn now_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// Wraps a runner and remembers every argv it was asked to run: the tests compare the call order with `$SRC`'s.
pub struct RecordingRunner {
    inner: Arc<dyn GitRunner>,
    calls: Mutex<Vec<Vec<String>>>,
}

impl RecordingRunner {
    /// Wraps `inner`.
    pub fn new(inner: Arc<dyn GitRunner>) -> Self {
        Self {
            inner,
            calls: Mutex::new(Vec::new()),
        }
    }

    /// Every argv so far, in call order, as text.
    pub fn calls(&self) -> Vec<Vec<String>> {
        self.calls.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn record(&self, request: &GitRequest) {
        let argv = request
            .argv
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(argv);
    }
}

impl GitRunner for RecordingRunner {
    fn run(&self, req: &GitRequest, cancel: &CancelToken) -> Result<GitOutput, GitRunError> {
        self.record(req);
        self.inner.run(req, cancel)
    }

    fn stream(
        &self,
        req: &GitRequest,
        cancel: &CancelToken,
        sink: GitStream<'_>,
    ) -> Result<ExitStatus, GitRunError> {
        self.record(req);
        self.inner.stream(req, cancel, sink)
    }

    fn info(&self) -> GitRunnerInfo {
        self.inner.info()
    }
}

/// Builds a [`TestKernel`].
pub struct TestKernelBuilder {
    features: Vec<Box<dyn Feature>>,
    git: Option<Arc<dyn GitRunner>>,
    services: Services,
    io_threads: usize,
}

impl TestKernelBuilder {
    /// Installs this feature (in call order).
    #[must_use]
    pub fn feature(mut self, feature: impl Feature) -> Self {
        self.features.push(Box::new(feature));
        self
    }

    /// Uses this runner underneath the recorder instead of real git.
    #[must_use]
    pub fn git(mut self, runner: Arc<dyn GitRunner>) -> Self {
        self.git = Some(runner);
        self
    }

    /// Registers a platform piece for jobs and effects.
    #[must_use]
    pub fn service<T: Clone + Send + Sync + 'static>(mut self, value: T) -> Self {
        self.services.insert(value);
        self
    }

    /// Size of the Io pool (default 4).
    #[must_use]
    pub fn io_threads(mut self, threads: usize) -> Self {
        self.io_threads = threads;
        self
    }

    /// Builds the kernel; a feature that fails to install is a test bug and reported as an error.
    pub fn build(self) -> Result<TestKernel, gx_kernel::InstallError> {
        let clock = Arc::new(FakeClock::new(1_700_000_000_000));
        let inner = self.git.unwrap_or_else(|| Arc::new(ProcessGitRunner));
        let runner = Arc::new(RecordingRunner::new(inner));
        let mut kernel = Kernel::new(KernelConfig {
            clock: clock.clone(),
            git: runner.clone(),
            services: self.services,
            io_threads: self.io_threads,
            cpu_threads: 2,
        });
        for feature in &self.features {
            kernel.install(feature.as_ref())?;
        }
        Ok(TestKernel {
            kernel,
            clock,
            runner,
        })
    }
}

/// A kernel wired for tests.
pub struct TestKernel {
    /// The kernel under test.
    pub kernel: Kernel,
    /// Its clock.
    pub clock: Arc<FakeClock>,
    /// Records every git call jobs make.
    pub runner: Arc<RecordingRunner>,
}

impl TestKernel {
    /// Starts a builder.
    pub fn builder() -> TestKernelBuilder {
        TestKernelBuilder {
            features: Vec::new(),
            git: None,
            services: Services::new(),
            io_threads: 4,
        }
    }

    /// Runs a command as if the user did it (origin `Ui`), then everything it caused, and waits until settled.
    pub fn run(&mut self, id: &str, params: Value) -> Result<Value, CommandError> {
        self.run_as(Origin::Ui, id, params)
    }

    /// Runs a command from a given origin.
    pub fn run_as(&mut self, origin: Origin, id: &str, params: Value) -> Result<Value, CommandError> {
        let result = self
            .kernel
            .dispatch(CommandRequest::new(id, origin).with_params(params));
        self.settle();
        result
    }

    /// Waits (up to 10 s) until no job is pending and the inbox is empty; panics are not hidden: returns false on timeout.
    pub fn settle(&mut self) -> bool {
        self.kernel.settle(Duration::from_secs(10))
    }
}
