/**
 * `RepositoryInfoService`: read-only repository facts the browse window shows next to the history —
 * the current branch, remotes, upstream tracking, stashes, submodules, worktrees (one overview call
 * for the left panel and toolbar) and per-commit details for the commit-info panel. Original:
 * `RepoObjectsTree` data sources, `CommitInfo` (`GetBranchesWithRevision`, `GetTagsWithRevision`,
 * `GetDescribe`).
 */
import { tryParseObjectId, type ObjectId } from "../domain/primitives.js";
import { commands } from "../git/commands/index.js";
import type { GitRevision } from "../domain/models/revision.js";
import type { BranchTracking, Remote } from "../domain/models/remote.js";
import type { Stash } from "../domain/models/stash.js";
import type { Submodule, Worktree } from "../domain/models/submodule.js";
import { parseGrepOutput, type GitConfigEntry, type GrepMatch, type TreeEntry } from "../git/parsers/index.js";
import type { GitRepository } from "../engines/git-repository.js";

export interface RepositoryOverview {
  /** `undefined` on a detached HEAD. */
  readonly currentBranch: string | undefined;
  readonly tracking: readonly BranchTracking[];
  readonly remotes: readonly Remote[];
  readonly stashes: readonly Stash[];
  readonly submodules: readonly Submodule[];
  readonly worktrees: readonly Worktree[];
}

export interface CommitDetails {
  readonly revision: GitRevision | undefined;
  readonly describe: string | undefined;
  /** Short names of local branches containing the commit. */
  readonly localBranches: readonly string[];
  /** Short names of remote-tracking branches containing the commit. */
  readonly remoteBranches: readonly string[];
  readonly tags: readonly string[];
}

const LOCAL_PREFIX = "refs/heads/";
const REMOTE_PREFIX = "refs/remotes/";
const TAG_PREFIX = "refs/tags/";

export class RepositoryInfoService {
  private readonly repository: GitRepository;

  constructor(repository: GitRepository) {
    this.repository = repository;
  }

  async getOverview(): Promise<RepositoryOverview> {
    const [currentBranch, tracking, remotes, stashes, submodules, worktrees] = await Promise.all([
      this.repository.getCurrentBranch(),
      this.repository.getBranchTracking(),
      this.repository.getRemotes(),
      this.repository.getStashes(),
      this.repository.getSubmodules(),
      this.repository.getWorktrees(),
    ]);
    return { currentBranch, tracking, remotes, stashes, submodules, worktrees };
  }

  async getCommitDetails(objectId: ObjectId): Promise<CommitDetails> {
    const [revision, describe, containing] = await Promise.all([
      this.repository.getRevision(objectId),
      this.repository.getDescribe(objectId, { tags: true }),
      // Branches and tags from one `for-each-ref --contains` process instead of two history walks
      this.repository.getRefsContaining(objectId),
    ]);
    const tags = containing.filter((name) => name.startsWith(TAG_PREFIX)).map((name) => name.slice(TAG_PREFIX.length));
    return {
      revision,
      describe,
      localBranches: containing.filter((name) => name.startsWith(LOCAL_PREFIX)).map((name) => name.slice(LOCAL_PREFIX.length)),
      // `origin/HEAD` is a symbolic alias of another remote branch, not a branch worth listing.
      remoteBranches: containing.filter((name) => name.startsWith(REMOTE_PREFIX) && !name.endsWith("/HEAD")).map((name) => name.slice(REMOTE_PREFIX.length)),
      tags,
    };
  }

  /**
   * Resolves a user-typed revision expression (hash, partial hash, branch, tag, `HEAD~2`, ...) to a
   * commit id, or `undefined` when it names nothing. Original: `GitModule.RevParse`.
   */
  async resolveRevision(expression: string): Promise<ObjectId | undefined> {
    const trimmed = expression.trim();
    if (trimmed.length === 0 || trimmed.startsWith("-")) {
      // A leading dash would be parsed by git as an option, never a revision.
      return undefined;
    }
    const result = await this.repository.execute(commands.revParse(["--verify", "--quiet", `${trimmed}^{commit}`]));
    if (result.kind !== "succeeded") {
      return undefined;
    }
    return tryParseObjectId(result.stdout.trim());
  }

  /** `git grep` over the working tree, or over `revision`'s files. No match is an empty list, not an error. */
  async grep(pattern: string, options: { readonly ignoreCase?: boolean; readonly revision?: string } = {}): Promise<readonly GrepMatch[]> {
    if (pattern.trim().length === 0) {
      return [];
    }
    const result = await this.repository.execute(commands.grep(pattern, options));
    // Exit code 1 is git grep's "nothing found"; anything else non-zero (bad regex) is a real failure.
    if (result.kind === "failed" && result.exitCode !== 1) {
      throw new Error(result.stderr.trim());
    }
    return parseGrepOutput(result.stdout);
  }

  /** The text of any object (`git cat-file -p`): a dangling commit, tree listing, blob or tag. */
  async getObjectText(objectId: string): Promise<string> {
    const result = await this.repository.execute(commands.catFile(objectId));
    if (result.kind !== "succeeded") {
      throw new Error(result.stderr.trim());
    }
    return result.stdout;
  }

  async getMergeBase(first: string, second: string): Promise<string | undefined> {
    return this.repository.getMergeBase([first, second]);
  }

  getTree(revision: string, path?: string): Promise<readonly TreeEntry[]> {
    if (path === undefined) {
      return this.repository.getTree(revision);
    }
    return this.repository.getTree(revision, { path });
  }

  getFileContent(revision: string, path: string): Promise<string> {
    return this.repository.getFileContent(revision, path);
  }

  getConfigEntries(scope?: "local" | "global" | "system" | "worktree"): Promise<readonly GitConfigEntry[]> {
    return this.repository.getConfigEntries(scope);
  }
}
