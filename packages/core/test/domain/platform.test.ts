import { describe, expect, it } from "vitest";
import { accentToHex, hexToCssColor, toPlatformInfo, toPlatformName, type RawPlatformFacts } from "../../src/domain/platform.js";

const RAW: RawPlatformFacts = {
  nodePlatform: "darwin",
  osVersion: "14.5",
  isDark: true,
  accentColorRgba: "007AFFFF",
  reducedMotion: false,
  reducedTransparency: false,
  highContrast: false,
  isFullScreen: false,
  isFocused: true,
  systemColors: { "--c-label": "rgba(0,0,0,.85)" },
  interfaceStyle: "native",
};

describe("toPlatformName", () => {
  it("maps Node platforms", () => {
    expect(toPlatformName("darwin")).toBe("mac");
    expect(toPlatformName("win32")).toBe("windows");
    expect(toPlatformName("linux")).toBe("linux");
    expect(toPlatformName("freebsd")).toBe("linux");
  });
});

describe("accentToHex", () => {
  it("drops the alpha and lowercases", () => {
    expect(accentToHex("007AFFFF")).toBe("#007aff");
    expect(accentToHex("FF9500")).toBe("#ff9500");
  });
  it("rejects malformed values", () => {
    expect(accentToHex(undefined)).toBeUndefined();
    expect(accentToHex("blue")).toBeUndefined();
  });
});

describe("toPlatformInfo", () => {
  it("reports macOS appearance, accent and colors", () => {
    const info = toPlatformInfo(RAW);
    expect(info.platform).toBe("mac");
    expect(info.appearance).toBe("dark");
    expect(info.accentColor).toBe("#007aff");
    expect(info.windowState).toBe("active");
    expect(info.systemColors).toEqual({ "--c-label": "rgba(0,0,0,.85)" });
  });

  it("prefers full-screen over focus, and reports inactive when unfocused", () => {
    expect(toPlatformInfo({ ...RAW, isFullScreen: true }).windowState).toBe("full-screen");
    expect(toPlatformInfo({ ...RAW, isFullScreen: true, isFocused: false }).windowState).toBe("full-screen");
    expect(toPlatformInfo({ ...RAW, isFocused: false }).windowState).toBe("inactive");
  });

  it("picks the mac skin only on macOS with the native style", () => {
    expect(toPlatformInfo(RAW).skin).toBe("mac");
    expect(toPlatformInfo({ ...RAW, interfaceStyle: "classic" }).skin).toBe("classic");
    expect(toPlatformInfo({ ...RAW, nodePlatform: "win32" }).skin).toBe("classic");
  });

  it("omits mac-only fields on other platforms", () => {
    const info = toPlatformInfo({ ...RAW, nodePlatform: "win32" });
    expect(info.platform).toBe("windows");
    expect(info.accentColor).toBeUndefined();
    expect(info.systemColors).toBeUndefined();
  });
});

describe("hexToCssColor", () => {
  it("converts opaque and translucent hex", () => {
    expect(hexToCssColor("#007aff")).toBe("rgb(0, 122, 255)");
    expect(hexToCssColor("#007aff80")).toBe("rgba(0, 122, 255, 0.5)");
    expect(hexToCssColor("#000000ff")).toBe("rgb(0, 0, 0)");
  });
  it("rejects garbage", () => {
    expect(hexToCssColor("red")).toBeUndefined();
    expect(hexToCssColor("#12345")).toBeUndefined();
  });
});
