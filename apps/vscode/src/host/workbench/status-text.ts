/** Pure text of the status bar items (kept free of the `vscode` module so it is unit tested directly). */
import type { BrowseStateModel } from "../../shared/service-contract.js";

/** Pure text of the branch item, exported for tests: `main ↑2 ↓1`, or the busy label while a command runs. */
export function branchItemText(state: BrowseStateModel): string {
  if (state.busy !== undefined) {
    return `$(sync~spin) ${state.busy}`;
  }
  const name = state.isDetached ? "detached HEAD" : (state.branch ?? "no branch");
  const repoPrefix =
    state.repos.length > 1 && state.activeRepo !== undefined
      ? `${state.repos.find((repo) => repo.path === state.activeRepo)?.name ?? ""} · `
      : "";
  const ahead = state.ahead > 0 ? ` ↑${state.ahead}` : "";
  const behind = state.behind > 0 ? ` ↓${state.behind}` : "";
  return `$(git-branch) ${repoPrefix}${name}${ahead}${behind}`;
}

export function operationItemText(state: BrowseStateModel): string | undefined {
  return state.repoState === "clean" ? undefined : `$(warning) ${state.repoState}`;
}
