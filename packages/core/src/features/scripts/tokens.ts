/**
 * Script token substitution (architect Appendix D). Pure over a `ScriptContext` the caller
 * assembles from real git data — this module never touches `GitRepository` itself.
 */

/** The subset of a revision's fields a script token can reference (selected `s*` or checkout `c*`). */
export interface ScriptRevisionContext {
  readonly hash: string;
  readonly tag?: string;
  readonly branch?: string;
  readonly localBranch?: string;
  readonly remoteBranch?: string;
  readonly remoteBranchName?: string;
  readonly remote?: string;
  readonly remoteUrl?: string;
  readonly remotePathFromUrl?: string;
  readonly subject: string;
  readonly message: string;
  readonly author: string;
  readonly committer: string;
  readonly authorDate: string;
  readonly commitDate: string;
}

export interface ScriptContext {
  /** The revision(s) selected in the history grid, if any (`{sHash}`/`{sHashes}`/...). */
  readonly selected?: ScriptRevisionContext;
  readonly selectedHashes?: readonly string[];
  /** The currently checked-out revision (`{cHash}`/...). */
  readonly current?: ScriptRevisionContext;
  readonly workingDir: string;
  readonly repoName: string;
  readonly userFiles?: readonly string[];
  readonly pluginName?: string;
  /** Answers `{UserInput:label=default}` — the UI prompts and returns what the user typed, or the default if they don't. */
  readonly promptUserInput?: (label: string, defaultValue: string) => Promise<string>;
}

const REVISION_FIELD_SUFFIXES: Readonly<Record<string, keyof ScriptRevisionContext>> = {
  Hash: "hash",
  Tag: "tag",
  Branch: "branch",
  LocalBranch: "localBranch",
  RemoteBranch: "remoteBranch",
  RemoteBranchName: "remoteBranchName",
  Subject: "subject",
  Message: "message",
  Author: "author",
  Committer: "committer",
  AuthorDate: "authorDate",
  CommitDate: "commitDate",
};

function resolveRevisionField(revision: ScriptRevisionContext | undefined, field: keyof ScriptRevisionContext): string {
  return revision?.[field] ?? "";
}

/** `{sRemote}`/`{sRemoteUrl}`/`{sRemotePathFromUrl}` and their `c*` equivalents (`cDefaultRemote*`) live outside the shared suffix table since their token names diverge. */
function resolveSpecialToken(token: string, ctx: ScriptContext): string | undefined {
  switch (token) {
    case "sHash":
      return ctx.selected?.hash ?? "";
    case "sHashes":
      return (ctx.selectedHashes ?? []).join(" ");
    case "sRemote":
      return ctx.selected?.remote ?? "";
    case "sRemoteUrl":
      return ctx.selected?.remoteUrl ?? "";
    case "sRemotePathFromUrl":
      return ctx.selected?.remotePathFromUrl ?? "";
    case "cHash":
      return ctx.current?.hash ?? "";
    case "cDefaultRemote":
      return ctx.current?.remote ?? "";
    case "cDefaultRemoteUrl":
      return ctx.current?.remoteUrl ?? "";
    case "cDefaultRemotePathFromUrl":
      return ctx.current?.remotePathFromUrl ?? "";
    case "WorkingDir":
      return ctx.workingDir;
    case "RepoName":
      return ctx.repoName;
    case "UserFiles":
      return (ctx.userFiles ?? []).join(" ");
    case "plugin.name":
      return ctx.pluginName ?? "";
    default:
      return undefined;
  }
}

function resolvePlainToken(token: string, ctx: ScriptContext): string | undefined {
  const special = resolveSpecialToken(token, ctx);
  if (special !== undefined) {
    return special;
  }
  if (token.startsWith("s") && token.length > 1) {
    const field = REVISION_FIELD_SUFFIXES[token.slice(1)];
    if (field !== undefined) {
      return resolveRevisionField(ctx.selected, field);
    }
  }
  if (token.startsWith("c") && token.length > 1) {
    const field = REVISION_FIELD_SUFFIXES[token.slice(1)];
    if (field !== undefined) {
      return resolveRevisionField(ctx.current, field);
    }
  }
  return undefined;
}

const USER_INPUT_PATTERN = /^UserInput:([^=]*)=(.*)$/s;
const TOKEN_PATTERN = /\{([^{}]+)\}/g;

/**
 * Replaces every `{token}` in `template` with its value from `ctx` (architect Appendix D). An
 * unrecognized token is left as-is (a typo in a user's script shouldn't silently vanish into
 * nothing). `{UserInput:label=default}` prompts via `ctx.promptUserInput` and awaits the answer.
 */
export async function substituteScriptTokens(template: string, ctx: ScriptContext): Promise<string> {
  const matches = [...template.matchAll(TOKEN_PATTERN)];
  let result = template;
  for (const match of matches) {
    const fullMatch = match[0];
    const token = match[1] ?? "";
    const userInputMatch = USER_INPUT_PATTERN.exec(token);
    let replacement: string | undefined;
    if (userInputMatch !== undefined && userInputMatch !== null) {
      const [, label, defaultValue] = userInputMatch;
      replacement = ctx.promptUserInput !== undefined ? await ctx.promptUserInput(label ?? "", defaultValue ?? "") : (defaultValue ?? "");
    } else {
      replacement = resolvePlainToken(token, ctx);
    }
    if (replacement !== undefined) {
      result = result.replace(fullMatch, replacement);
    }
  }
  return result;
}
