import { describe, expect, it } from "vitest";
import { WEEK_MS, describeUpdateStatus, isWeeklyCheckDue, sanitizeUpdateError, updateChannel } from "../../src/features/updates.js";

describe("updateChannel", () => {
  it("follows release candidates only when opted in", () => {
    expect(updateChannel(false)).toBe("latest");
    expect(updateChannel(true)).toBe("rc");
  });
});

describe("isWeeklyCheckDue", () => {
  const now = 10 * WEEK_MS;
  it("is due when it never ran or a week has passed", () => {
    expect(isWeeklyCheckDue(undefined, now)).toBe(true);
    expect(isWeeklyCheckDue(now - WEEK_MS, now)).toBe(true);
  });
  it("is not due earlier", () => {
    expect(isWeeklyCheckDue(now - WEEK_MS + 1, now)).toBe(false);
  });
  it("treats a clock that went backwards as due", () => {
    expect(isWeeklyCheckDue(now + 1000, now)).toBe(true);
  });
});

describe("sanitizeUpdateError", () => {
  it("removes URLs (they may carry tokens) and bounds the length", () => {
    expect(sanitizeUpdateError("Cannot fetch https://user:tok@example.com/feed.yml: 404")).toBe("Cannot fetch the update server 404");
    expect(sanitizeUpdateError("   ")).toBe("The update check failed.");
    expect(sanitizeUpdateError("x".repeat(1000)).length).toBe(300);
  });
});

describe("describeUpdateStatus", () => {
  it("writes a sentence for each state", () => {
    expect(describeUpdateStatus({ kind: "none", current: "1.2.0" })).toContain("up to date");
    expect(describeUpdateStatus({ kind: "available", version: "1.3.0", notes: undefined })).toContain("1.3.0");
    expect(describeUpdateStatus({ kind: "downloading", percent: 41.6 })).toBe("Downloading… 42%");
    expect(describeUpdateStatus({ kind: "ready", version: "1.3.0" })).toContain("Restart");
    expect(describeUpdateStatus({ kind: "unavailable", reason: "Updates are not configured." })).toBe("Updates are not configured.");
  });
});
