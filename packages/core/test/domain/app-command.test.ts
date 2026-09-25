import { describe, expect, it } from "vitest";
import { APP_COMMAND_IDS, isAppCommandId, toAppCommand } from "../../src/domain/app-command.js";

describe("app commands", () => {
  it("has unique ids", () => {
    expect(new Set(APP_COMMAND_IDS).size).toBe(APP_COMMAND_IDS.length);
  });

  it("recognizes known ids only", () => {
    expect(isAppCommandId("repo.refresh")).toBe(true);
    expect(isAppCommandId("rm -rf")).toBe(false);
    expect(isAppCommandId(42)).toBe(false);
  });

  it("validates untrusted payloads", () => {
    expect(toAppCommand({ id: "repo.openRecent", args: ["/tmp/x"] })).toEqual({ id: "repo.openRecent", args: ["/tmp/x"] });
    expect(toAppCommand({ id: "repo.refresh" })).toEqual({ id: "repo.refresh" });
    expect(toAppCommand({ id: "nope" })).toBeUndefined();
    expect(toAppCommand({ id: "repo.refresh", args: [{}] })).toBeUndefined();
    expect(toAppCommand(undefined)).toBeUndefined();
    expect(toAppCommand({ id: "repo.refresh", args: "x" })).toBeUndefined();
  });
});
