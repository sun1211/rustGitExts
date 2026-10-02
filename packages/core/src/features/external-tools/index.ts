/**
 * External tools (mergetool, difftool): the `-c` overrides that make git honour the generic
 * `mergetool.path` / `difftool.cmd` keys the Config settings page edits, and the helpers behind its
 * Browse button. Pure: the caller supplies the config lookup.
 */
export type ExternalToolKind = "editor" | "mergetool" | "difftool";

export interface ExternalToolConfig {
  /** `merge.tool` / `diff.tool`. */
  readonly tool: string | undefined;
  /** Generic `mergetool.path`/`.cmd` values git itself would ignore, to pass as `-c` overrides. */
  readonly overrides: readonly string[];
}

export type ConfigLookup = (key: string) => string | undefined;

/** Tool names git ships a driver for (`git mergetool --tool-help`); anything else needs a custom `cmd`. */
const GIT_BUILTIN_TOOLS: ReadonlySet<string> = new Set([
  "vimdiff", "vimdiff1", "vimdiff2", "vimdiff3", "nvimdiff", "nvimdiff1", "nvimdiff2", "nvimdiff3",
  "gvimdiff", "gvimdiff1", "gvimdiff2", "gvimdiff3", "vscode", "bc", "bc3", "bc4", "emerge", "winmerge", "araxis",
  "opendiff", "kdiff3", "meld", "p4merge", "xxdiff", "tkdiff", "diffuse", "diffmerge", "ecmerge", "examdiff",
  "guiffy", "kompare", "tortoisemerge", "smerge", "codecompare", "deltawalker",
]);

export function isBuiltinTool(tool: string): boolean {
  return GIT_BUILTIN_TOOLS.has(tool);
}

/** A tool name for an arbitrary executable: its file name without extension (`/x/My Diff.exe` → `My-Diff`). */
export function toolNameFromPath(executable: string): string {
  const fileName = executable.split(/[\\/]/).pop() ?? executable;
  return fileName.replace(/\.(exe|cmd|bat|app|sh)$/i, "").replace(/\s+/g, "-");
}

/** The custom `cmd` that runs `executable` as `kind` (git substitutes $BASE/$LOCAL/$REMOTE/$MERGED). */
export function defaultToolCommand(kind: "mergetool" | "difftool", executable: string): string {
  const args = kind === "mergetool" ? '"$LOCAL" "$REMOTE" "$BASE" "$MERGED"' : '"$LOCAL" "$REMOTE"';
  return `"${executable}" ${args}`;
}

function nonEmpty(value: string | undefined): string | undefined {
  const trimmed = value?.trim();
  return trimmed === undefined || trimmed.length === 0 ? undefined : trimmed;
}

/** Reads the selected tool and the generic path/cmd git would ignore, as `-c` overrides. */
export function readToolConfig(kind: "mergetool" | "difftool", lookup: ConfigLookup): ExternalToolConfig {
  // git's own fallback: with no `diff.tool`, `git difftool` uses `merge.tool`
  const tool = nonEmpty(lookup(kind === "mergetool" ? "merge.tool" : "diff.tool")) ?? (kind === "difftool" ? nonEmpty(lookup("merge.tool")) : undefined);
  if (tool === undefined) {
    return { tool, overrides: [] };
  }
  const overrides: string[] = [];
  // git only reads `<kind>.<tool>.path|cmd`; the settings page edits the generic keys, so feed them in
  for (const field of ["path", "cmd"]) {
    const specific = nonEmpty(lookup(`${kind}.${tool}.${field}`));
    const generic = nonEmpty(lookup(`${kind}.${field}`));
    if (specific === undefined && generic !== undefined) {
      overrides.push(`${kind}.${tool}.${field}=${generic}`);
    }
  }
  return { tool, overrides };
}

/** A config lookup over `git config --list` entries: the last entry for a key wins, like git. */
export function createConfigLookup(entries: readonly { readonly key: string; readonly value: string }[]): ConfigLookup {
  return (key) => {
    let value: string | undefined;
    for (const entry of entries) {
      if (entry.key === key) {
        value = entry.value;
      }
    }
    return value;
  };
}
