/**
 * Remote-accessing command catalog (architect §4.3, Appendix B). Every command here has
 * `accessesRemote: true`. Original: `Commands.cs`/`Commands.Arguments.cs` remote-side members.
 */
import { ArgumentBuilder } from "../args/argument-builder.js";
import { toPosixPath } from "../args/path-utils.js";
import { mutateCommand, remoteCommand, type GitCommand } from "./types.js";

/** Tag handling for fetch/pull: git's default (tags reachable from fetched commits), none, or all. */
export type TagOption = "default" | "none" | "all";

export interface FetchOptions {
  readonly remote?: string;
  readonly branch?: string;
  readonly prune?: boolean;
  /** Also prune local tags that no longer exist on the remote (`--prune-tags`). */
  readonly pruneTags?: boolean;
  readonly fetchTags?: boolean;
  readonly tagOption?: TagOption;
  readonly all?: boolean;
  /** `--unshallow`: turn a shallow clone into a full one. */
  readonly unshallow?: boolean;
}

/** `git fetch [--all] [--prune] [--tags] [<remote> [<branch>]] --progress`. */
export function fetch(options: FetchOptions = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder
    .add("fetch")
    .addWhen(options.all === true, "--all")
    .addWhen(options.prune === true, "--prune")
    .addWhen(options.pruneTags === true, "--prune-tags")
    .addWhen(options.fetchTags === true || options.tagOption === "all", "--tags")
    .addWhen(options.tagOption === "none", "--no-tags")
    .addWhen(options.unshallow === true, "--unshallow")
    .add("--progress")
    .addWhen(options.remote !== undefined, options.remote ?? "")
    .addWhen(options.branch !== undefined, options.branch ?? "");
  return remoteCommand(builder.toArgv());
}

export type PullStrategy = "merge" | "rebase" | "fetch-only";

export interface PullOptions {
  readonly remote: string;
  readonly branch?: string;
  readonly strategy: PullStrategy;
  readonly autoStash?: boolean;
  readonly prune?: boolean;
  readonly pruneTags?: boolean;
  readonly tagOption?: TagOption;
  readonly unshallow?: boolean;
}

/** `git pull [--rebase|--no-rebase|--ff-only] [--autostash] <remote> [<branch>] --progress`. */
export function pull(options: PullOptions): GitCommand {
  if (options.strategy === "fetch-only") {
    const fetchOptions = {
      remote: options.remote,
      ...(options.prune === undefined ? {} : { prune: options.prune }),
      ...(options.pruneTags === undefined ? {} : { pruneTags: options.pruneTags }),
      ...(options.tagOption === undefined ? {} : { tagOption: options.tagOption }),
      ...(options.unshallow === undefined ? {} : { unshallow: options.unshallow }),
    };
    return options.branch === undefined ? fetch(fetchOptions) : fetch({ ...fetchOptions, branch: options.branch });
  }
  const builder = new ArgumentBuilder();
  builder
    .add("pull")
    .addOneOf(options.strategy === "rebase", "--rebase", "--no-rebase")
    .addWhen(options.autoStash === true, "--autostash")
    .addWhen(options.prune === true, "--prune")
    .addWhen(options.pruneTags === true, "--prune-tags")
    .addWhen(options.tagOption === "all", "--tags")
    .addWhen(options.tagOption === "none", "--no-tags")
    .addWhen(options.unshallow === true, "--unshallow")
    .add("--progress")
    .add(options.remote)
    .addWhen(options.branch !== undefined, options.branch ?? "");
  return remoteCommand(builder.toArgv());
}

/**
 * How to handle a push that would overwrite commits on the remote. Defaults to `"none"`: a
 * plain push, so a normal non-fast-forward push is rejected rather than silently overwriting a
 * colleague's commits. Convention §11.4 says *when the caller forces*, prefer
 * `--force-with-lease` over `--force` — it does not mean every push should force.
 */
export type ForcePushMode = "none" | "force-with-lease" | "force";

function forcePushToken(mode: ForcePushMode): string | undefined {
  switch (mode) {
    case "force-with-lease":
      return "--force-with-lease";
    case "force":
      return "--force";
    case "none":
    default:
      return undefined;
  }
}

export interface PushOptions {
  readonly remote: string;
  readonly fromBranch: string;
  readonly toBranch?: string;
  readonly force?: ForcePushMode;
  readonly track?: boolean;
}

/** `git push [--force[-with-lease]] [-u] <remote> <from>[:<to>] --progress` (Original: Commands.Push). */
export function push(options: PushOptions): GitCommand {
  const builder = new ArgumentBuilder();
  const fromBranch = options.fromBranch.length === 0 && options.toBranch !== undefined ? "HEAD" : options.fromBranch;
  builder
    .add("push")
    .add(forcePushToken(options.force ?? "none"))
    .addWhen(options.track === true, "-u")
    .add("--progress")
    .add(toPosixPath(options.remote).trim());
  builder.add(options.toBranch !== undefined ? `${fromBranch}:${options.toBranch}` : fromBranch);
  return remoteCommand(builder.toArgv());
}

/** `git push [--force[-with-lease]] -u --all <remote> --progress`. */
export function pushAll(remote: string, options: { readonly force?: ForcePushMode; readonly track?: boolean } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder
    .add("push")
    .add(forcePushToken(options.force ?? "none"))
    .addWhen(options.track === true, "-u")
    .add("--progress")
    .add("--all")
    .add(toPosixPath(remote).trim());
  return remoteCommand(builder.toArgv());
}

/** `git push [--force[-with-lease]] <remote> --tags --progress`, or one `tag <name>`. */
export function pushTag(remote: string, options: { readonly tag?: string; readonly all?: boolean; readonly force?: ForcePushMode } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("push").add(forcePushToken(options.force ?? "none")).add("--progress").add(toPosixPath(remote).trim());
  if (options.all === true) {
    builder.add("--tags");
  } else if (options.tag !== undefined) {
    builder.add(`tag`).add(options.tag.replaceAll(" ", ""));
  }
  return remoteCommand(builder.toArgv());
}

export interface PushRef {
  readonly localBranch: string;
  readonly remoteBranch: string | undefined;
  readonly force?: ForcePushMode;
  /** `true` deletes `remoteBranch` (`git push <remote> :<remoteBranch>`). */
  readonly delete?: boolean;
}

/** `git push <remote> <ref1> <ref2> ...` — several branch pushes in one call (Original: Commands.PushMultiple/GitPush). */
export function pushMultiple(remote: string, refs: readonly PushRef[]): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("push").add("--progress").add(toPosixPath(remote).trim());
  for (const ref of refs) {
    if (ref.delete === true && ref.remoteBranch !== undefined) {
      // A fully qualified ref (`refs/tags/v1`, used to delete a remote tag) must not get another `refs/heads/` in front
      builder.add(ref.remoteBranch.startsWith("refs/") ? `:${ref.remoteBranch}` : `:refs/heads/${ref.remoteBranch}`);
      continue;
    }
    builder.add(forcePushToken(ref.force ?? "none"));
    builder.add(ref.remoteBranch !== undefined ? `${ref.localBranch}:${ref.remoteBranch}` : ref.localBranch);
  }
  return remoteCommand(builder.toArgv());
}

/** `git push <remote> :refs/heads/<name>` for each name — deletes remote branches. */
export function deleteRemoteBranches(remote: string, branchLocalNames: readonly string[]): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("push").add(remote);
  for (const name of branchLocalNames) {
    builder.add(`:refs/heads/${name}`);
  }
  return remoteCommand(builder.toArgv());
}

export interface CloneOptions {
  readonly bare?: boolean;
  readonly initSubmodules?: boolean;
  /** `undefined`: remote HEAD (default). `null`-equivalent is not used (convention §7); pass `noCheckout: true` instead. */
  readonly branch?: string;
  readonly noCheckout?: boolean;
  readonly depth?: number;
  readonly singleBranch?: boolean;
}

/** `git clone -v [--bare] [--recurse-submodules] [--depth N] [--single-branch] --progress [--branch B] <from> <to>`. */
export function clone(fromPath: string, toPath: string, options: CloneOptions = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder
    .add("clone")
    .add("-v")
    .addWhen(options.bare === true, "--bare")
    .addWhen(options.initSubmodules === true, "--recurse-submodules")
    .addWhen(options.depth !== undefined, `--depth`)
    .addWhen(options.depth !== undefined, options.depth !== undefined ? String(options.depth) : "")
    .addWhen(options.singleBranch === true, "--single-branch")
    .addWhen(options.singleBranch === false, "--no-single-branch")
    .add("--progress")
    .addWhen(options.noCheckout === true, "--no-checkout")
    .addWhen(options.branch !== undefined && options.branch.length > 0, "--branch")
    .addWhen(options.branch !== undefined && options.branch.length > 0, options.branch ?? "")
    .add(fromPath.trim())
    .add(toPath.trim());
  return remoteCommand(builder.toArgv());
}

// ---------------------------------------------------------------------------
// Remote configuration — local config edits, no network access
// ---------------------------------------------------------------------------

export function addRemote(name: string, url: string): GitCommand {
  return mutateCommand(["remote", "add", name, url]);
}
export function removeRemote(name: string): GitCommand {
  return mutateCommand(["remote", "remove", name]);
}
export function renameRemote(name: string, newName: string): GitCommand {
  return mutateCommand(["remote", "rename", name, newName]);
}
export function setRemoteUrl(name: string, url: string, options: { readonly push?: boolean } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("remote").add("set-url").addWhen(options.push === true, "--push").add(name).add(url);
  return mutateCommand(builder.toArgv());
}
export function pruneRemote(name: string): GitCommand {
  return remoteCommand(["remote", "prune", name]);
}
