//! Jobs: work off the dispatcher thread, on the Io pool (git, disk, network) or the Cpu pool (graph layout, search).
//!
//! A job gets immutable inputs, returns the command that completes it, and reports progress through an atomic cell.
//! A job with a key replaces the previous job of the same key ("latest wins"): the old one is cancelled and its
//! completion is dropped if it still arrives (invariant I9).

use std::collections::VecDeque;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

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

/// What the workers share.
struct Queue {
    tasks: VecDeque<Task>,
    /// Which of the pool's places have a running thread; a thread is named after its place.
    places: Vec<bool>,
    /// Workers that wait for a task.
    waiting: usize,
    closed: bool,
}

struct Shared {
    queue: Mutex<Queue>,
    changed: Condvar,
    /// How long a worker waits for a task before it ends.
    idle: Duration,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The life of the worker at `place`.
    fn work(&self, place: usize) {
        let mut queue = self.lock();
        loop {
            // 1. A task: the lock is held while waiting, never while running. A task that panics does not take the worker with it.
            if let Some(task) = queue.tasks.pop_front() {
                drop(queue);
                let _ = catch_unwind(AssertUnwindSafe(task));
                queue = self.lock();
                continue;
            }
            // 2. The pool is gone and nothing is left to do.
            if queue.closed {
                break;
            }
            // 3. Wait. Whoever queued a task while this worker was giving up still counted on it, so the queue decides, not the clock.
            queue.waiting += 1;
            let (back, wait) = self
                .changed
                .wait_timeout(queue, self.idle)
                .unwrap_or_else(PoisonError::into_inner);
            queue = back;
            queue.waiting -= 1;
            if wait.timed_out() && queue.tasks.is_empty() {
                break;
            }
        }
        // 4. Its place is free in the same moment in which it stops looking at the queue.
        queue.places[place] = false;
        // 5. The last one to leave after a rest gives back what the work before it freed: nobody waits for this thread any more.
        let at_rest = !queue.closed && !queue.places.contains(&true);
        drop(queue);
        if at_rest {
            gx_platform::return_free_memory();
        }
    }
}

/// Worker threads that take tasks from one queue: none at first, one more when a task finds nobody waiting, never more than `max`. A
/// worker without work ends after a while, so an idle app has none.
pub(crate) struct ThreadPool {
    shared: Arc<Shared>,
    name: String,
    workers: Mutex<Vec<JoinHandle<()>>>,
}

impl ThreadPool {
    pub(crate) fn new(max: usize, name: &str, idle: Duration) -> Self {
        Self {
            shared: Arc::new(Shared {
                queue: Mutex::new(Queue {
                    tasks: VecDeque::new(),
                    places: vec![false; max.max(1)],
                    waiting: 0,
                    closed: false,
                }),
                changed: Condvar::new(),
                idle,
            }),
            name: name.to_owned(),
            workers: Mutex::new(Vec::new()),
        }
    }

    pub(crate) fn execute(&self, task: Task) {
        let mut queue = self.shared.lock();
        queue.tasks.push_back(task);
        // 1. Enough workers wait for all that is queued: one of them takes it.
        if queue.waiting >= queue.tasks.len() {
            self.shared.changed.notify_one();
            return;
        }
        // 2. Every place taken: a worker comes to it after its own task.
        let Some(place) = queue.places.iter().position(|taken| !taken) else {
            return;
        };
        queue.places[place] = true;
        drop(queue);
        let shared = Arc::clone(&self.shared);
        let started = std::thread::Builder::new()
            .name(format!("{}-{place}", self.name))
            .spawn(move || shared.work(place));
        match started {
            Ok(worker) => {
                let mut workers = self.workers.lock().unwrap_or_else(PoisonError::into_inner);
                // Those that ended meanwhile need no waiting for at the end.
                workers.retain(|w| !w.is_finished());
                workers.push(worker);
            }
            // The system gives no more threads: the task stays queued for the workers there are, or for the next try.
            Err(_) => self.shared.lock().places[place] = false,
        }
    }

    /// How many threads there are now.
    #[cfg(test)]
    fn threads(&self) -> usize {
        self.shared.lock().places.iter().filter(|taken| **taken).count()
    }
}

impl Drop for ThreadPool {
    fn drop(&mut self) {
        // Closing the queue ends every worker once the tasks are done.
        self.shared.lock().closed = true;
        self.shared.changed.notify_all();
        let workers = self.workers.get_mut().unwrap_or_else(PoisonError::into_inner);
        for worker in workers.drain(..) {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc;
    use std::time::Instant;

    const NEVER: Duration = Duration::from_secs(3600);
    const SOON: Duration = Duration::from_millis(30);

    /// Waits until the pool has this many threads.
    fn threads_become(pool: &ThreadPool, count: usize) {
        let until = Instant::now() + Duration::from_secs(5);
        while pool.threads() != count {
            assert!(Instant::now() < until, "{} threads, not {count}", pool.threads());
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_new_kernel_has_no_pool_threads() {
        assert_eq!(ThreadPool::new(4, "gx-test", NEVER).threads(), 0);
    }

    #[test]
    fn a_burst_of_8_tasks_starts_at_most_the_pool_max_and_they_leave_after_idle() {
        let pool = ThreadPool::new(3, "gx-burst", SOON);
        let (running, peak) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (done, all) = mpsc::channel();
        for _ in 0..8 {
            let (running, peak, done) = (Arc::clone(&running), Arc::clone(&peak), done.clone());
            pool.execute(Box::new(move || {
                let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(now, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(20));
                running.fetch_sub(1, Ordering::SeqCst);
                let name = std::thread::current().name().unwrap().to_owned();
                done.send(name).unwrap();
            }));
        }
        assert_eq!(pool.threads(), 3);
        let mut names: Vec<String> = (0..8).map(|_| all.recv().unwrap()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names, ["gx-burst-0", "gx-burst-1", "gx-burst-2"]);
        assert_eq!(
            peak.load(Ordering::SeqCst),
            3,
            "as many at once as the pool allows"
        );
        threads_become(&pool, 0);
    }

    #[test]
    fn one_task_after_the_other_needs_one_thread() {
        let pool = ThreadPool::new(4, "gx-one", NEVER);
        let (done, end) = mpsc::channel();
        for _ in 0..20 {
            let done = done.clone();
            pool.execute(Box::new(move || done.send(()).unwrap()));
            end.recv().unwrap();
            // The worker reports before it is waiting again.
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(pool.threads(), 1);
    }

    #[test]
    fn a_task_is_never_dropped_when_the_last_worker_exits() {
        // The worker gives up after a millisecond, just when the next task comes.
        let pool = ThreadPool::new(1, "gx-last", Duration::from_millis(1));
        let (done, end) = mpsc::channel();
        for n in 0..1000_u32 {
            let done = done.clone();
            pool.execute(Box::new(move || done.send(n).unwrap()));
            assert_eq!(end.recv_timeout(Duration::from_secs(5)), Ok(n));
            std::thread::sleep(Duration::from_micros(900 + u64::from(n % 5) * 100));
        }
    }

    /// Megabytes the process has in memory; `None` where the system has no such file.
    fn resident_mb() -> Option<u64> {
        let text = std::fs::read_to_string("/proc/self/smaps_rollup").ok()?;
        let line = text.lines().find_map(|l| l.strip_prefix("Rss:"))?;
        Some(line.split_whitespace().next()?.parse::<u64>().ok()? / 1024)
    }

    /// RES-L4 on Linux: the C library keeps what a thread freed; the app at rest gives it back.
    #[test]
    fn the_last_worker_that_leaves_returns_the_memory_that_was_freed() {
        let Some(start) = resident_mb() else { return };
        let pool = ThreadPool::new(1, "gx-memory", Duration::from_millis(300));
        let (done, end) = mpsc::channel();
        pool.execute(Box::new(move || {
            // 100 MB in small blocks; the last one stays, so the C library cannot shorten its store from the end.
            let mut blocks: Vec<Vec<u8>> = (0..100_000).map(|_| vec![1; 1024]).collect();
            done.send(blocks.pop()).unwrap();
        }));
        let _last = end.recv().unwrap();
        threads_become(&pool, 0);
        // The place is free before the memory is returned.
        let until = Instant::now() + Duration::from_secs(5);
        while resident_mb().unwrap() > start + 30 {
            assert!(
                Instant::now() < until,
                "{start} -> {:?} MB at rest",
                resident_mb()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_panic_that_reaches_the_pool_does_not_kill_the_worker() {
        let pool = ThreadPool::new(1, "gx-panic", NEVER);
        let (done, end) = mpsc::channel();
        pool.execute(Box::new(|| panic!("on purpose")));
        pool.execute(Box::new(move || done.send(()).unwrap()));
        assert_eq!(end.recv_timeout(Duration::from_secs(5)), Ok(()));
        assert_eq!(pool.threads(), 1);
    }

    #[test]
    fn what_was_queued_still_runs_when_the_pool_is_dropped() {
        let pool = ThreadPool::new(1, "gx-drop", NEVER);
        let (done, end) = mpsc::channel();
        for n in 0..3 {
            let done = done.clone();
            pool.execute(Box::new(move || {
                std::thread::sleep(Duration::from_millis(5));
                done.send(n).unwrap();
            }));
        }
        drop(pool);
        assert_eq!(end.try_iter().collect::<Vec<i32>>(), [0, 1, 2]);
    }
}
