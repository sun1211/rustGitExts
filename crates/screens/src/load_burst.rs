//! Holding ↓ in the grid must not start a git read per row (`$SRC` `renderer/app/load-burst.ts`): an isolated change loads at once,
//! changes that keep coming wait a moment, and only the one the person stops on is read. One guard per kind of load.

/// Changes closer together than this count as one burst (seconds).
const BURST_WINDOW: f64 = 0.25;
/// How long a load inside a burst waits for the next change before it starts (seconds).
const SETTLE: f64 = 0.15;

/// One kind of load.
#[derive(Clone, Debug, Default)]
pub struct LoadBurst {
    /// When the last new load arrived.
    last: Option<f64>,
    /// The load waiting out its delay: what it is for and when it may start.
    waiting: Option<(String, f64)>,
}

impl LoadBurst {
    /// Called on each frame while `key` still has to be loaded, at time `now` in seconds: `None` when the load may start, else how long
    /// to wait. A different key replaces the one that was waiting.
    pub fn wait(&mut self, key: &str, now: f64) -> Option<f64> {
        if self.waiting.as_ref().is_none_or(|(waiting, _)| waiting != key) {
            let burst = self.last.is_some_and(|last| now - last < BURST_WINDOW);
            self.last = Some(now);
            self.waiting = Some((key.to_owned(), if burst { now + SETTLE } else { now }));
        }
        let due = self.waiting.as_ref().map_or(now, |(_, due)| *due);
        if now < due {
            return Some(due - now);
        }
        self.waiting = None;
        None
    }

    /// [`LoadBurst::wait`] for a frame of `ui`: `true` when the load may start, else a repaint is asked for the time it is due.
    pub fn pass(&mut self, ui: &egui::Ui, key: &str) -> bool {
        match self.wait(key, ui.input(|i| i.time)) {
            None => true,
            Some(seconds) => {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(seconds));
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_isolated_load_starts_at_once_and_loads_in_a_burst_wait() {
        let mut burst = LoadBurst::default();
        assert_eq!(burst.wait("a", 1.00), None);
        // A held-down arrow: each next row arrives quickly, so each waits, and only the last one is read.
        assert!(burst.wait("b", 1.03).is_some());
        assert!(burst.wait("c", 1.06).is_some());
        assert!(burst.wait("c", 1.10).is_some());
        assert_eq!(burst.wait("c", 1.22), None);
        // After a pause the next one is immediate again.
        assert_eq!(burst.wait("d", 2.22), None);
    }

    #[test]
    fn separate_guards_do_not_delay_each_other() {
        let (mut details, mut files) = (LoadBurst::default(), LoadBurst::default());
        assert_eq!(details.wait("a", 5.0), None);
        assert_eq!(files.wait("a", 5.0), None);
    }
}
