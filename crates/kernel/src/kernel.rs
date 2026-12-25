//! The kernel: owns the store, the registry, the pools and the inbox, and runs the one pipeline every entry point
//! shares (invariant I3): resolve, decode, policy, enabled, run, commit, effects, jobs, events, follow-ups.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gx_contracts::{CancelToken, GitRunner, Message, Origin};
use gx_platform::Clock;
use serde_json::Value;

use crate::command::{CommandMeta, CommandRequest, Ctx, Event, Registered};
use crate::error::{CommandError, InstallError};
use crate::feature::{Feature, Installer, Subscription};
use crate::i18n::I18n;
use crate::jobs::{JobEnv, JobKey, JobSpec, JobStats, Pool, ProgressCell, ThreadPool};
use crate::scheduler::{Scheduler, TimerId};
use crate::services::Services;
use crate::store::{ReadView, SessionId, Store};

/// Follow-ups (events, effects, `enqueue`) run until none is left; a chain this long is a loop.
const MAX_CHAIN: usize = 10_000;
/// A worker thread that had nothing to do for this long ends; the next job starts a new one.
const POOL_IDLE: Duration = Duration::from_secs(30);

/// What the composition root gives the kernel.
pub struct KernelConfig {
    /// Time source (a fake in tests).
    pub clock: Arc<dyn Clock>,
    /// The only way jobs run git (invariant I8).
    pub git: Arc<dyn GitRunner>,
    /// Platform pieces for jobs and effects.
    pub services: Services,
    /// Io pool size.
    pub io_threads: usize,
    /// Cpu pool size.
    pub cpu_threads: usize,
}

/// A message for the dispatcher thread.
enum InboxMsg {
    /// A request from a platform thread (watcher, askpass, single instance, native menu, control channel).
    Command(CommandRequest),
    /// A job ended.
    JobDone {
        key: Option<JobKey>,
        generation: u64,
        token: CancelToken,
        result: Result<CommandRequest, ()>,
    },
}

/// Posts requests to the dispatcher from any thread. Cloneable.
#[derive(Clone)]
pub struct InboxHandle {
    sender: Sender<InboxMsg>,
    waker: Waker,
}

/// What a post calls so an idle dispatcher looks into its inbox (the window's repaint). Set once, when the window exists.
type Waker = Arc<std::sync::OnceLock<Box<dyn Fn() + Send + Sync>>>;

/// An idle window draws no frames: without this a message waits for the next mouse move.
fn wake(waker: &Waker) {
    if let Some(wake) = waker.get() {
        wake();
    }
}

impl InboxHandle {
    /// Queues a request; it runs through the same pipeline and policy as any other (invariant I3).
    pub fn post(&self, request: CommandRequest) {
        let _ = self.sender.send(InboxMsg::Command(request));
        wake(&self.waker);
    }
}

struct RunningKey {
    generation: u64,
    token: CancelToken,
    progress: ProgressCell,
}

/// The kernel.
pub struct Kernel {
    pub(crate) store: Store,
    pub(crate) registry: HashMap<String, Registered>,
    pub(crate) subscriptions: Vec<Subscription>,
    pub(crate) contributions: BTreeMap<&'static str, Vec<Value>>,
    pub(crate) i18n: I18n,
    feature_ids: Vec<&'static str>,
    clock: Arc<dyn Clock>,
    git: Arc<dyn GitRunner>,
    services: Arc<Services>,
    io: ThreadPool,
    cpu: ThreadPool,
    inbox_tx: Sender<InboxMsg>,
    waker: Waker,
    inbox_rx: Receiver<InboxMsg>,
    scheduler: Scheduler,
    running: HashMap<JobKey, RunningKey>,
    next_generation: u64,
    stats: JobStats,
    pending_jobs: usize,
    queue: VecDeque<CommandRequest>,
    follow_up_errors: Vec<(String, CommandError)>,
}

impl Kernel {
    /// A kernel with no features.
    pub fn new(config: KernelConfig) -> Self {
        let (inbox_tx, inbox_rx) = mpsc::channel();
        Self {
            store: Store::new(),
            registry: HashMap::new(),
            subscriptions: Vec::new(),
            contributions: BTreeMap::new(),
            i18n: I18n::default(),
            feature_ids: Vec::new(),
            clock: config.clock,
            git: config.git,
            services: Arc::new(config.services),
            io: ThreadPool::new(config.io_threads, "gx-io", POOL_IDLE),
            cpu: ThreadPool::new(config.cpu_threads, "gx-cpu", POOL_IDLE),
            inbox_tx,
            waker: Waker::default(),
            inbox_rx,
            scheduler: Scheduler::default(),
            running: HashMap::new(),
            next_generation: 0,
            stats: JobStats::default(),
            pending_jobs: 0,
            queue: VecDeque::new(),
            follow_up_errors: Vec::new(),
        }
    }

    /// Installs a feature; a duplicate command, slice or feature id is an error and the kernel must not be used after it.
    pub fn install(&mut self, feature: &dyn Feature) -> Result<(), InstallError> {
        if self.feature_ids.contains(&feature.id()) {
            return Err(InstallError::DuplicateFeature(feature.id().to_owned()));
        }
        self.feature_ids.push(feature.id());
        feature.install(&mut Installer { kernel: self })
    }

    // ---- reading ----

    /// A read-only view of the store.
    pub fn view(&self) -> ReadView<'_> {
        ReadView { store: &self.store }
    }

    /// Every command id with its metadata, sorted by id.
    pub fn commands(&self) -> Vec<(String, CommandMeta)> {
        let mut all: Vec<(String, CommandMeta)> = self
            .registry
            .iter()
            .map(|(id, r)| (id.clone(), r.0.meta()))
            .collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        all
    }

    /// The metadata of one command.
    pub fn command_meta(&self, id: &str) -> Option<CommandMeta> {
        self.registry.get(id).map(|r| r.0.meta())
    }

    /// What features contributed at a point.
    pub fn contributions(&self, point: &str) -> &[Value] {
        self.contributions.get(point).map_or(&[], Vec::as_slice)
    }

    /// The message catalogue.
    pub fn i18n(&self) -> &I18n {
        &self.i18n
    }

    /// The clock reading.
    pub fn now_ms(&self) -> i64 {
        self.clock.now_ms()
    }

    /// Counts of started and ended jobs.
    pub fn job_stats(&self) -> JobStats {
        self.stats
    }

    /// Jobs that have not ended yet.
    pub fn pending_jobs(&self) -> usize {
        self.pending_jobs
    }

    /// Progress of the latest job with this key.
    pub fn job_progress(&self, key: &JobKey) -> Option<ProgressCell> {
        self.running.get(key).map(|r| r.progress.clone())
    }

    /// Errors of follow-up commands (their callers had nobody to return them to); tests read them.
    pub fn follow_up_errors(&self) -> &[(String, CommandError)] {
        &self.follow_up_errors
    }

    /// A handle platform threads use to post requests.
    pub fn inbox(&self) -> InboxHandle {
        InboxHandle {
            sender: self.inbox_tx.clone(),
            waker: Arc::clone(&self.waker),
        }
    }

    /// Sets what every post calls, handles given out before included. The first call counts.
    pub fn wake_with(&self, wake: impl Fn() + Send + Sync + 'static) {
        let _ = self.waker.set(Box::new(wake));
    }

    // ---- timers ----

    /// Runs `request` (origin `Timer`) once, `after` from now on the kernel clock.
    pub fn schedule_after(&mut self, after: Duration, request: CommandRequest) -> TimerId {
        let after_ms = i64::try_from(after.as_millis()).unwrap_or(i64::MAX);
        self.scheduler
            .schedule(self.clock.now_ms(), after_ms, None, request)
    }

    /// Runs `request` (origin `Timer`) every `every`.
    pub fn schedule_every(&mut self, every: Duration, request: CommandRequest) -> TimerId {
        let every_ms = i64::try_from(every.as_millis()).unwrap_or(i64::MAX);
        self.scheduler
            .schedule(self.clock.now_ms(), every_ms, Some(every_ms), request)
    }

    /// Cancels a timer.
    pub fn cancel_timer(&mut self, id: TimerId) -> bool {
        self.scheduler.cancel(id)
    }

    /// Timers that are waiting.
    pub fn timer_count(&self) -> usize {
        self.scheduler.len()
    }

    /// When the next timer is due, so the app can sleep until then (an idle app has no other wake-up).
    pub fn next_timer_due_ms(&self) -> Option<i64> {
        self.scheduler.next_due_ms()
    }

    /// Runs every timer that is due now.
    pub fn run_due_timers(&mut self) -> usize {
        let due = self.scheduler.take_due(self.clock.now_ms());
        let count = due.len();
        for mut request in due {
            request.origin = Origin::Timer;
            self.queue.push_back(request);
        }
        self.drain();
        count
    }

    // ---- running commands ----

    /// Runs one request through the pipeline, then every follow-up it caused. Returns the request's own result.
    pub fn dispatch(&mut self, request: CommandRequest) -> Result<Value, CommandError> {
        let result = self.dispatch_one(request);
        self.drain();
        result
    }

    /// Takes everything posted to the inbox and runs it; returns how many messages were handled.
    pub fn process_inbox(&mut self) -> usize {
        let mut handled = 0;
        while let Ok(message) = self.inbox_rx.try_recv() {
            self.handle_inbox(message);
            handled += 1;
        }
        handled
    }

    /// Processes the inbox and due timers until no job is pending and nothing is waiting, or `timeout` passes.
    /// Returns true when the kernel is settled. Tests use it; the app's frame loop calls `process_inbox`.
    pub fn settle(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            self.process_inbox();
            self.run_due_timers();
            if self.pending_jobs == 0 && self.queue.is_empty() {
                // One more look: a message may have arrived while the last one ran.
                if self.process_inbox() == 0 {
                    return true;
                }
                continue;
            }
            let now = Instant::now();
            if now >= deadline {
                return false;
            }
            match self
                .inbox_rx
                .recv_timeout((deadline - now).min(Duration::from_millis(5)))
            {
                Ok(message) => self.handle_inbox(message),
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {}
            }
        }
    }

    fn handle_inbox(&mut self, message: InboxMsg) {
        match message {
            InboxMsg::Command(request) => {
                self.queue.push_back(request);
                self.drain();
            }
            InboxMsg::JobDone {
                key,
                generation,
                token,
                result,
            } => {
                self.pending_jobs = self.pending_jobs.saturating_sub(1);
                // Exactly one ending per job (I9): failed, cancelled, discarded (outdated) or completed.
                let Ok(request) = result else {
                    self.stats.failed += 1;
                    self.forget_if_latest(key.as_ref(), generation);
                    return;
                };
                if token.is_cancelled() {
                    self.stats.cancelled += 1;
                    self.forget_if_latest(key.as_ref(), generation);
                    return;
                }
                if let Some(key) = &key {
                    let is_latest = self.running.get(key).is_some_and(|r| r.generation == generation);
                    if !is_latest {
                        self.stats.discarded += 1;
                        return;
                    }
                    self.running.remove(key);
                }
                self.stats.completed += 1;
                let mut request = request;
                request.origin = Origin::Job;
                self.queue.push_back(request);
                self.drain();
            }
        }
    }

    fn forget_if_latest(&mut self, key: Option<&JobKey>, generation: u64) {
        if let Some(key) = key {
            if self.running.get(key).is_some_and(|r| r.generation == generation) {
                self.running.remove(key);
            }
        }
    }

    /// Runs queued follow-ups until none is left (bounded: a longer chain is a loop and is dropped).
    fn drain(&mut self) {
        let mut ran = 0usize;
        while let Some(request) = self.queue.pop_front() {
            ran += 1;
            if ran > MAX_CHAIN {
                self.queue.clear();
                self.follow_up_errors.push((
                    request.id,
                    CommandError::Internal("follow-up chain too long".into()),
                ));
                return;
            }
            let id = request.id.clone();
            if let Err(error) = self.dispatch_one(request) {
                self.follow_up_errors.push((id, error));
            }
        }
    }

    /// The pipeline for one request.
    fn dispatch_one(&mut self, request: CommandRequest) -> Result<Value, CommandError> {
        // 1. Resolve.
        let Some(registered) = self.registry.get(&request.id).cloned() else {
            return Err(CommandError::Unknown(request.id));
        };
        let command = registered.0;
        let meta = command.meta();
        // 2. Policy: the origin may run it.
        if !meta.origins.is_empty() && !meta.origins.contains(&request.origin) {
            return Err(CommandError::Forbidden);
        }
        // 3. Decode the parameters.
        let params = command.decode(&request.params)?;
        // 4. Target repository: the request's own, or the active one.
        let repo = request.repo.or(self.store.active);
        if meta.repo_scoped && !repo.is_some_and(|id| self.store.sessions.contains_key(&id)) {
            return Err(CommandError::Disabled(Message::new("error.noRepository")));
        }
        // 5. Enabled (RepoState gating lives here).
        command
            .enabled(&ReadView { store: &self.store }, repo, params.as_ref())
            .map_err(CommandError::Disabled)?;
        // 6. Run on the store, recording what to do afterwards; a failure undoes everything (I2).
        let now = self.clock.now_ms();
        let mut ctx = Ctx::new(&mut self.store, request.origin, repo, now);
        let output = match command.run(&mut ctx, params) {
            Ok(output) => output,
            Err(error) => {
                ctx.rollback();
                return Err(error);
            }
        };
        let outbox = ctx.into_outbox();
        // 7. Commit.
        self.store.version += 1;
        // 8. Effects, in the order recorded; each may name a command that reports its result.
        for effect in outbox.effects {
            if let Some(follow_up) = (effect.run)(&self.services) {
                self.queue.push_back(follow_up);
            }
        }
        // 9. Jobs start after the commit.
        for job in outbox.jobs {
            self.start_job(job);
        }
        // 9b. Timers the command set or cancelled, in the order it asked.
        for op in outbox.timers {
            match op {
                crate::command::TimerOp::Set {
                    key,
                    after_ms,
                    every_ms,
                    request,
                } => {
                    let now = self.clock.now_ms();
                    self.scheduler
                        .schedule_keyed(&key, now, after_ms, every_ms, request);
                }
                crate::command::TimerOp::Cancel { key } => {
                    self.scheduler.cancel_key(&key);
                }
            }
        }
        // 10. Events, in install order of their handlers.
        for event in &outbox.events {
            self.deliver(event);
        }
        // 11. Follow-ups the command asked for.
        self.queue.extend(outbox.follow_ups);
        Ok(output)
    }

    fn deliver(&mut self, event: &Event) {
        let view = ReadView { store: &self.store };
        let mut requests: Vec<CommandRequest> = Vec::new();
        for subscription in self.subscriptions.iter().filter(|s| s.event == event.name) {
            requests.extend((subscription.handler)(&view, event));
        }
        for mut request in requests {
            request.origin = Origin::Event;
            if request.repo.is_none() {
                request.repo = event.repo;
            }
            self.queue.push_back(request);
        }
    }

    fn start_job(&mut self, job: JobSpec) {
        self.stats.spawned += 1;
        self.pending_jobs += 1;
        self.next_generation += 1;
        let generation = self.next_generation;
        let token = CancelToken::new();
        let progress = ProgressCell::default();
        // Latest wins: a job with a key cancels the previous one of that key.
        if let Some(key) = &job.key {
            if let Some(previous) = self.running.insert(
                key.clone(),
                RunningKey {
                    generation,
                    token: token.clone(),
                    progress: progress.clone(),
                },
            ) {
                previous.token.cancel();
            }
        }
        let sender = self.inbox_tx.clone();
        let waker = Arc::clone(&self.waker);
        let services = Arc::clone(&self.services);
        let git = Arc::clone(&self.git);
        let key = job.key.clone();
        let work = job.run;
        let task = move || {
            let env = JobEnv {
                services: &services,
                git: &git,
                cancel: &token,
                progress: &progress,
            };
            // A panicking job must still end exactly once.
            let result = catch_unwind(AssertUnwindSafe(|| work(&env))).map_err(|_| ());
            let _ = sender.send(InboxMsg::JobDone {
                key,
                generation,
                token: token.clone(),
                result,
            });
            // The result is in the inbox now, so the frame that this asks for shows it.
            wake(&waker);
        };
        match job.pool {
            Pool::Io => self.io.execute(Box::new(task)),
            Pool::Cpu => self.cpu.execute(Box::new(task)),
        }
    }

    /// Cancels every running job (shutdown).
    pub fn cancel_all_jobs(&mut self) {
        for running in self.running.values() {
            running.token.cancel();
        }
    }

    /// The sessions of the store, for tests and the shell.
    pub fn sessions(&self) -> Vec<SessionId> {
        self.view().sessions()
    }
}
