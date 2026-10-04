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

export interface BrowseStateInput {
  readonly gitFound: boolean;
  readonly repos: readonly RepoSummaryModel[];
  readonly activeRepo: string | undefined;
  readonly session: RepositorySession | undefined;
  readonly busy: string | undefined;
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
  // Cheap, independent reads; a failure in one (e.g. an unborn branch) must not blank the toolbar
  const [branch, tracking, state, snapshot, stashes] = await Promise.all([
    session.repository.getCurrentBranch().catch(() => undefined),
    session.repository.getBranchTracking().catch(() => []),
    session.repository.getState().catch((): RepoState => ({ kind: "clean" })),
    session.status.refresh(true).catch(() => undefined),
    session.stash.list().catch(() => []),
  ]);
  const current = branch === undefined ? undefined : tracking.find((entry) => entry.name === branch);
  // Distinct paths: a file with both staged and unstaged changes is one changed file
  const visible = (snapshot?.files ?? []).filter((file) => !file.isIgnored && !file.isStatusOnly);
  const changedCount = new Set(visible.map((file) => file.name)).size;
  const counts = countWorkingChanges(visible);
  return {
    ...base,
    branch,
    isDetached: branch === undefined,
    upstream: current?.upstream,
    ahead: current?.ahead ?? 0,
    behind: current?.behind ?? 0,
    changedCount,
    unstagedCount: counts.unstaged,
    stagedCount: counts.staged,
    // Unmerged entries in the status, or an operation state that says so
    hasConflicts: visible.some((file) => file.isUnmerged) || hasUnresolvedConflicts(state),
    stashCount: stashes.length,
    rebaseStep: rebaseStepOf(state),
    repoState: toRepoStateKind(state),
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
