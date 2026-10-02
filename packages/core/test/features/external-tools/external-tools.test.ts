import { describe, expect, it } from "vitest";
import { createConfigLookup, defaultToolCommand, isBuiltinTool, readToolConfig, toolNameFromPath } from "../../../src/features/external-tools/index.js";
import { commands } from "../../../src/git/commands/index.js";

const lookup = (values: Record<string, string>) => createConfigLookup(Object.entries(values).map(([key, value]) => ({ key, value })));

describe("external tools", () => {
  it("falls back from diff.tool to merge.tool like git difftool", () => {
    expect(readToolConfig("difftool", lookup({ "merge.tool": "meld" })).tool).toBe("meld");
  });

  it("turns the generic path/cmd keys into -c overrides only when the tool-specific key is absent", () => {
    const generic = readToolConfig("difftool", lookup({ "diff.tool": "t", "difftool.cmd": "run", "difftool.path": "/p" }));
    expect(generic.overrides).toEqual(["difftool.t.path=/p", "difftool.t.cmd=run"]);
    const specific = readToolConfig("difftool", lookup({ "diff.tool": "t", "difftool.t.cmd": "own", "difftool.cmd": "run" }));
    expect(specific.overrides).toEqual([]);
  });

  it("builds the git argv with the overrides before the subcommand", () => {
    expect(commands.mergetool("a.txt", ["mergetool.t.cmd=run"]).argv).toEqual(["-c", "mergetool.t.cmd=run", "mergetool", "--no-prompt", "--", "a.txt"]);
    expect(commands.difftool({ revisions: ["abc^!"], path: "a.txt" }).argv).toEqual(["difftool", "--no-prompt", "abc^!", "--", "a.txt"]);
    expect(commands.difftool({ cached: true }).argv).toEqual(["difftool", "--no-prompt", "--cached"]);
  });

  it("names a custom tool after its executable and gives it a command template", () => {
    expect(toolNameFromPath("/Apps/My Diff.exe")).toBe("My-Diff");
    expect(isBuiltinTool("meld")).toBe(true);
    expect(isBuiltinTool("my-diff")).toBe(false);
    expect(defaultToolCommand("difftool", "/x/d")).toBe('"/x/d" "$LOCAL" "$REMOTE"');
  });
});
