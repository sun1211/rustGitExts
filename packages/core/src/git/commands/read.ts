/**
 * Read-only command catalog (architect §4.3 `git/commands`, Appendix B). Every command here has
 * `accessesRemote: false, changesRepoState: false`. Original: `Commands.cs`/`Commands.Arguments.cs`
 * read-side members, `RevisionReader.BuildArguments`, `GetAllChangedFilesOutputParser` callers.
 */
import { ArgumentBuilder, GitArgumentBuilder } from "../args/argument-builder.js";
import { LOG_RECORD_FORMAT, REF_FORMAT, STASH_RECORD_FORMAT } from "../formats.js";
import { readCommand, type GitCommand } from "./types.js";

/** `git --version` (Contract, convention §11.3). */
export function version(): GitCommand {
  return readCommand(["--version"]);
}

export interface LogOptions {
  /** Extra revision-range/filter args already built by `features/revision-filter`. */
  readonly extraArgs?: readonly string[];
  readonly maxCount?: number;
  /** `--skip=N` — rows already read by an earlier call (H6: lets a "load more" fetch only the new tail). */
  readonly skip?: number;
  readonly firstParentOnly?: boolean;
  readonly topoOrder?: boolean;
  /** `--` followed by these paths, to scope the log to a subtree. */
  readonly paths?: readonly string[];
  /** `--follow` — track a single file's history across renames. Git requires exactly one path with this. */
  readonly follow?: boolean;
}

/**
 * `git log` in the Contract format, `-z`-terminated (architect §9). `-c core.quotepath=false`
 * keeps non-ASCII file names in diffs unescaped; `--no-color` (via `-c color.ui=never`) and
 * `LC_ALL=C` (set by the runner) keep the output machine-readable.
 */
export function log(options: LogOptions = {}): GitCommand {
  const builder = new GitArgumentBuilder("log", { gitOptions: ["-c", "core.quotepath=false"] });
  builder
    .add(`--pretty=format:${LOG_RECORD_FORMAT}`)
    .add("-z")
    .addWhen(options.firstParentOnly === true, "--first-parent")
    .addWhen(options.topoOrder === true, "--topo-order")
    .addWhen(options.maxCount !== undefined, `--max-count=${options.maxCount}`)
    .addWhen(options.skip !== undefined && options.skip > 0, `--skip=${options.skip}`)
    .addWhen(options.follow === true, "--follow")
    .addRange(options.extraArgs ?? []);
  if (options.paths !== undefined && options.paths.length > 0) {
    builder.addPaths(options.paths);
  }
  return readCommand(builder.toArgv());
}

/**
 * `git rev-list [--topo-order] ...`: just the commit ids, in the order `log` would print them. Used to find
 * where one commit sits in a history without reading any commit's message (with a commit-graph file it is
 * ~10× cheaper than the same `log`).
 */
export function revListIds(options: LogOptions = {}): GitCommand {
  const builder = new GitArgumentBuilder("rev-list");
  builder
    .addWhen(options.firstParentOnly === true, "--first-parent")
    .addWhen(options.topoOrder === true, "--topo-order")
    .addWhen(options.maxCount !== undefined, `--max-count=${options.maxCount}`)
    .addRange(options.extraArgs ?? []);
  if (options.paths !== undefined && options.paths.length > 0) {
    builder.addPaths(options.paths);
  }
  return readCommand(builder.toArgv());
}

export interface StatusOptions {
  /** Background/watcher-triggered reads must not block on `index.lock` (convention §11.3). */
  readonly noOptionalLocks?: boolean;
  readonly includeUntracked?: boolean;
}

/** `git status --porcelain=2 -z` (Contract format, convention §11.2 — the only status format core parses). */
export function status(options: StatusOptions = {}): GitCommand {
  // --no-optional-locks is a *global* git option, so it must precede the subcommand name
  // (`git --no-optional-locks status ...`), not follow it — git rejects it as a `status` option.
  const builder = new GitArgumentBuilder("status", {
    gitOptions: options.noOptionalLocks === true ? ["--no-optional-locks"] : [],
  });
  builder.add("--porcelain=2").add("-z").addOneOf(options.includeUntracked !== false, "--untracked-files=all", "--untracked-files=no");
  return readCommand(builder.toArgv());
}

/** How `git diff` treats whitespace: `eol` = `--ignore-space-at-eol`, `change` = `-b`, `all` = `-w`. */
export type DiffWhitespaceMode = "eol" | "change" | "all";

export interface DiffOptions {
  readonly fromRevision?: string;
  readonly toRevision?: string;
  readonly staged?: boolean;
  readonly paths?: readonly string[];
  readonly whitespace?: DiffWhitespaceMode;
}

function whitespaceFlag(mode: DiffWhitespaceMode | undefined): string | undefined {
  switch (mode) {
    case "eol":
      return "--ignore-space-at-eol";
    case "change":
      return "-b";
    case "all":
      return "-w";
    default:
      return undefined;
  }
}

/** `git diff --name-status -z` between two revisions, or `--cached` for the index. */
export function diffNameStatus(options: DiffOptions = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("diff").add("--name-status").add("-M").add("-z").addWhen(options.staged === true, "--cached");
  builder.addAll(options.fromRevision, options.toRevision);
  if (options.paths !== undefined && options.paths.length > 0) {
    builder.addPaths(options.paths);
  }
  return readCommand(builder.toArgv());
}

/**
 * `git diff --numstat -M -z`: added/removed line counts per file, for a dirstat/summary view and the
 * per-file `+7 −2` in the changed-file list. `-M` matches `diffNameStatus` so both name a renamed
 * file the same way.
 */
export function diffNumstat(options: DiffOptions = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("diff").add("--numstat").add("-M").add("-z").addWhen(options.staged === true, "--cached");
  builder.addAll(options.fromRevision, options.toRevision);
  return readCommand(builder.toArgv());
}

/**
 * `git diff` full unified patch for one file between two sides. `noIndex` is for an untracked
 * file: it isn't in the index or any tree, so a normal `git diff` shows nothing for it — diffing
 * it against git's own `/dev/null` (recognized specially by git itself, not the filesystem, so
 * this works the same on Windows) instead produces the usual "whole file added" patch, which the
 * viewer already knows how to render (the same shape git already produces for a newly *staged*
 * file).
 */
export function diffFile(path: string, options: DiffOptions & { readonly contextLines?: number; readonly noIndex?: boolean } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder
    .add("diff")
    .addWhen(options.noIndex === true, "--no-index")
    .addWhen(options.staged === true, "--cached")
    .addWhen(options.contextLines !== undefined, `-U${options.contextLines}`)
    .addWhen(whitespaceFlag(options.whitespace) !== undefined, whitespaceFlag(options.whitespace) ?? "");
  if (options.noIndex === true) {
    builder.addPaths(["/dev/null", path]);
    return readCommand(builder.toArgv());
  }
  builder.addAll(options.fromRevision, options.toRevision);
  builder.addPaths([path]);
  return readCommand(builder.toArgv());
}

export type RefsFilter = "heads" | "remotes" | "tags" | "all";

/** `for-each-ref` with the Contract tab-separated `<objectId>\t<refname>` format. */
export function getRefs(filter: RefsFilter = "all"): GitCommand {
  const patterns: Record<RefsFilter, readonly string[]> = {
    heads: ["refs/heads/"],
    remotes: ["refs/remotes/"],
    tags: ["refs/tags/"],
    all: ["refs/heads/", "refs/remotes/", "refs/tags/"],
  };
  const builder = new ArgumentBuilder();
  builder.add("for-each-ref").add(`--format=${REF_FORMAT}`).addRange(patterns[filter]);
  return readCommand(builder.toArgv());
}

/** Tab-separated `<refname>\t<upstream>\t<track>` per local branch (see `parseBranchTracking`). */
const BRANCH_TRACKING_FORMAT = "%(refname)%09%(upstream)%09%(upstream:track,nobracket)";

/** `for-each-ref` over local branches with each one's upstream and ahead/behind text. */
export function branchTracking(): GitCommand {
  return readCommand(["for-each-ref", `--format=${BRANCH_TRACKING_FORMAT}`, "refs/heads/"]);
}

/** Full ref names of branches (local, and remote too when `remote` is set) that contain `objectId`. */
export function branchesContaining(objectId: string, options: { readonly remote?: boolean } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("branch").addWhen(options.remote === true, "-a").add("--contains").add(objectId).add("--format=%(refname)");
  return readCommand(builder.toArgv());
}

/**
 * Full ref names of every local branch, remote-tracking branch and tag that contains `objectId`, in ONE process
 * (`for-each-ref --contains`): the commit panel used to run `branch -a --contains` and `tag --contains`, each
 * walking the same history, which on a repository with thousands of refs was the slowest part of selecting a commit.
 */
export function refsContaining(objectId: string): GitCommand {
  return readCommand(["for-each-ref", "--contains", objectId, "--format=%(refname)", "refs/heads/", "refs/remotes/", "refs/tags/"]);
}

/** Names of the tags that contain `objectId`. */
export function tagsContaining(objectId: string): GitCommand {
  return readCommand(["tag", "--contains", objectId]);
}

/** `git ls-tree -z` — the file/directory listing at a revision. */
export function lsTree(revision: string, options: { readonly recursive?: boolean; readonly path?: string } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("ls-tree").addWhen(options.recursive === true, "-r").add("-z").add(revision);
  if (options.path !== undefined) {
    builder.addPaths([options.path]);
  }
  return readCommand(builder.toArgv());
}

/** `git ls-files --stage -z` — index entries with their stage number (for conflict listing). */
export function lsFilesStage(): GitCommand {
  return readCommand(["ls-files", "--stage", "-z"]);
}

/**
 * `git bisect log` — exits 0 (with a log of marks so far, possibly none) while a bisect session
 * is active, and non-zero ("We are not bisecting") otherwise. `GitModule.getState()` uses the
 * exit code alone, not the output, since `refs/bisect/*` don't exist yet right after `bisect
 * start` (before the first `good`/`bad` mark) and refs are the only other bisect signal.
 */
export function bisectLog(): GitCommand {
  return readCommand(["bisect", "log"]);
}

/** `git sparse-checkout list` — the current cone-mode patterns, one per line. */
export function sparseCheckoutList(): GitCommand {
  return readCommand(["sparse-checkout", "list"]);
}

/**
 * `git credential fill` — resolves a credential for a URL the same way fetch/pull/push/clone do
 * internally: through any configured credential helper, falling back to `GIT_ASKPASS` (convention
 * §7.6). Never writes anything; a read despite the name suggesting a mutation.
 */
export function credentialFill(): GitCommand {
  return readCommand(["credential", "fill"]);
}

/** `git blame --porcelain` for one file at a revision. */
export function blame(path: string, revision?: string): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("blame").add("--porcelain");
  builder.addWhen(revision !== undefined, revision ?? "");
  builder.addPaths([path]);
  return readCommand(builder.toArgv());
}

/** `git show <objectId>:<path>` — raw file content at a revision, or `<objectId>` for object content. */
export function showObject(spec: string): GitCommand {
  return readCommand(["show", spec]);
}

/** `git cat-file -p <objectId>` — object content by id, no revision walk needed. */
export function catFile(objectId: string): GitCommand {
  return readCommand(["cat-file", "-p", objectId]);
}

/** `git merge-base` between two or more revisions. */
export function mergeBase(revisions: readonly string[]): GitCommand {
  return readCommand(["merge-base", ...revisions]);
}

/**
 * `git cat-file --batch-check`: names on stdin, one answer line each (`<name> missing`, or `<id> <type> <size>`).
 * Lets "which of these refs exist?" be one process instead of one `rev-parse --verify` per ref.
 */
export function catFileBatchCheck(): GitCommand {
  return readCommand(["cat-file", "--batch-check"]);
}

/** `git rev-parse` for revision resolution, ref existence checks, and top-level path lookups. */
export function revParse(args: readonly string[]): GitCommand {
  return readCommand(["rev-parse", ...args]);
}

/**
 * `git commit-graph write --reachable --no-progress`: git's own lookup file for the commit graph
 * (what `git gc`/`git maintenance` write too). With it `git log --topo-order` streams from the top
 * instead of sorting the whole history first — ~15× faster on a 70k-commit repository. Only adds a
 * cache file under `objects/info`; refs, history and the working tree are untouched, so it is
 * flagged as a read (no repo-changed event, no cache invalidation).
 */
export function writeCommitGraph(options: { readonly split?: boolean } = {}): GitCommand {
  // `--split --size-multiple=4` appends a small graph file for the commits added since (the layout `git maintenance`
  // uses): it costs about the size of the new commits, not the whole history, and merges files only when they pile up
  const split = options.split === true ? ["--split", "--size-multiple=4"] : [];
  return readCommand(["commit-graph", "write", "--reachable", ...split, "--no-progress"]);
}

/**
 * `git ls-files -z --others --ignored --exclude-standard --directory`: the untracked-and-ignored paths, with a whole
 * folder listed as one entry (`dist/`) when nothing in it is tracked. The working-tree watcher skips events under
 * those folders (a build writes thousands of files there, none of which changes `git status`). A read: it only
 * looks at the index and the ignore rules.
 */
export function listIgnoredDirectories(): GitCommand {
  return readCommand(["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory"]);
}

/**
 * `git am --show-current-patch=diff`: exits 0 only while a `git am` session is stopped mid-way (there is
 * no pseudo-ref for it, unlike merge/cherry-pick/revert/rebase), and 128 ("Resolve operation not in
 * progress") otherwise, so the exit code is the signal. The diff output is ignored.
 */
export function amInProgress(): GitCommand {
  return readCommand(["am", "--show-current-patch=diff"]);
}

/** `git notes show` for the note attached to one commit (exit code 1 when it has none). */
export function notesShow(objectId: string): GitCommand {
  return readCommand(["notes", "show", objectId]);
}

/** `git describe` for the commit-info panel's "described as" field. */
export function describe(revision: string, options: { readonly tags?: boolean; readonly always?: boolean } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("describe").addWhen(options.tags === true, "--tags").addWhen(options.always === true, "--always").add(revision);
  return readCommand(builder.toArgv());
}

/** `git stash list -z` in the log format plus a `%gd` reflog selector, so entries parse like revisions. */
export function stashList(): GitCommand {
  return readCommand(["stash", "list", "-z", `--pretty=format:${STASH_RECORD_FORMAT}`]);
}

/**
 * `git reflog show -z` for one ref (default `HEAD`), with an explicit full-hash format —
 * `reflog show`'s default output abbreviates the commit id, which `parseReflogOutput` can't use.
 */
export function reflog(ref = "HEAD"): GitCommand {
  return readCommand(["reflog", "show", "-z", "--format=%H %gd: %gs", ref]);
}

/** `git remote -v` — configured remotes with their fetch/push URLs. */
export function remoteVerbose(): GitCommand {
  return readCommand(["remote", "-v"]);
}

/** `git worktree list --porcelain -z`. */
export function worktreeList(): GitCommand {
  return readCommand(["worktree", "list", "--porcelain", "-z"]);
}

/** `git submodule status --recursive`. */
export function submoduleStatus(): GitCommand {
  return readCommand(["submodule", "status", "--recursive"]);
}

/**
 * `git config -f .gitmodules --list -z`: reads `submodule.<name>.path`/`.url` straight out of
 * `.gitmodules`, since `git submodule status` never reports the remote URL itself.
 * `acceptExitCodes: [1]` at the call site covers a repo with no `.gitmodules` file at all.
 */
export function submoduleConfigList(): GitCommand {
  return readCommand(["config", "-f", ".gitmodules", "--list", "-z"]);
}

/** `git config --list -z --show-origin [--<scope>]`, for effective/layered settings reads. */
export function configList(scope?: "local" | "global" | "system" | "worktree"): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("config").add("--list").add("-z").add("--show-origin").addWhen(scope !== undefined, `--${scope}`);
  return readCommand(builder.toArgv());
}

/**
 * `git difftool --no-prompt [--cached] [<revision>...] [-- <path>]`: shows a diff in the user's external
 * diff tool. Mutating-flagged only in that it may block for as long as the tool stays open.
 */
export function difftool(options: { readonly revisions?: readonly string[]; readonly path?: string; readonly cached?: boolean }, configOverrides: readonly string[] = []): GitCommand {
  const builder = new ArgumentBuilder();
  for (const override of configOverrides) {
    builder.add("-c").add(override);
  }
  builder.add("difftool").add("--no-prompt").addWhen(options.cached === true, "--cached");
  for (const revision of options.revisions ?? []) {
    builder.add(revision);
  }
  if (options.path !== undefined) {
    builder.addPaths([options.path]);
  }
  return readCommand(builder.toArgv());
}

/** `git grep -n -I -z` — search tracked file contents. */
export function grep(pattern: string, options: { readonly ignoreCase?: boolean; readonly revision?: string } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("grep").add("-n").add("-I").add("-z").addWhen(options.ignoreCase === true, "-i").add(pattern);
  builder.addWhen(options.revision !== undefined, options.revision ?? "");
  return readCommand(builder.toArgv());
}
