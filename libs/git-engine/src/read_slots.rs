//! The read limiter of one repository (`GitModule::execute`): at most `limit` read-only git processes at a time,
//! with two priorities ($SRC docs/plan/04-performance R5-03). Ported: $SRC packages/core/src/git/read-slots.ts.
//!
//! - `Normal` is the user's own work (history page, commit details, a diff): first come first served, always ahead
//!   of any waiting background read.
//! - `Background` is work nobody waits for (commit-graph write, search index reads): served only when no `Normal`
//!   read is queued, and at most `max_background` at once, so a slow background walk can never hold more than a
//!   couple of the slots.
//!
//! A read that already runs is never stopped. Within a priority the order is first come, first served.
//! Blocking version of the original promise queue: a waiting caller parks on its own condition variable.

use crate::lock;
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, PoisonError};

/// How a read waits for a slot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReadPriority {
    #[default]
    Normal,
    Background,
}

/// The most background reads that run at once.
pub const MAX_BACKGROUND_READS: usize = 2;

/// One parked caller: `granted` flips to true when a slot is handed over.
struct Waiter {
    granted: Mutex<bool>,
    wake: Condvar,
}

impl Waiter {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            granted: Mutex::new(false),
            wake: Condvar::new(),
        })
    }

    /// Hands the slot over and wakes the parked thread.
    fn grant(&self) {
        *lock(&self.granted) = true;
        self.wake.notify_one();
    }

    /// Parks until [`Waiter::grant`] ran.
    fn wait(&self) {
        let mut granted = lock(&self.granted);
        while !*granted {
            granted = self.wake.wait(granted).unwrap_or_else(PoisonError::into_inner);
        }
    }
}

struct State {
    free: usize,
    background_running: usize,
    waiting_normal: VecDeque<Arc<Waiter>>,
    waiting_background: VecDeque<Arc<Waiter>>,
}

/// A point-in-time view for tests and the e2e `metrics` command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadSlotsSnapshot {
    pub free: usize,
    pub background_running: usize,
    pub waiting_normal: usize,
    pub waiting_background: usize,
}

pub struct ReadSlots {
    max_background: usize,
    state: Mutex<State>,
}

/// A held slot; dropping it releases the slot (so an early return or a panic can never leak one).
pub struct ReadPermit {
    slots: Arc<ReadSlots>,
    priority: ReadPriority,
}

impl Drop for ReadPermit {
    fn drop(&mut self) {
        self.slots.release(self.priority);
    }
}

impl ReadSlots {
    pub fn new(limit: usize) -> Arc<Self> {
        Self::with_background_cap(limit, MAX_BACKGROUND_READS)
    }

    pub fn with_background_cap(limit: usize, max_background: usize) -> Arc<Self> {
        Arc::new(Self {
            max_background,
            state: Mutex::new(State {
                free: limit,
                background_running: 0,
                waiting_normal: VecDeque::new(),
                waiting_background: VecDeque::new(),
            }),
        })
    }

    /// Waits for a slot of the given priority.
    pub fn acquire(self: &Arc<Self>, priority: ReadPriority) -> ReadPermit {
        let waiter = {
            let mut s = lock(&self.state);
            match priority {
                ReadPriority::Normal => {
                    if s.free > 0 {
                        s.free -= 1;
                        None
                    } else {
                        let w = Waiter::new();
                        s.waiting_normal.push_back(Arc::clone(&w));
                        Some(w)
                    }
                }
                ReadPriority::Background => {
                    // A background read starts at once only when a slot is free, no user read waits, and it is
                    // under its own cap.
                    if s.free > 0 && s.waiting_normal.is_empty() && s.background_running < self.max_background
                    {
                        s.free -= 1;
                        s.background_running += 1;
                        None
                    } else {
                        let w = Waiter::new();
                        s.waiting_background.push_back(Arc::clone(&w));
                        Some(w)
                    }
                }
            }
        };
        // Park outside the state lock, so releases can run while we wait.
        if let Some(w) = waiter {
            w.wait();
        }
        ReadPermit {
            slots: Arc::clone(self),
            priority,
        }
    }

    fn release(&self, priority: ReadPriority) {
        let mut s = lock(&self.state);
        if priority == ReadPriority::Background {
            s.background_running = s.background_running.saturating_sub(1);
        }
        s.free += 1;
        self.dispatch(&mut s);
    }

    /// Hands free slots to waiters: every queued normal read first, then background ones up to their cap.
    fn dispatch(&self, s: &mut State) {
        while s.free > 0 {
            if let Some(normal) = s.waiting_normal.pop_front() {
                s.free -= 1;
                normal.grant();
                continue;
            }
            if s.background_running < self.max_background {
                if let Some(background) = s.waiting_background.pop_front() {
                    s.free -= 1;
                    s.background_running += 1;
                    background.grant();
                    continue;
                }
            }
            return;
        }
    }

    pub fn snapshot(&self) -> ReadSlotsSnapshot {
        let s = lock(&self.state);
        ReadSlotsSnapshot {
            free: s.free,
            background_running: s.background_running,
            waiting_normal: s.waiting_normal.len(),
            waiting_background: s.waiting_background.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    use std::time::{Duration, Instant};

    /// Polls `condition` until it holds (2 s limit): the deterministic replacement of the TS `await tick()`.
    fn wait_until(what: &str, condition: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while !condition() {
            assert!(Instant::now() < deadline, "timed out waiting for: {what}");
            thread::sleep(Duration::from_millis(1));
        }
    }

    /// A caller that asks for a slot on its own thread; it records when granted and holds the slot until released.
    struct Request {
        granted: Arc<Mutex<bool>>,
        release: Arc<(Mutex<bool>, Condvar)>,
        handle: Option<thread::JoinHandle<()>>,
    }

    impl Request {
        fn start(
            slots: &Arc<ReadSlots>,
            priority: ReadPriority,
            name: &'static str,
            order: &Arc<Mutex<Vec<&'static str>>>,
        ) -> Self {
            let granted = Arc::new(Mutex::new(false));
            let release = Arc::new((Mutex::new(false), Condvar::new()));
            let (g, r, o, s) = (
                Arc::clone(&granted),
                Arc::clone(&release),
                Arc::clone(order),
                Arc::clone(slots),
            );
            // Settle first: the request is either granted or parked when this function returns, so the order in
            // which tests start requests is the order in which they reach the queue.
            let parked_before = slots.snapshot().waiting_normal + slots.snapshot().waiting_background;
            let handle = thread::spawn(move || {
                let permit = s.acquire(priority);
                lock(&o).push(name);
                *lock(&g) = true;
                let (flag, cv) = &*r;
                let mut done = lock(flag);
                while !*done {
                    done = cv.wait(done).unwrap_or_else(PoisonError::into_inner);
                }
                drop(permit);
            });
            let request = Self {
                granted,
                release,
                handle: Some(handle),
            };
            wait_until("request granted or parked", || {
                request.is_granted()
                    || slots.snapshot().waiting_normal + slots.snapshot().waiting_background > parked_before
            });
            request
        }
        fn is_granted(&self) -> bool {
            *lock(&self.granted)
        }
        fn finish(&mut self) {
            let (flag, cv) = &*self.release;
            *lock(flag) = true;
            cv.notify_all();
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }

    fn order_of(order: &Arc<Mutex<Vec<&'static str>>>) -> Vec<&'static str> {
        lock(order).clone()
    }

    /// Waits until the snapshot shows the expected number of parked callers (so "queued" is certain, not assumed).
    fn wait_parked(slots: &Arc<ReadSlots>, normal: usize, background: usize) {
        wait_until("callers parked", || {
            let s = slots.snapshot();
            s.waiting_normal == normal && s.waiting_background == background
        });
    }

    // Ported: $SRC test/git/read-slots.test.ts
    #[test]
    fn engine_read_slots_grants_up_to_the_limit_and_queues_the_rest_in_arrival_order() {
        let slots = ReadSlots::new(2);
        let order = Arc::new(Mutex::new(Vec::new()));
        let mut a = Request::start(&slots, ReadPriority::Normal, "a", &order);
        let mut b = Request::start(&slots, ReadPriority::Normal, "b", &order);
        wait_until("a and b granted", || a.is_granted() && b.is_granted());
        let mut c = Request::start(&slots, ReadPriority::Normal, "c", &order);
        wait_parked(&slots, 1, 0);
        let mut d = Request::start(&slots, ReadPriority::Normal, "d", &order);
        wait_parked(&slots, 2, 0);
        assert_eq!(order_of(&order), ["a", "b"]);
        a.finish();
        wait_until("c granted", || c.is_granted());
        assert!(!d.is_granted());
        b.finish();
        wait_until("d granted", || d.is_granted());
        assert_eq!(order_of(&order), ["a", "b", "c", "d"]);
        c.finish();
        d.finish();
    }

    #[test]
    fn engine_read_slots_background_never_blocks_a_normal_read_while_slots_are_free() {
        let slots = ReadSlots::new(8);
        let order = Arc::new(Mutex::new(Vec::new()));
        let mut background: Vec<Request> = ["bg0", "bg1", "bg2", "bg3", "bg4", "bg5", "bg6", "bg7"]
            .into_iter()
            .map(|n| Request::start(&slots, ReadPriority::Background, n, &order))
            .collect();
        wait_until("two background reads run", || {
            slots.snapshot().background_running == 2
        });
        wait_parked(&slots, 0, 6);
        assert_eq!(order_of(&order).len(), 2);
        // The user's read does not wait at all: six slots are still free.
        let mut user = Request::start(&slots, ReadPriority::Normal, "user", &order);
        wait_until("user granted", || user.is_granted());
        for r in background.iter_mut().take(2) {
            r.finish();
        }
        user.finish();
        for r in background.iter_mut().skip(2) {
            wait_until("granted", || r.is_granted());
            r.finish();
        }
    }

    #[test]
    fn engine_read_slots_a_normal_read_queued_behind_a_full_house_overtakes_queued_background_reads() {
        let slots = ReadSlots::new(2);
        let order = Arc::new(Mutex::new(Vec::new()));
        let mut n1 = Request::start(&slots, ReadPriority::Normal, "n1", &order);
        let mut n2 = Request::start(&slots, ReadPriority::Normal, "n2", &order);
        wait_until("n1 n2 granted", || n1.is_granted() && n2.is_granted());
        let mut bg1 = Request::start(&slots, ReadPriority::Background, "bg1", &order);
        wait_parked(&slots, 0, 1);
        let mut bg2 = Request::start(&slots, ReadPriority::Background, "bg2", &order);
        wait_parked(&slots, 0, 2);
        // The user's read arrives last but overtakes the two background ones.
        let mut late = Request::start(&slots, ReadPriority::Normal, "late", &order);
        wait_parked(&slots, 1, 2);
        n1.finish();
        wait_until("late granted", || late.is_granted());
        assert_eq!(order_of(&order), ["n1", "n2", "late"]);
        n2.finish();
        wait_until("bg1 granted", || bg1.is_granted());
        late.finish();
        wait_until("bg2 granted", || bg2.is_granted());
        assert_eq!(order_of(&order), ["n1", "n2", "late", "bg1", "bg2"]);
        bg1.finish();
        bg2.finish();
    }

    #[test]
    fn engine_read_slots_never_runs_more_than_the_background_cap_even_with_many_free_slots() {
        let slots = ReadSlots::new(8);
        let order = Arc::new(Mutex::new(Vec::new()));
        let mut reads: Vec<Request> = ["bg0", "bg1", "bg2", "bg3", "bg4", "bg5"]
            .into_iter()
            .map(|n| Request::start(&slots, ReadPriority::Background, n, &order))
            .collect();
        wait_until("cap reached", || {
            slots.snapshot().background_running == MAX_BACKGROUND_READS
        });
        wait_parked(&slots, 0, 4);
        assert_eq!(
            reads.iter().filter(|r| r.is_granted()).count(),
            MAX_BACKGROUND_READS
        );
        reads[0].finish();
        wait_until("third granted", || {
            reads.iter().filter(|r| r.is_granted()).count() == MAX_BACKGROUND_READS + 1
        });
        assert_eq!(slots.snapshot().background_running, MAX_BACKGROUND_READS);
        assert_eq!(order_of(&order), ["bg0", "bg1", "bg2"]);
        for r in reads.iter_mut().skip(1) {
            wait_until("granted", || r.is_granted());
            r.finish();
        }
    }

    #[test]
    fn engine_read_slots_keeps_first_come_first_served_inside_each_priority() {
        let slots = ReadSlots::new(1);
        let order = Arc::new(Mutex::new(Vec::new()));
        let mut holder = Request::start(&slots, ReadPriority::Normal, "holder", &order);
        wait_until("holder granted", || holder.is_granted());
        let mut bg_a = Request::start(&slots, ReadPriority::Background, "bgA", &order);
        wait_parked(&slots, 0, 1);
        let mut bg_b = Request::start(&slots, ReadPriority::Background, "bgB", &order);
        wait_parked(&slots, 0, 2);
        let mut n_a = Request::start(&slots, ReadPriority::Normal, "nA", &order);
        wait_parked(&slots, 1, 2);
        let mut n_b = Request::start(&slots, ReadPriority::Normal, "nB", &order);
        wait_parked(&slots, 2, 2);
        holder.finish();
        wait_until("nA", || n_a.is_granted());
        n_a.finish();
        wait_until("nB", || n_b.is_granted());
        n_b.finish();
        wait_until("bgA", || bg_a.is_granted());
        bg_a.finish();
        wait_until("bgB", || bg_b.is_granted());
        bg_b.finish();
        assert_eq!(order_of(&order), ["holder", "nA", "nB", "bgA", "bgB"]);
    }

    #[test]
    fn engine_read_slots_a_background_only_workload_completes_within_its_cap() {
        let slots = ReadSlots::new(8);
        let running = Arc::new(Mutex::new((0usize, 0usize)));
        let handles: Vec<_> = (0..12)
            .map(|_| {
                let (s, r) = (Arc::clone(&slots), Arc::clone(&running));
                thread::spawn(move || {
                    let permit = s.acquire(ReadPriority::Background);
                    {
                        let mut g = lock(&r);
                        g.0 += 1;
                        g.1 = g.1.max(g.0);
                    }
                    thread::sleep(Duration::from_millis(2));
                    lock(&r).0 -= 1;
                    drop(permit);
                })
            })
            .collect();
        for h in handles {
            assert!(h.join().is_ok());
        }
        let (still_running, peak) = *lock(&running);
        assert_eq!(still_running, 0);
        assert!(peak <= MAX_BACKGROUND_READS, "peak {peak}");
        assert_eq!(slots.snapshot().free, 8);
    }

    #[test]
    fn engine_read_slots_a_running_background_read_is_never_taken_away() {
        let slots = ReadSlots::new(1);
        let order = Arc::new(Mutex::new(Vec::new()));
        let mut bg = Request::start(&slots, ReadPriority::Background, "bg", &order);
        wait_until("bg granted", || bg.is_granted());
        let mut user = Request::start(&slots, ReadPriority::Normal, "user", &order);
        wait_parked(&slots, 1, 0);
        // The user waits for the running background read to finish: it is not killed.
        assert!(!user.is_granted());
        bg.finish();
        wait_until("user granted", || user.is_granted());
        user.finish();
    }

    // Edge (P1-09): dropping a permit (even from a panicking holder) frees the slot; snapshot is consistent.
    #[test]
    fn engine_read_slots_edge_a_dropped_permit_frees_its_slot() {
        let slots = ReadSlots::new(1);
        let s = Arc::clone(&slots);
        let result = thread::spawn(move || {
            let _permit = s.acquire(ReadPriority::Normal);
            panic!("holder dies while holding a slot");
        })
        .join();
        assert!(result.is_err());
        assert_eq!(
            slots.snapshot(),
            ReadSlotsSnapshot {
                free: 1,
                background_running: 0,
                waiting_normal: 0,
                waiting_background: 0
            }
        );
        let _again = slots.acquire(ReadPriority::Normal);
        assert_eq!(slots.snapshot().free, 0);
    }
}
