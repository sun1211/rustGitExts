/** Builds the toolbar's `BrowseStateModel` from the active repository session (and the repositories list). */
import type { RepoState } from "@gitext/core/domain";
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
  // Four cheap, independent reads; a failure in one (e.g. an unborn branch) must not blank the toolbar
  const [branch, tracking, state, snapshot] = await Promise.all([
    session.repository.getCurrentBranch().catch(() => undefined),
    session.repository.getBranchTracking().catch(() => []),
    session.repository.getState().catch((): RepoState => ({ kind: "clean" })),
    session.status.refresh(true).catch(() => undefined),
  ]);
  const current = branch === undefined ? undefined : tracking.find((entry) => entry.name === branch);
  // Distinct paths: a file with both staged and unstaged changes is one changed file
  const changedCount = new Set(
    (snapshot?.files ?? []).filter((file) => !file.isIgnored && !file.isStatusOnly).map((file) => file.name),
  ).size;
  return {
    ...base,
    branch,
    isDetached: branch === undefined,
    upstream: current?.upstream,
    ahead: current?.ahead ?? 0,
    behind: current?.behind ?? 0,
    changedCount,
    repoState: toRepoStateKind(state),
  };
}
