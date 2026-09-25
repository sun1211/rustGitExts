import { describe, expect, it } from "vitest";
import { substituteScriptTokens, type ScriptContext } from "../../../src/features/scripts/tokens.js";

function baseContext(overrides: Partial<ScriptContext> = {}): ScriptContext {
  return { workingDir: "/repo", repoName: "repo", ...overrides };
}

describe("substituteScriptTokens", () => {
  it("substitutes selected-revision tokens", async () => {
    const ctx = baseContext({
      selected: {
        hash: "abc123",
        subject: "Fix bug",
        message: "Fix bug\n\nDetails",
        author: "Alice",
        committer: "Alice",
        authorDate: "2024-01-01",
        commitDate: "2024-01-01",
        branch: "feature",
      },
    });
    const result = await substituteScriptTokens("commit {sHash} on {sBranch}: {sSubject}", ctx);
    expect(result).toBe("commit abc123 on feature: Fix bug");
  });

  it("substitutes current-checkout tokens", async () => {
    const ctx = baseContext({
      current: { hash: "def456", branch: "main", subject: "s", message: "m", author: "a", committer: "c", authorDate: "d", commitDate: "d" },
    });
    expect(await substituteScriptTokens("{cBranch}@{cHash}", ctx)).toBe("main@def456");
  });

  it("substitutes WorkingDir/RepoName/UserFiles", async () => {
    const ctx = baseContext({ userFiles: ["a.txt", "b.txt"] });
    expect(await substituteScriptTokens("{WorkingDir} {RepoName} {UserFiles}", ctx)).toBe("/repo repo a.txt b.txt");
  });

  it("prompts for {UserInput:label=default} and uses the answer", async () => {
    const ctx = baseContext({ promptUserInput: async (label, defaultValue) => `${label}:${defaultValue}:answered` });
    expect(await substituteScriptTokens("tag {UserInput:Tag name=v1.0}", ctx)).toBe("tag Tag name:v1.0:answered");
  });

  it("falls back to the default value when no prompt handler is given", async () => {
    const ctx = baseContext();
    expect(await substituteScriptTokens("{UserInput:Label=fallback}", ctx)).toBe("fallback");
  });

  it("leaves an unrecognized token untouched", async () => {
    const ctx = baseContext();
    expect(await substituteScriptTokens("run {notAToken}", ctx)).toBe("run {notAToken}");
  });

  it("replaces every occurrence of a repeated token", async () => {
    const ctx = baseContext({ selected: { hash: "abc", subject: "s", message: "m", author: "a", committer: "c", authorDate: "d", commitDate: "d" } });
    expect(await substituteScriptTokens("{sHash} and {sHash}", ctx)).toBe("abc and abc");
  });

  it("empty selected/current fields become empty strings, not 'undefined'", async () => {
    const ctx = baseContext();
    expect(await substituteScriptTokens("[{sHash}][{cBranch}]", ctx)).toBe("[][]");
  });
});
