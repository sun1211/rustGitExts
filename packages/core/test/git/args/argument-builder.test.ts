import { describe, expect, it } from "vitest";
import { ArgumentBuilder, GitArgumentBuilder } from "../../../src/git/args/argument-builder.js";

describe("ArgumentBuilder", () => {
  it("skips undefined and blank tokens", () => {
    const builder = new ArgumentBuilder();
    builder.add(undefined).add("").add("   ").add("--amend");
    expect(builder.toArgv()).toEqual(["--amend"]);
    expect(builder.isEmpty).toBe(false);
  });

  it("is empty with no tokens added", () => {
    expect(new ArgumentBuilder().isEmpty).toBe(true);
  });

  it("addWhen only adds the token when the condition is true", () => {
    const builder = new ArgumentBuilder();
    builder.addWhen(false, "--force").addWhen(true, "--amend");
    expect(builder.toArgv()).toEqual(["--amend"]);
  });

  it("addOneOf selects between two tokens", () => {
    expect(new ArgumentBuilder().addOneOf(true, "--up", "--down").toArgv()).toEqual(["--up"]);
    expect(new ArgumentBuilder().addOneOf(false, "--up", "--down").toArgv()).toEqual(["--down"]);
  });

  it("addAll and addRange skip blanks and preserve order", () => {
    expect(new ArgumentBuilder().addAll("a", undefined, "b").toArgv()).toEqual(["a", "b"]);
    expect(new ArgumentBuilder().addRange(["x", "", "y"]).toArgv()).toEqual(["x", "y"]);
  });

  it("addPaths inserts -- before paths, and adds nothing for an empty list", () => {
    expect(new ArgumentBuilder().add("status").addPaths(["a.txt", "b.txt"]).toArgv()).toEqual([
      "status",
      "--",
      "a.txt",
      "b.txt",
    ]);
    expect(new ArgumentBuilder().add("status").addPaths([]).toArgv()).toEqual(["status"]);
  });
});

describe("GitArgumentBuilder", () => {
  it("rejects an invalid command name", () => {
    expect(() => new GitArgumentBuilder("Not Valid!")).toThrow(/invalid characters/);
  });

  it("places the command name before its own arguments", () => {
    const builder = new GitArgumentBuilder("commit");
    builder.add("--amend");
    expect(builder.toArgv()).toEqual(["commit", "--amend"]);
  });

  it("places -c config items before the command, each as two argv tokens", () => {
    const builder = new GitArgumentBuilder("status");
    builder.addConfig({ key: "core.quotepath", value: "false" });
    expect(builder.toArgv()).toEqual(["-c", "core.quotepath=false", "status"]);
  });

  it("replaces a config item with the same key instead of duplicating it", () => {
    const builder = new GitArgumentBuilder("status");
    builder.addConfig({ key: "color.ui", value: "always" });
    builder.addConfig({ key: "color.ui", value: "never" });
    expect(builder.toArgv()).toEqual(["-c", "color.ui=never", "status"]);
  });

  it("places gitOptions (e.g. --no-optional-locks) before -c items and the command", () => {
    const builder = new GitArgumentBuilder("status", { gitOptions: ["--no-optional-locks"] });
    expect(builder.toArgv()).toEqual(["--no-optional-locks", "status"]);
  });

  it("rejects a malformed config key", () => {
    const builder = new GitArgumentBuilder("status");
    expect(() => builder.addConfig({ key: "not-a-section-key", value: "x" })).toThrow(/section\.name/);
  });
});
