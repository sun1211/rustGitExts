//! Window focus as a backstop for missed file events: coming back to the window asks the watcher to look once at the repository's
//! metadata (a few `stat` calls, no git process); the watcher reports a change only if something differs. Throttled, so switching
//! windows quickly does not ask every time. Pure (the clock is a parameter), so it is unit-testable.
//!
//! Spec: `browse/focus-check.ts` (`createFocusCheck`, `FOCUS_CHECK_MIN_INTERVAL_MS`) and the focus effect of `browse-window.tsx`.

/// The shortest time between two focus checks (`FOCUS_CHECK_MIN_INTERVAL_MS`).
pub const FOCUS_CHECK_MIN_INTERVAL_MS: u64 = 5000;

/// The throttle and the focus edge of one window.
#[derive(Clone, Debug, Default)]
pub struct FocusCheck {
    last_run_ms: Option<u64>,
    was_focused: Option<bool>,
}

impl FocusCheck {
    /// The window's focus as of this frame at `now_ms`: true when the repository should be looked at now (the window just gained
    /// focus and the last look was long enough ago).
    pub fn frame(&mut self, focused: bool, now_ms: u64) -> bool {
        // 1. Only the moment focus is gained counts; the first frame only learns the state.
        let gained = self.was_focused == Some(false) && focused;
        self.was_focused = Some(focused);
        if !gained {
            return false;
        }
        self.should_run(now_ms)
    }

    /// Whether a focus at `now_ms` may run its check: the first one always, later ones after the interval.
    pub fn should_run(&mut self, now_ms: u64) -> bool {
        if let Some(last) = self.last_run_ms {
            if now_ms.saturating_sub(last) < FOCUS_CHECK_MIN_INTERVAL_MS {
                return false;
            }
        }
        self.last_run_ms = Some(now_ms);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ported from `focus-check.test.ts`: the first focus runs.
    #[test]
    fn runs_on_the_first_focus() {
        let mut check = FocusCheck::default();
        assert!(check.should_run(5_000_000));
    }

    /// Ported: at most once per interval, however often the window is focused.
    #[test]
    fn runs_at_most_once_per_interval_however_often_the_window_is_focused() {
        let mut check = FocusCheck::default();
        let mut now = 5_000_000;
        let mut runs = u32::from(check.should_run(now));
        for _ in 0..5 {
            now += 500;
            runs += u32::from(check.should_run(now));
        }
        assert_eq!(runs, 1);
        now += FOCUS_CHECK_MIN_INTERVAL_MS;
        runs += u32::from(check.should_run(now));
        assert_eq!(runs, 2);
    }

    /// Only gaining focus asks: a window that starts focused, or stays focused, does not; losing focus does not.
    #[test]
    fn only_the_moment_focus_is_gained_asks() {
        let mut check = FocusCheck::default();
        assert!(
            !check.frame(true, 10_000),
            "the first frame only learns the state"
        );
        assert!(!check.frame(true, 10_020));
        assert!(!check.frame(false, 10_040), "losing focus asks nothing");
        assert!(check.frame(true, 10_060), "gaining it asks");
        assert!(!check.frame(true, 10_080));
    }

    /// Gaining focus again within the interval is throttled; after it, it asks again.
    #[test]
    fn a_second_gain_inside_the_interval_is_throttled() {
        let mut check = FocusCheck::default();
        check.frame(false, 0);
        assert!(check.frame(true, 100));
        check.frame(false, 200);
        assert!(!check.frame(true, 300), "300 ms later");
        check.frame(false, 400);
        assert!(
            check.frame(true, 100 + FOCUS_CHECK_MIN_INTERVAL_MS),
            "after the interval"
        );
    }
}
