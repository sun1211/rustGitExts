//! Timers on the injected clock (a fake clock in tests). A due timer becomes a command with origin `Timer`.

use std::collections::HashMap;

use crate::command::CommandRequest;

/// Identifies a timer so it can be cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TimerId(pub u64);

struct Timer {
    id: TimerId,
    due_ms: i64,
    every_ms: Option<i64>,
    request: CommandRequest,
}

/// The pending timers.
#[derive(Default)]
pub(crate) struct Scheduler {
    timers: Vec<Timer>,
    next_id: u64,
    /// Timers a command set under a name: the same name replaces the older timer ("latest wins"), and the name can be
    /// cancelled without knowing the id.
    keyed: HashMap<String, TimerId>,
}

impl Scheduler {
    pub(crate) fn schedule(
        &mut self,
        now_ms: i64,
        after_ms: i64,
        every_ms: Option<i64>,
        request: CommandRequest,
    ) -> TimerId {
        self.next_id += 1;
        let id = TimerId(self.next_id);
        self.timers.push(Timer {
            id,
            due_ms: now_ms + after_ms.max(0),
            every_ms: every_ms.map(|e| e.max(1)),
            request,
        });
        id
    }

    /// Sets the timer named `key`, replacing a timer that has the same name.
    pub(crate) fn schedule_keyed(
        &mut self,
        key: &str,
        now_ms: i64,
        after_ms: i64,
        every_ms: Option<i64>,
        request: CommandRequest,
    ) -> TimerId {
        self.cancel_key(key);
        let id = self.schedule(now_ms, after_ms, every_ms, request);
        self.keyed.insert(key.to_owned(), id);
        id
    }

    /// Cancels the timer named `key`, if it still waits.
    pub(crate) fn cancel_key(&mut self, key: &str) -> bool {
        match self.keyed.remove(key) {
            Some(id) => self.cancel(id),
            None => false,
        }
    }

    pub(crate) fn cancel(&mut self, id: TimerId) -> bool {
        let before = self.timers.len();
        self.timers.retain(|t| t.id != id);
        self.timers.len() != before
    }

    /// The timers due at `now_ms`, earliest first; a repeating one is re-armed from `now_ms`, a one-shot is dropped.
    pub(crate) fn take_due(&mut self, now_ms: i64) -> Vec<CommandRequest> {
        let mut due: Vec<(i64, u64, CommandRequest)> = Vec::new();
        for timer in &mut self.timers {
            if timer.due_ms <= now_ms {
                due.push((timer.due_ms, timer.id.0, timer.request.clone()));
                if let Some(every) = timer.every_ms {
                    timer.due_ms = now_ms + every;
                }
            }
        }
        self.timers.retain(|t| t.every_ms.is_some() || t.due_ms > now_ms);

        due.sort_by_key(|(due_ms, id, _)| (*due_ms, *id));
        due.into_iter().map(|(_, _, request)| request).collect()
    }

    /// When the next timer is due (the app sleeps until then), if any.
    pub(crate) fn next_due_ms(&self) -> Option<i64> {
        self.timers.iter().map(|t| t.due_ms).min()
    }

    pub(crate) fn len(&self) -> usize {
        self.timers.len()
    }
}
