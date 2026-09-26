import { describe, expect, it } from "vitest";
import { decodeWindowState, fitWindowState, utilityWindowChrome, windowChrome } from "../../src/features/window-chrome.js";

const DISPLAY = { x: 0, y: 0, width: 1920, height: 1080 };

describe("windowChrome", () => {
  it("uses a hidden-inset title bar, traffic lights and vibrancy for the native mac style", () => {
    const chrome = windowChrome("mac", "native", false);
    expect(chrome.titleBarStyle).toBe("hiddenInset");
    expect(chrome.trafficLightPosition).toEqual({ x: 16, y: 18 });
    expect(chrome.vibrancy).toBe("sidebar");
    expect(chrome.backgroundColor).toBe("#00000000");
    expect(chrome.minWidth).toBeGreaterThanOrEqual(900);
  });

  it.each([
    ["mac", "classic"],
    ["windows", "native"],
    ["linux", "native"],
  ] as const)("keeps the default frame for %s/%s", (platform, style) => {
    const chrome = windowChrome(platform, style, true);
    expect(chrome.titleBarStyle).toBe("default");
    expect(chrome.vibrancy).toBeUndefined();
    expect(chrome.trafficLightPosition).toBeUndefined();
  });

  it("paints a solid background matching the appearance to avoid a flash", () => {
    expect(windowChrome("windows", "classic", true).backgroundColor).toBe("#1e1e1e");
    expect(windowChrome("windows", "classic", false).backgroundColor).toBe("#ffffff");
  });
});

describe("utilityWindowChrome", () => {
  it("gives About/Changelog/Command log their own real window: a hidden-inset titlebar with its own, shorter traffic-light gutter, no vibrancy", () => {
    const chrome = utilityWindowChrome("mac", "native", false);
    expect(chrome.titleBarStyle).toBe("hiddenInset");
    expect(chrome.trafficLightPosition).toEqual({ x: 12, y: 10 });
    expect(chrome.vibrancy).toBeUndefined();
    expect(chrome.backgroundColor).toBe("#ffffff");
  });

  it("paints a solid background matching the appearance, unlike the transparent main window", () => {
    expect(utilityWindowChrome("mac", "native", true).backgroundColor).toBe("#1e1e1e");
    expect(utilityWindowChrome("mac", "native", false).backgroundColor).toBe("#ffffff");
  });

  it.each([
    ["mac", "classic"],
    ["windows", "native"],
    ["linux", "native"],
  ] as const)("keeps the default frame for %s/%s", (platform, style) => {
    const chrome = utilityWindowChrome(platform, style, false);
    expect(chrome.titleBarStyle).toBe("default");
    expect(chrome.trafficLightPosition).toBeUndefined();
  });
});

describe("decodeWindowState", () => {
  it("decodes a valid state and rejects garbage", () => {
    expect(decodeWindowState(JSON.stringify({ x: 10, y: 20, width: 1000, height: 700, isMaximized: false, isFullScreen: true }))).toEqual({ x: 10, y: 20, width: 1000, height: 700, isMaximized: false, isFullScreen: true });
    expect(decodeWindowState("not json")).toBeUndefined();
    expect(decodeWindowState(JSON.stringify({ width: 10, height: 10 }))).toBeUndefined();
    expect(decodeWindowState(undefined)).toBeUndefined();
  });
});

describe("fitWindowState", () => {
  const saved = { x: 100, y: 100, width: 1000, height: 700, isMaximized: false, isFullScreen: false };

  it("defaults when nothing was saved", () => {
    expect(fitWindowState(undefined, [DISPLAY])).toEqual({ width: 1280, height: 800 });
  });

  it("keeps a position that is on a display", () => {
    expect(fitWindowState(saved, [DISPLAY])).toEqual({ x: 100, y: 100, width: 1000, height: 700 });
  });

  it("drops a position whose display was unplugged so the OS centers the window", () => {
    expect(fitWindowState({ ...saved, x: 3000, y: 200 }, [DISPLAY])).toEqual({ width: 1000, height: 700 });
  });

  it("keeps a partially visible window when a third or more is on screen", () => {
    expect(fitWindowState({ ...saved, x: 1200, y: 100 }, [DISPLAY])).toEqual({ x: 1200, y: 100, width: 1000, height: 700 });
    expect(fitWindowState({ ...saved, x: 1800, y: 100 }, [DISPLAY])).toEqual({ width: 1000, height: 700 });
  });

  it("clamps the size to the largest display", () => {
    expect(fitWindowState({ ...saved, width: 4000, height: 3000 }, [DISPLAY])).toEqual({ x: 100, y: 100, width: 1920, height: 1080 });
  });
});
