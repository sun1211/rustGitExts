/**
 * Local-mutation command catalog (architect §4.3, Appendix B). Every command here has
 * `accessesRemote: false, changesRepoState: true`. Original: `Commands.cs`/`Commands.Arguments.cs`
 * local-side members.
 */
import { ArgumentBuilder, GitArgumentBuilder } from "../args/argument-builder.js";
import { mutateCommand, readCommand, type GitCommand } from "./types.js";

// ---------------------------------------------------------------------------
// Staging
// ---------------------------------------------------------------------------

/** `git add --` for one or more paths. */
export function stageFiles(paths: readonly string[]): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("add").addPaths(paths);
  return mutateCommand(builder.toArgv());
}

/** `git restore --staged --` (falls back cleanly on git ≥ 2.23; unstages without touching the working tree). */
export function unstageFiles(paths: readonly string[]): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("restore").add("--staged").addPaths(paths);
  return mutateCommand(builder.toArgv());
}

/** `git update-index --assume-unchanged --`. */
export function assumeUnchangedFiles(paths: readonly string[], assumeUnchanged: boolean): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("update-index").add(assumeUnchanged ? "--assume-unchanged" : "--no-assume-unchanged").addPaths(paths);
  return mutateCommand(builder.toArgv());
}

/** `git update-index --skip-worktree --`. */
export function skipWorktreeFiles(paths: readonly string[], skip: boolean): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("update-index").add(skip ? "--skip-worktree" : "--no-skip-worktree").addPaths(paths);
  return mutateCommand(builder.toArgv());
}

/** `git rm --cached --` — stop tracking a file without deleting it from the working tree. */
export function stopTrackingFile(path: string): GitCommand {
  return mutateCommand(["rm", "--cached", "--", path]);
}

/** `git checkout -- <paths>` (discard working-tree changes to specific files). */
export function checkoutFiles(paths: readonly string[], revision?: string): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("checkout").addWhen(revision !== undefined, revision ?? "").addPaths(paths);
  return mutateCommand(builder.toArgv());
}

// ---------------------------------------------------------------------------
// Commit
// ---------------------------------------------------------------------------

export interface CommitOptions {
  readonly amend?: boolean;
  readonly signOff?: boolean;
  readonly author?: string;
  /** Path to a file already written with the message (core writes it before running the command). */
  readonly messageFile?: string;
  readonly noVerify?: boolean;
  /** `undefined` = use git's configured default; `true`/`false` force sign on/off. */
  readonly gpgSign?: boolean;
  readonly gpgKeyId?: string;
  readonly allowEmpty?: boolean;
  readonly resetAuthor?: boolean;
}

/** `git commit -F <messageFile> ...` — the message is always passed via file, never `-m` (avoids shell/arg-length issues). */
export function commit(options: CommitOptions): GitCommand {
  const builder = new GitArgumentBuilder("commit");
  builder
    .addWhen(options.amend === true, "--amend")
    // `--no-verify` only by explicit user choice (convention §11.4); hooks run by default otherwise.
    .addWhen(options.noVerify === true, "--no-verify")
    .addWhen(options.signOff === true, "--signoff")
    .addWhen(options.author !== undefined && options.author.length > 0, `--author=${options.author ?? ""}`)
    .addWhen(options.gpgSign === false, "--no-gpg-sign")
    .addWhen(options.gpgSign === true && !options.gpgKeyId, "--gpg-sign")
    .addWhen(options.gpgSign === true && Boolean(options.gpgKeyId), `--gpg-sign=${options.gpgKeyId ?? ""}`)
    .addWhen(options.messageFile !== undefined, "-F")
    .addWhen(options.messageFile !== undefined, options.messageFile ?? "")
    .addWhen(options.allowEmpty === true, "--allow-empty")
    // --reset-author only makes sense together with --amend.
    .addWhen(options.resetAuthor === true && options.amend === true, "--reset-author");
  return mutateCommand(builder.toArgv());
}

/**
 * `git commit --fixup|--squash=<rev>` (or `--fixup=amend:<rev>` to also reword): a commit made to
 * be folded into `revision` by a later `rebase --autosquash`. Staged changes are what gets committed.
 */
export function commitFixup(revision: string, kind: "fixup" | "squash" | "amend"): GitCommand {
  const flag = kind === "squash" ? `--squash=${revision}` : kind === "amend" ? `--fixup=amend:${revision}` : `--fixup=${revision}`;
  return mutateCommand(["commit", flag, "--no-edit"]);
}

// ---------------------------------------------------------------------------
// Branches, checkout, tags
// ---------------------------------------------------------------------------

/** How to handle uncommitted local changes before a checkout (Original: `LocalChangesAction`). */
export type LocalChangesAction = "dont-change" | "merge" | "reset" | "stash";

export interface CheckoutBranchOptions {
  readonly remote?: boolean;
  readonly localChanges?: LocalChangesAction;
  readonly newBranchName?: string;
  /** When set with `newBranchName`, `-B` (reset the branch if it exists) instead of `-b`. */
  readonly resetIfExists?: boolean;
}

/** `git checkout [--merge|--force] [-b|-B <new>] [--track] <branchName>` (Original: Commands.CheckoutBranch). */
export function checkoutBranch(branchName: string, options: CheckoutBranchOptions = {}): GitCommand {
  const builder = new GitArgumentBuilder("checkout");
  builder
    .addWhen(options.localChanges === "merge", "--merge")
    .addWhen(options.localChanges === "reset", "--force");
  if (options.newBranchName !== undefined) {
    builder.add(options.resetIfExists === true ? "-B" : "-b").add(options.newBranchName);
    builder.addWhen(options.remote === true, "--track");
  }
  builder.add(branchName);
  return mutateCommand(builder.toArgv());
}

/** `git checkout [--merge|--force] <branchOrRevision>` — checking out a bare revision (detached HEAD). */
export function checkoutRevision(revision: string, localChanges: LocalChangesAction = "dont-change"): GitCommand {
  const builder = new GitArgumentBuilder("checkout");
  builder.addWhen(localChanges === "merge", "--merge").addWhen(localChanges === "reset", "--force").add(revision);
  return mutateCommand(builder.toArgv());
}

/**
 * `git branch <name> <startPoint>`, or `git checkout -b <name> <startPoint>` to create and switch in
 * one step. `force` (`git branch -f`) moves an existing branch to `startPoint` — the "reset another
 * branch to here" action; it cannot be combined with `checkout`.
 */
export function createBranch(name: string, startPoint: string, checkout = false, force = false): GitCommand {
  const builder = new ArgumentBuilder();
  if (checkout) {
    builder.add("checkout").add("-b").add(name).add(startPoint);
  } else {
    builder.add("branch").addWhen(force, "-f").add(name).add(startPoint);
  }
  return mutateCommand(builder.toArgv());
}

/** `git checkout --orphan <name> [<startPoint>]`. */
export function createOrphanBranch(name: string, startPoint?: string): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("checkout").add("--orphan").add(name).addWhen(startPoint !== undefined, startPoint ?? "");
  return mutateCommand(builder.toArgv());
}

/** `git branch -m <name> <newName>`. */
export function renameBranch(name: string, newName: string): GitCommand {
  return mutateCommand(["branch", "-m", name, newName]);
}

/**
 * `git branch --delete [--force] [--all|--remotes] <names...>` (Original: Commands.DeleteBranch —
 * convention §11.4: deleting an unmerged branch needs `force` + user confirmation, enforced by
 * `BranchService`, not here).
 */
export function deleteBranches(names: readonly string[], options: { readonly force?: boolean; readonly isRemote?: boolean } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder
    .add("branch")
    .add("--delete")
    .addWhen(options.force === true, "--force")
    .addWhen(options.isRemote === true, "--remotes")
    .addRange(names);
  return mutateCommand(builder.toArgv());
}

export type TagOperation = "lightweight" | "annotate" | "sign-default-key" | "sign-specific-key";

export interface CreateTagOptions {
  readonly operation: TagOperation;
  readonly force?: boolean;
  readonly messageFile?: string;
  readonly signKeyId?: string;
}

/** `git tag [-f] [-a|-s|-u <key>] [-F <messageFile>] <name> -- <objectId>` (Original: Commands.CreateTag). */
export function createTag(name: string, objectId: string, options: CreateTagOptions): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("tag").addWhen(options.force === true, "-f");
  switch (options.operation) {
    case "lightweight":
      break;
    case "annotate":
      builder.add("-a");
      break;
    case "sign-default-key":
      builder.add("-s");
      break;
    case "sign-specific-key":
      builder.add(`-u ${options.signKeyId ?? ""}`);
      break;
  }
  builder.addWhen(options.messageFile !== undefined, "-F").addWhen(options.messageFile !== undefined, options.messageFile ?? "");
  builder.add(name.trim()).add("--").add(objectId);
  return mutateCommand(builder.toArgv());
}

/** `git tag -d <names...>`. */
export function deleteTags(names: readonly string[]): GitCommand {
  return mutateCommand(["tag", "-d", ...names]);
}

// ---------------------------------------------------------------------------
// Reset, clean
// ---------------------------------------------------------------------------

export type ResetMode = "soft" | "mixed" | "hard" | "keep" | "merge";

/** `git reset --<mode> [<commit>] [--] [<file>]`. */
export function reset(mode: ResetMode, options: { readonly commit?: string; readonly path?: string } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("reset").add(`--${mode}`).addWhen(options.commit !== undefined, options.commit ?? "");
  if (options.path !== undefined) {
    builder.addPaths([options.path]);
  }
  return mutateCommand(builder.toArgv());
}

export type CleanMode = "only-non-ignored" | "only-ignored" | "all";

/** `git clean [-d] [-n|-f] [-x|-X] -- [<paths>]` (Original: Commands.Clean; a dry-run preview comes first per convention §11.4). */
export function clean(
  mode: CleanMode,
  options: { readonly dryRun?: boolean; readonly directories?: boolean; readonly paths?: readonly string[]; readonly exclude?: readonly string[] } = {},
): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("clean");
  builder.addOneOf(mode === "only-ignored", "-X", mode === "all" ? "-x" : "");
  builder.addWhen(options.directories === true, "-d");
  builder.addOneOf(options.dryRun !== false, "--dry-run", "-f");
  for (const pattern of options.exclude ?? []) {
    // `-e <pattern>` keeps matching files even though `clean` would otherwise remove them.
    builder.add("-e").add(pattern);
  }
  if (options.paths !== undefined && options.paths.length > 0) {
    builder.addPaths(options.paths);
  }
  return mutateCommand(builder.toArgv());
}

// ---------------------------------------------------------------------------
// Stash
// ---------------------------------------------------------------------------

export interface StashSaveOptions {
  readonly untracked?: boolean;
  readonly keepIndex?: boolean;
  readonly stagedOnly?: boolean;
  readonly message?: string;
  readonly selectedFiles?: readonly string[];
}

/** `git stash push [-u] [-k] [-S] [-m <message>] [-- <files>]`. */
export function stashSave(options: StashSaveOptions = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder
    .add("stash")
    .add("push")
    .addWhen(options.untracked === true, "-u")
    .addWhen(options.keepIndex === true, "-k")
    .addWhen(options.stagedOnly === true, "-S")
    .addWhen(options.message !== undefined && options.message.length > 0, "-m")
    .addWhen(options.message !== undefined && options.message.length > 0, options.message ?? "");
  if (options.selectedFiles !== undefined && options.selectedFiles.length > 0) {
    builder.addPaths(options.selectedFiles);
  }
  return mutateCommand(builder.toArgv());
}

/** `git stash apply <name>` / `git stash pop <name>` / `git stash drop <name>`. */
export function stashApply(name?: string): GitCommand {
  return mutateCommand(["stash", "apply", ...(name !== undefined ? [name] : [])]);
}
export function stashPop(name?: string): GitCommand {
  return mutateCommand(["stash", "pop", ...(name !== undefined ? [name] : [])]);
}
export function stashDrop(name?: string): GitCommand {
  return mutateCommand(["stash", "drop", ...(name !== undefined ? [name] : [])]);
}

// ---------------------------------------------------------------------------
// Cherry-pick, revert, merge, rebase — local part (no network)
// ---------------------------------------------------------------------------

/** `git cherry-pick [--no-commit] [-x] <objectId>`; `addReference` appends "(cherry picked from commit …)" to the message. */
export function cherryPick(objectId: string, options: { readonly commit?: boolean; readonly mainlineParent?: number; readonly addReference?: boolean } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder
    .add("cherry-pick")
    .addWhen(options.commit === false, "--no-commit")
    .addWhen(options.addReference === true, "-x")
    .addWhen(options.mainlineParent !== undefined, "-m")
    .addWhen(options.mainlineParent !== undefined, String(options.mainlineParent ?? ""))
    .add(objectId);
  return mutateCommand(builder.toArgv());
}

/** `git revert [--no-commit] -m <n> <objectId>`. */
export function revert(objectId: string, options: { readonly autoCommit?: boolean; readonly mainlineParent?: number } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder
    .add("revert")
    .addWhen(options.autoCommit === false, "--no-commit")
    .addWhen(options.mainlineParent !== undefined, "-m")
    .addWhen(options.mainlineParent !== undefined, String(options.mainlineParent ?? ""))
    .add(objectId);
  return mutateCommand(builder.toArgv());
}

export interface MergeOptions {
  readonly allowFastForward?: boolean;
  readonly squash?: boolean;
  readonly noCommit?: boolean;
  readonly strategy?: string;
  readonly allowUnrelatedHistories?: boolean;
  readonly messageFile?: string;
  /** `--log=<n>`: append up to n one-line summaries of the merged commits to the merge message. */
  readonly logCount?: number;
}

/** `git merge [--ff-only|--no-ff] [--squash] [--no-commit] [-s <strategy>] <branch>` (local merge — the branch is already fetched). */
export function mergeBranch(branch: string, options: MergeOptions = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder
    .add("merge")
    .addOneOf(options.allowFastForward === false, "--no-ff", "")
    .addWhen(options.squash === true, "--squash")
    .addWhen(options.noCommit === true, "--no-commit")
    .addWhen(options.strategy !== undefined, "-s")
    .addWhen(options.strategy !== undefined, options.strategy ?? "")
    .addWhen(options.allowUnrelatedHistories === true, "--allow-unrelated-histories")
    .addWhen(options.logCount !== undefined, `--log=${options.logCount ?? 0}`)
    .addWhen(options.messageFile !== undefined, "-F")
    .addWhen(options.messageFile !== undefined, options.messageFile ?? "")
    .add(branch);
  return mutateCommand(builder.toArgv());
}

export interface RebaseOptions {
  readonly branchName: string;
  readonly onto?: string;
  readonly from?: string;
  readonly interactive?: boolean;
  readonly autoSquash?: boolean;
  readonly preserveMerges?: boolean;
  readonly autoStash?: boolean;
  readonly ignoreDate?: boolean;
  readonly updateRefs?: boolean;
  /**
   * A finished todo list (written by the built-in interactive-rebase editor). Git is told to use
   * `cp <todoFile>` as its sequence editor, so the list the user arranged replaces git's own.
   */
  readonly todoFile?: string;
}

/** `git rebase [-i] [--onto X] [<from>] <branchName>` (Original: Commands.Rebase, simplified). */
export function rebase(options: RebaseOptions): GitCommand {
  if ((options.from === undefined) !== (options.onto === undefined)) {
    throw new Error('"from" and "onto" must either both be set or both be omitted.');
  }
  const builder = new GitArgumentBuilder("rebase");
  if (options.todoFile !== undefined) {
    // Single-quoted so a path with spaces survives git's shell word-splitting of the editor command.
    builder.addConfig({ key: "sequence.editor", value: `cp '${options.todoFile.replaceAll("\\", "/").replaceAll("'", "'\\''")}'` });
  }
  builder.addWhen(options.ignoreDate === true, "--ignore-date");
  builder.addWhen(options.interactive === true, "-i");
  builder.addWhen(options.interactive === true, options.autoSquash === false ? "--no-autosquash" : "--autosquash");
  builder.addWhen(options.preserveMerges === true, "--rebase-merges");
  builder.addWhen(options.updateRefs !== undefined, options.updateRefs === true ? "--update-refs" : "--no-update-refs");
  builder.addWhen(options.autoStash === true, "--autostash");
  builder.addWhen(options.onto !== undefined, "--onto");
  builder.addWhen(options.onto !== undefined, options.onto ?? "");
  builder.addWhen(options.from !== undefined, options.from ?? "");
  builder.add(options.branchName);
  return mutateCommand(builder.toArgv());
}

export function abortMerge(): GitCommand {
  return mutateCommand(["merge", "--abort"]);
}
export function continueMerge(): GitCommand {
  return mutateCommand(["commit", "--no-edit"]);
}
export function abortRebase(): GitCommand {
  return mutateCommand(["rebase", "--abort"]);
}
export function continueRebase(): GitCommand {
  return mutateCommand(["rebase", "--continue"]);
}
export function skipRebase(): GitCommand {
  return mutateCommand(["rebase", "--skip"]);
}
export function editTodoRebase(): GitCommand {
  return mutateCommand(["rebase", "--edit-todo"]);
}
export function abortCherryPick(): GitCommand {
  return mutateCommand(["cherry-pick", "--abort"]);
}
export function abortRevert(): GitCommand {
  return mutateCommand(["revert", "--abort"]);
}
export function abortApplyMailbox(): GitCommand {
  return mutateCommand(["am", "--abort"]);
}
export function continueApplyMailbox(): GitCommand {
  return mutateCommand(["am", "--continue"]);
}
export function skipApplyMailbox(): GitCommand {
  return mutateCommand(["am", "--skip"]);
}
/** Marks a conflicted path as resolved (`git add`) so the operation can continue. */
/** `git mergetool --no-prompt [-- <path>]`: hands the conflict to the user's configured external merge tool. */
export function mergetool(path?: string, configOverrides: readonly string[] = []): GitCommand {
  const builder = new ArgumentBuilder();
  // `-c key=value` per override goes before the subcommand (see `readToolConfig`)
  for (const override of configOverrides) {
    builder.add("-c").add(override);
  }
  builder.add("mergetool").add("--no-prompt");
  if (path !== undefined) {
    builder.addPaths([path]);
  }
  return mutateCommand(builder.toArgv());
}

export function resolveConflict(path: string): GitCommand {
  return mutateCommand(["add", "--", path]);
}
/** Removes a conflicted path entirely (used for a delete/modify conflict resolved as "delete"). */
export function removeConflict(path: string): GitCommand {
  return mutateCommand(["rm", "--", path]);
}

// ---------------------------------------------------------------------------
// Bisect
// ---------------------------------------------------------------------------

export function startBisect(): GitCommand {
  return mutateCommand(["bisect", "start"]);
}
export function markBisectGood(objectId?: string): GitCommand {
  return mutateCommand(["bisect", "good", ...(objectId !== undefined ? [objectId] : [])]);
}
export function markBisectBad(objectId?: string): GitCommand {
  return mutateCommand(["bisect", "bad", ...(objectId !== undefined ? [objectId] : [])]);
}
export function skipBisect(): GitCommand {
  return mutateCommand(["bisect", "skip"]);
}
export function stopBisect(): GitCommand {
  return mutateCommand(["bisect", "reset"]);
}

// ---------------------------------------------------------------------------
// Config, notes, submodules, worktrees, patches, archive, misc
// ---------------------------------------------------------------------------

export function setSetting(key: string, value: string, options: { readonly global?: boolean } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("config").addWhen(options.global === true, "--global").add(key).add(value);
  return mutateCommand(builder.toArgv());
}
export function unsetSetting(key: string, options: { readonly global?: boolean } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("config").addWhen(options.global === true, "--global").add("--unset").add(key);
  return mutateCommand(builder.toArgv());
}
export function removeConfigSection(section: string): GitCommand {
  return mutateCommand(["config", "--remove-section", section]);
}

export function editNotes(objectId: string, messageFile: string): GitCommand {
  return mutateCommand(["notes", "add", "-f", "-F", messageFile, objectId]);
}

export function addSubmodule(remotePath: string, localPath: string, branch?: string, force = false): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("submodule").add("add").addWhen(force, "-f").addWhen(branch !== undefined, "-b").addWhen(branch !== undefined, branch ?? "").add(remotePath).add(localPath);
  return mutateCommand(builder.toArgv());
}
export function submoduleUpdate(paths: readonly string[] = [], options: { readonly remote?: boolean } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("submodule").add("update").add("--init").add("--recursive").addWhen(options.remote === true, "--remote");
  if (paths.length > 0) {
    builder.addPaths(paths);
  }
  return mutateCommand(builder.toArgv());
}
/** `git submodule deinit -f -- <path>`: unregisters a submodule and empties its working tree (first half of "remove"). */
export function submoduleDeinit(path: string): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("submodule").add("deinit").add("-f").addPaths([path]);
  return mutateCommand(builder.toArgv());
}
/** `git rm -f -- <path>`: drops the submodule's gitlink and its `.gitmodules` entry (second half of "remove"). */
export function removeFromIndex(path: string): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("rm").add("-f").addPaths([path]);
  return mutateCommand(builder.toArgv());
}
export function submoduleSync(name?: string): GitCommand {
  return mutateCommand(["submodule", "sync", ...(name !== undefined ? [name] : [])]);
}

/** `git worktree add [-b <newBranch>] <path> [<branch>]`: checks out an existing branch, or creates `newBranch` from HEAD. */
export function worktreeAdd(path: string, branch: string, options: { readonly newBranch?: string } = {}): GitCommand {
  if (options.newBranch !== undefined) {
    return mutateCommand(["worktree", "add", "-b", options.newBranch, path]);
  }
  return mutateCommand(["worktree", "add", path, branch]);
}
export function worktreeRemove(path: string, force = false): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("worktree").add("remove").addWhen(force, "--force").add(path);
  return mutateCommand(builder.toArgv());
}
export function worktreePrune(): GitCommand {
  return mutateCommand(["worktree", "prune"]);
}

// ---------------------------------------------------------------------------
// Sparse checkout
// ---------------------------------------------------------------------------

/** `git sparse-checkout init [--cone]` — cone mode (directory patterns) is git's recommended default. */
export function sparseCheckoutInit(cone = true): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("sparse-checkout").add("init").addWhen(cone, "--cone");
  return mutateCommand(builder.toArgv());
}
/** `git sparse-checkout set <patterns...>` — replaces the whole pattern set. */
export function sparseCheckoutSet(patterns: readonly string[]): GitCommand {
  return mutateCommand(["sparse-checkout", "set", ...patterns]);
}
export function sparseCheckoutDisable(): GitCommand {
  return mutateCommand(["sparse-checkout", "disable"]);
}

/** `git apply --check` first, then `--cached` (line-staging safety rule, convention §11.4). */
export function applyPatchCheck(patchFile: string, options: { readonly reverse?: boolean; readonly cached?: boolean } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("apply").add("--check").addWhen(options.reverse === true, "--reverse").addWhen(options.cached === true, "--cached").add(patchFile);
  return readCommand(builder.toArgv());
}
export function applyPatch(patchFile: string, options: { readonly reverse?: boolean; readonly cached?: boolean } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("apply").addWhen(options.reverse === true, "--reverse").addWhen(options.cached === true, "--cached").add(patchFile);
  return mutateCommand(builder.toArgv());
}
export function applyMailboxPatch(patchFile: string, options: { readonly signOff?: boolean; readonly ignoreWhitespace?: boolean } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("am").addWhen(options.signOff === true, "--signoff").addWhen(options.ignoreWhitespace === true, "--ignore-whitespace").add(patchFile);
  return mutateCommand(builder.toArgv());
}
// format-patch/archive/fsck write only files outside refs/index (or nothing at all), so they
// don't invalidate CommandCache or fire repoChanged — classified as reads despite being "actions".
/** `git format-patch -o <dir> <range>`, or (`single`) just the one commit `<range>` names (`-1`). */
export function formatPatch(revisionRange: string, outputDir: string, options: { readonly single?: boolean } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("format-patch").addWhen(options.single === true, "-1").add("-o").add(outputDir).add(revisionRange);
  return readCommand(builder.toArgv());
}
/** `git archive --format=<f> -o <file> <revision> [-- <paths…>]`; `paths` limits the archive to those paths. */
export function archive(revision: string, outputFile: string, format: "zip" | "tar" = "zip", paths?: string | readonly string[]): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("archive").add(`--format=${format}`).add("-o").add(outputFile).add(revision);
  const list = paths === undefined ? [] : typeof paths === "string" ? [paths] : paths;
  if (list.length > 0) {
    builder.addPaths(list);
  }
  return readCommand(builder.toArgv());
}

/** `git add [-n] [-f] -- <pattern>`: stages untracked/changed files matching a pathspec (the "Add files" dialog). */
export function addFiles(pattern: string, options: { readonly force?: boolean; readonly dryRun?: boolean } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("add").addWhen(options.dryRun === true, "-n").addWhen(options.force === true, "-f").addPaths([pattern]);
  return options.dryRun === true ? readCommand(builder.toArgv()) : mutateCommand(builder.toArgv());
}

/** `git init [--bare --shared=all] <directory>`; a "central" repository is bare and group-shared. */
export function initRepository(directory: string, options: { readonly bare?: boolean } = {}): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("init").addWhen(options.bare === true, "--bare").addWhen(options.bare === true, "--shared=all").add(directory);
  return mutateCommand(builder.toArgv());
}

export function gc(aggressive = false): GitCommand {
  const builder = new ArgumentBuilder();
  builder.add("gc").addWhen(aggressive, "--aggressive");
  return mutateCommand(builder.toArgv());
}
export interface FsckOptions {
  /** `--lost-found`: also write dangling objects into `.git/lost-found/`. */
  readonly lostFound?: boolean;
  readonly unreachable?: boolean;
  /** `--no-reflogs`: don't treat reflog-only commits as reachable. */
  readonly noReflogs?: boolean;
  readonly full?: boolean;
}

/** `git fsck [--full] [--unreachable] [--no-reflogs] [--lost-found]`. Without options: the plain full check. */
export function fsck(options: FsckOptions | undefined = undefined): GitCommand {
  if (options === undefined) {
    return readCommand(["fsck", "--full"]);
  }
  const builder = new ArgumentBuilder();
  builder
    .add("fsck")
    .addWhen(options.full === true, "--full")
    .addWhen(options.unreachable === true, "--unreachable")
    .addWhen(options.noReflogs === true, "--no-reflogs")
    .addWhen(options.lostFound === true, "--lost-found");
  return options.lostFound === true ? mutateCommand(builder.toArgv()) : readCommand(builder.toArgv());
}

/** `git prune`: permanently deletes unreachable loose objects ("Remove all dangling objects"). */
export function prune(): GitCommand {
  return mutateCommand(["prune"]);
}
