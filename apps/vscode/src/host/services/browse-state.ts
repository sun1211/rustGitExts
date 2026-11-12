/** Builds the toolbar's `BrowseStateModel` from the active repository session (and the repositories list). */
import { hasUnresolvedConflicts, type GitItemStatus, type RepoState } from "@gitext/core/domain";
import type { RepositorySession } from "@gitext/core/services";
import type { BrowseStateModel, RepoStateKind, RepoSummaryModel } from "../../shared/service-contract.js";

export const EMPTY_STATE: BrowseStateModel = {
  gitFound: true,
  repos: [],
  activeRepo: undefined,
  branch: undefined,
  isDetached: false,
  upstream: undefined,
  ahead: 0,
  behind: 0,
  changedCount: 0,
  unstagedCount: 0,
  stagedCount: 0,
  hasConflicts: false,
  stashCount: 0,
  rebaseStep: undefined,
  repoState: "clean",
  busy: undefined,
};

export function toRepoStateKind(state: RepoState): RepoStateKind {
  return state.kind;
}

/**
 * What a state read has to refresh. The model has two parts:
 *
 * | Part       | Fields                                               | Changes with            |
 * |------------|------------------------------------------------------|-------------------------|
 * | ref state  | branch, detached, upstream, ahead/behind, stash count | commits, refs, config   |
 * | work state | status counts, conflicts, repository state, rebase step | any saved file          |
 *
 * `"work"` re-reads only the work state and keeps the ref state of the previous model: an editor save can
 * change no ref, so branch, tracking and the stash list need no git process then (about 7 processes per
 * save become 4). `"all"` reads everything.
 */
export type BrowseStateScope = "work" | "all";

export interface BrowseStateInput {
  readonly gitFound: boolean;
  readonly repos: readonly RepoSummaryModel[];
  readonly activeRepo: string | undefined;
  readonly session: RepositorySession | undefined;
  readonly busy: string | undefined;
  /** Default `"all"`. */
  readonly scope?: BrowseStateScope | undefined;
  /** The model published last: where a `"work"` read takes the ref state from. Without it, the read is `"all"`. */
  readonly previous?: BrowseStateModel | undefined;
}

/** Accumulates the scope of the changes seen while a state refresh is debounced. */
export class StateScopeAccumulator {
  // The very first publish has nothing to reuse: it reads everything
  private scope: BrowseStateScope = "all";

  /** Any `"all"` request in the window makes the whole window `"all"`: a `worktree` then a `watcher` event reads everything once. */
  request(scope: BrowseStateScope): void {
    if (scope === "all") {
      this.scope = "all";
    }
  }

  /** The scope of the refresh that is about to run; the next window starts at `"work"`. */
  take(): BrowseStateScope {
    const scope = this.scope;
    this.scope = "work";
    return scope;
  }
}

export async function computeBrowseState(input: BrowseStateInput): Promise<BrowseStateModel> {
  const base: BrowseStateModel = {
    ...EMPTY_STATE,
    gitFound: input.gitFound,
    repos: input.repos,
    activeRepo: input.activeRepo,
    busy: input.busy,
  };
  const session = input.session;
  if (session === undefined) {
    return base;
  }
  // A work-only refresh keeps the ref state it already has, provided it is the same repository
  const previous = input.previous;
  const reusable = input.scope === "work" && previous !== undefined && previous.gitFound && previous.activeRepo === input.activeRepo;
  // On a clean repository a save cannot start a merge, rebase or bisect: those create marker files in the git dir,
  // which the watcher reports as a history change (scope "all"). So a work-only read skips the repository state
  // (three git processes) when the last one was clean, and a save costs one process (the status)
  const skipState = reusable && previous?.repoState === "clean";
  // Cheap, independent reads, started together; a failure in one (e.g. an unborn branch) must not blank the toolbar
  const [state, snapshot, refState] = await Promise.all([
    skipState ? Promise.resolve<RepoState>({ kind: "clean" }) : session.repository.getState().catch((): RepoState => ({ kind: "clean" })),
    session.status.refresh(true).catch(() => undefined),
    reusable ? Promise.resolve(refStateOf(previous)) : readRefState(session),
  ]);
  // Distinct paths: a file with both staged and unstaged changes is one changed file
  const visible = (snapshot?.files ?? []).filter((file) => !file.isIgnored && !file.isStatusOnly);
  const changedCount = new Set(visible.map((file) => file.name)).size;
  const counts = countWorkingChanges(visible);
  return {
    ...base,
    ...refState,
    changedCount,
    unstagedCount: counts.unstaged,
    stagedCount: counts.staged,
    // Unmerged entries in the status, or an operation state that says so
    hasConflicts: visible.some((file) => file.isUnmerged) || hasUnresolvedConflicts(state),
    rebaseStep: rebaseStepOf(state),
    repoState: toRepoStateKind(state),
  };
}

type RefStateFields = Pick<BrowseStateModel, "branch" | "isDetached" | "upstream" | "ahead" | "behind" | "stashCount">;

function refStateOf(model: BrowseStateModel): RefStateFields {
  return { branch: model.branch, isDetached: model.isDetached, upstream: model.upstream, ahead: model.ahead, behind: model.behind, stashCount: model.stashCount };
}

/** Branch, tracking (`for-each-ref`) and the stash list: three git processes. */
async function readRefState(session: RepositorySession): Promise<RefStateFields> {
  const [branch, tracking, stashes] = await Promise.all([
    session.repository.getCurrentBranch().catch(() => undefined),
    session.repository.getBranchTracking().catch(() => []),
    session.stash.list().catch(() => []),
  ]);
  const current = branch === undefined ? undefined : tracking.find((entry) => entry.name === branch);
  return {
    branch,
    isDetached: branch === undefined,
    upstream: current?.upstream,
    ahead: current?.ahead ?? 0,
    behind: current?.behind ?? 0,
    stashCount: stashes.length,
  };
}

/** The step counter git keeps for a rebase in progress (`step N of M`); nothing for anything else. */
function rebaseStepOf(state: RepoState): BrowseStateModel["rebaseStep"] {
  if ((state.kind === "rebasing" || state.kind === "rebasing-interactive") && state.total > 0) {
    return { step: state.step, total: state.total };
  }
  return undefined;
}

/**
 * Files for the two artificial rows, as the desktop's `buildGridRows`: an entry staged in the index counts
 * for "Staged changes", anything else (working-tree change, untracked file) for "Uncommitted changes". A file
 * changed in both places is in both rows.
 */
export function countWorkingChanges(files: readonly GitItemStatus[]): {
  readonly unstaged: number;
  readonly staged: number;
} {
  return {
    unstaged: files.filter((file) => file.staged !== "index").length,
    staged: files.filter((file) => file.staged === "index").length,
  };
}
