/**
 * What the extension makes of a repository change reason: what the Browse webview is told, and how much of
 * the status bar's state has to be read again. Pure, so it is unit-testable.
 */
import { isHistoryAffecting, type RepoChangedReason } from "@gitext/core/services";
import type { RepoChangedPayload } from "../../shared/service-contract.js";
import type { BrowseStateScope } from "../services/browse-state.js";

/**
 * `historyChanged` is false for a working-tree save and for a config change: neither moves a commit or a ref,
 * so the webview keeps its revisions and only refetches what depends on the change.
 */
export function toRepoChangedPayload(reason: RepoChangedReason): RepoChangedPayload {
  return { historyChanged: isHistoryAffecting(reason) };
}

/**
 * An editor save (`worktree`) changes no branch, upstream or stash, so only the work state is read. Anything
 * else reads everything: a config change can move an upstream (`branch.<name>.remote`), which the status bar shows.
 */
export function stateScopeFor(reason: RepoChangedReason): BrowseStateScope {
  return reason === "worktree" ? "work" : "all";
}
