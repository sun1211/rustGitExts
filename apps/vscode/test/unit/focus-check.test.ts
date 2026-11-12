import { describe, expect, it } from "vitest";
import { createFocusCheck, FOCUS_CHECK_MIN_INTERVAL_MS } from "../../src/host/repositories/focus-check.js";

describe("createFocusCheck", () => {
  function setup(): { onWindowState: (focused: boolean) => void; runs: () => number; advance: (ms: number) => void } {
    let clock = 1_000_000;
    let runs = 0;
    const onWindowState = createFocusCheck(
      () => void (runs += 1),
      () => clock,
    );
    return { onWindowState, runs: () => runs, advance: (ms) => void (clock += ms) };
  }

  it("checks the first time the window is focused", () => {
    const { onWindowState, runs } = setup();
    onWindowState(true);
    expect(runs()).toBe(1);
  });

  it("does nothing when the window loses focus", () => {
    const { onWindowState, runs } = setup();
    onWindowState(false);
    expect(runs()).toBe(0);
  });

  it("checks at most once per interval", () => {
    const { onWindowState, runs, advance } = setup();
    onWindowState(true);
    advance(FOCUS_CHECK_MIN_INTERVAL_MS - 1);
    onWindowState(true);
    expect(runs()).toBe(1);
    advance(1);
    onWindowState(true);
    expect(runs()).toBe(2);
  });

  it("a blur in between neither runs nor resets the interval", () => {
    const { onWindowState, runs, advance } = setup();
    onWindowState(true);
    advance(1000);
    onWindowState(false);
    advance(1000);
    onWindowState(true);
    expect(runs()).toBe(1);
  });
});
