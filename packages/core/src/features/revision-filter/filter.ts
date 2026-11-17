/**
 * Revision filter model → `git log` args (architect §4.3 `features/revision-filter`). Original:
 * `FilterInfo`, `FormRevisionFilter`, `RevisionReader.BuildArguments` (a reduced port: the common
 * filter fields, not the original's full filter-string mini-language).
 */
import type { LogOptions } from "../../git/commands/index.js";

export interface RevisionFilter {
  /** Branch/ref names or revision-range expressions (e.g. `"main"`, `"main..feature"`); empty = current branch/HEAD. */
  readonly revisions?: readonly string[];
  /** `true` = every branch (`git log --all`). */
  readonly allBranches?: boolean;
  readonly paths?: readonly string[];
  /** Track a single file's history across renames (`git log --follow`); only meaningful with exactly one path. */
  readonly follow?: boolean;
  readonly author?: string;
  readonly committer?: string;
  /** Matched against the commit message (`--grep`). */
  readonly messagePattern?: string;
  /** Matched against the actual diff content (`-S`/`-G` semantics via `--pickaxe-regex` when `messagePattern` isn't enough) */
  readonly diffContainsPattern?: string;
  /**
   * Match the author, committer, message and diff patterns without regard to letter case
   * (`--regexp-ignore-case`; original `FilterInfo.IgnoreCase`). A global flag of the walk, so it covers every pattern.
   */
  readonly ignoreCase?: boolean;
  /**
   * Read the author, committer, message and diff patterns as extended regular expressions (`--extended-regexp`).
   * Set together with a pattern from `buildTextPattern`, which is always one; a global flag, like `ignoreCase`.
   */
  readonly extendedRegexp?: boolean;
  readonly since?: Date;
  readonly until?: Date;
  readonly firstParentOnly?: boolean;
  /** `false` hides merge commits (`--no-merges`); `undefined`/`true` shows them. */
  readonly showMerges?: boolean;
  readonly maxCount?: number;
  /**
   * Trim each message to a short preview (`previewRevisionBody`). For big list views (the Browse
   * grid) that only show subjects plus a hover preview; dialogs that work on full messages leave it off.
   */
  readonly previewBodies?: boolean;
}

function formatGitDate(date: Date): string {
  // ISO 8601 is one of the formats `git log --since/--until` accepts unambiguously.
  return date.toISOString();
}

/** Builds the `LogOptions` for `commands.log()` from a filter (convention §11.1: argv only via a builder). */
export function buildLogOptionsFromFilter(filter: RevisionFilter): LogOptions {
  const extraArgs: string[] = [];

  extraArgs.push(...(filter.revisions ?? []));
  if (filter.allBranches === true) {
    extraArgs.push("--all");
  }
  // The dialect and case flags come before the patterns they apply to (git reads them for the whole walk, but
  // a reader of the command line should see them first)
  if (filter.extendedRegexp === true) {
    extraArgs.push("--extended-regexp");
  }
  // Case-insensitive matching is git's opt-in, so a filter that does not ask for it stays case-sensitive
  if (filter.ignoreCase === true) {
    extraArgs.push("--regexp-ignore-case");
  }
  if (filter.author !== undefined && filter.author.length > 0) {
    extraArgs.push(`--author=${filter.author}`);
  }
  if (filter.committer !== undefined && filter.committer.length > 0) {
    extraArgs.push(`--committer=${filter.committer}`);
  }
  if (filter.messagePattern !== undefined && filter.messagePattern.length > 0) {
    extraArgs.push(`--grep=${filter.messagePattern}`);
  }
  if (filter.diffContainsPattern !== undefined && filter.diffContainsPattern.length > 0) {
    extraArgs.push(`-G${filter.diffContainsPattern}`);
  }
  if (filter.since !== undefined) {
    extraArgs.push(`--since=${formatGitDate(filter.since)}`);
  }
  if (filter.until !== undefined) {
    extraArgs.push(`--until=${formatGitDate(filter.until)}`);
  }
  if (filter.showMerges === false) {
    extraArgs.push("--no-merges");
  }

  // `git log` refuses `--topo-order` together with `--walk-reflogs` ("cannot combine --walk-reflogs with
  // history-limiting options"): the reflog is already a linear, newest-first list, so keep git's own order
  const isReflogWalk = extraArgs.includes("--walk-reflogs");

  return {
    extraArgs,
    topoOrder: !isReflogWalk,
    ...(filter.firstParentOnly !== undefined ? { firstParentOnly: filter.firstParentOnly } : {}),
    ...(filter.maxCount !== undefined ? { maxCount: filter.maxCount } : {}),
    ...(filter.paths !== undefined && filter.paths.length > 0 ? { paths: filter.paths } : {}),
    ...(filter.follow === true && filter.paths?.length === 1 ? { follow: true } : {}),
  };
}
