/**
 * Window focus as a backstop for missed file events (docs/plan/04-performance R2-03). The extension host
 * cannot see the machine wake from sleep, but VS Code tells it when the window is focused again; a repository
 * watcher then compares its metadata with what it last saw. Throttled: switching between windows quickly must
 * not run it every time. Pure (the clock is injected), so it is unit-testable.
 */

/** The shortest time between two focus checks. */
export const FOCUS_CHECK_MIN_INTERVAL_MS = 5000;

/** Returns the handler for a window state change: it runs `check` when the window gained focus, at most once per interval. */
export function createFocusCheck(
  check: () => void,
  now: () => number = () => Date.now(),
  minIntervalMs: number = FOCUS_CHECK_MIN_INTERVAL_MS,
): (focused: boolean) => void {
  let lastRunAt: number | undefined;
  return (focused) => {
    if (!focused) {
      return;
    }
    const current = now();
    // The first focus always runs; later ones wait out the interval
    if (lastRunAt !== undefined && current - lastRunAt < minIntervalMs) {
      return;
    }
    lastRunAt = current;
    check();
  };
}
