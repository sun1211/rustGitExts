import { describe, expect, it } from "vitest";
import { buildOpenInTerminalArgs, dockBadgeText, isAbsolutePath, operationNotification, parseOpenUrl, windowTitleFor } from "../../src/features/os-integration.js";

describe("isAbsolutePath", () => {
  it("accepts POSIX and Windows absolute paths only", () => {
    expect(isAbsolutePath("/Users/me/repo")).toBe(true);
    expect(isAbsolutePath("C:\\code\\repo")).toBe(true);
    expect(isAbsolutePath("\\\\server\\share")).toBe(true);
    expect(isAbsolutePath("repo")).toBe(false);
    expect(isAbsolutePath("../x")).toBe(false);
    expect(isAbsolutePath("")).toBe(false);
    expect(isAbsolutePath("/tmp/x\u0000y")).toBe(false);
  });
});

describe("parseOpenUrl", () => {
  it("parses a valid link, defaulting the verb to browse", () => {
    expect(parseOpenUrl("gitext://open?path=%2FUsers%2Fme%2Frepo")).toEqual({ path: "/Users/me/repo", verb: "browse" });
    expect(parseOpenUrl("gitext://open?path=%2Ftmp%2Fr&verb=commit")).toEqual({ path: "/tmp/r", verb: "commit" });
  });

  it.each([
    "https://example.com/open?path=/tmp/x",
    "gitext://run?path=/tmp/x",
    "gitext://open",
    "gitext://open?path=relative/dir",
    "gitext://open?path=/tmp/x&verb=rm",
    "not a url",
  ])("rejects %s", (url) => {
    expect(parseOpenUrl(url)).toBeUndefined();
  });
});

describe("buildOpenInTerminalArgs", () => {
  it("builds an argv for an app name or an absolute .app path", () => {
    expect(buildOpenInTerminalArgs("iTerm", "/Users/me/my repo")).toEqual(["-a", "iTerm", "/Users/me/my repo"]);
    expect(buildOpenInTerminalArgs("/Applications/Warp.app", "/tmp/x")).toEqual(["-a", "/Applications/Warp.app", "/tmp/x"]);
  });

  it("refuses option injection, non-app paths and relative directories", () => {
    expect(buildOpenInTerminalArgs("-n", "/tmp/x")).toBeUndefined();
    expect(buildOpenInTerminalArgs("/bin/sh", "/tmp/x")).toBeUndefined();
    expect(buildOpenInTerminalArgs("", "/tmp/x")).toBeUndefined();
    expect(buildOpenInTerminalArgs("Terminal", "relative")).toBeUndefined();
  });
});

describe("dockBadgeText", () => {
  it("shows the chosen count, capped, and nothing when off or zero", () => {
    expect(dockBadgeText("changes", { changedFiles: 3, ahead: 9 })).toBe("3");
    expect(dockBadgeText("aheadBehind", { changedFiles: 3, ahead: 9 })).toBe("9");
    expect(dockBadgeText("off", { changedFiles: 3, ahead: 9 })).toBe("");
    expect(dockBadgeText("changes", { changedFiles: 0, ahead: 9 })).toBe("");
    expect(dockBadgeText("changes", { changedFiles: 5000, ahead: 0 })).toBe("999+");
  });
});

describe("windowTitleFor", () => {
  it("names the repo and branch, or the app on the dashboard", () => {
    expect(windowTitleFor("my-repo", "main")).toBe("my-repo — main");
    expect(windowTitleFor("my-repo", undefined)).toBe("my-repo");
    expect(windowTitleFor(undefined, undefined)).toBe("GitExt");
  });
});

describe("operationNotification", () => {
  it("summarizes success and failure without repository content", () => {
    expect(operationNotification("Fetch", true, "repo")).toEqual({ title: "GitExt", body: "Fetch finished in repo" });
    expect(operationNotification("Push origin", false, undefined).body).toBe("Push origin failed");
  });

  it("never leaks a URL (it may contain credentials)", () => {
    const text = operationNotification("Push https://user:secret@host/x.git", true, "repo");
    expect(text.body).not.toContain("secret");
    expect(text.body).not.toContain("https://");
  });
});
