import { describe, expect, it } from "vitest";
import { buildScriptExecutionPlan, splitScriptArguments } from "../../../src/features/scripts/execution.js";
import type { ScriptDefinition } from "../../../src/features/scripts/schema.js";
import type { ScriptContext } from "../../../src/features/scripts/tokens.js";

function makeScript(overrides: Partial<ScriptDefinition> = {}): ScriptDefinition {
  return { id: "1", name: "test", command: "echo", arguments: "", event: undefined, enabled: true, askConfirmation: true, runInBackground: false, ...overrides };
}

describe("splitScriptArguments", () => {
  it("splits on whitespace", () => {
    expect(splitScriptArguments("a b c")).toEqual(["a", "b", "c"]);
  });
  it("keeps a double-quoted segment as one argument", () => {
    expect(splitScriptArguments('commit -m "fix the thing"')).toEqual(["commit", "-m", "fix the thing"]);
  });
  it("returns an empty array for empty/blank text", () => {
    expect(splitScriptArguments("")).toEqual([]);
    expect(splitScriptArguments("   ")).toEqual([]);
  });
});

describe("buildScriptExecutionPlan", () => {
  it("substitutes tokens in both command and arguments, then splits argv", async () => {
    const ctx: ScriptContext = { workingDir: "/repo", repoName: "repo", current: { hash: "abc", branch: "main", subject: "s", message: "m", author: "a", committer: "c", authorDate: "d", commitDate: "d" } };
    const script = makeScript({ command: "notify-send", arguments: '"On branch {cBranch}"' });
    const plan = await buildScriptExecutionPlan(script, ctx);
    expect(plan.command).toBe("notify-send");
    expect(plan.args).toEqual(["On branch main"]);
    expect(plan.cwd).toBe("/repo");
  });
});
