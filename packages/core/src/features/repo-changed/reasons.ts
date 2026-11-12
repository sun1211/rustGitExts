/**
 * Why a repository changed, and what each reason can affect. The reasons are raised by core's
 * `RepoChangedBus` (and travel to the apps as the `repoChanged` event); this is the one place that says
 * which part of a repository each reason can have touched, so a service or a query reloads only when its
 * answer can differ.
 *
 * It lives in `features` (pure, no I/O) rather than next to the bus because the React hooks need it too, and
 * they must not import the whole `services` barrel into a renderer bundle. `services/repo-changed-bus.ts`
 * re-exports everything here.
 */

/**
 * - `operation`: a GitExt operation (commit, checkout, fetch, …) finished.
 * - `watcher`: HEAD, a ref, the stash, or a repository-state marker changed outside GitExt (a terminal commit,
 *   a fetch, a `git stash`); history may differ.
 * - `worktree`: only working-tree files or the index changed (an editor save, `git add` in a terminal):
 *   history and refs are untouched.
 * - `config`: `.git/config`, `.gitmodules` or the linked-worktree list changed. It affects remotes,
 *   `user.email`, submodules and worktrees, never commits.
 * - `focus` / `manual`: the user asked (window focus after a missed event, Refresh): anything may differ.
 */
export type RepoChangedReason = "operation" | "watcher" | "worktree" | "config" | "focus" | "manual";

/** What a reason can have changed. `explicit` means "the user or an operation asked: reload everything". */
export type RepoDependency = "history" | "worktree" | "config" | "explicit";

/** The part of a repository `reason` can have changed. */
export function dependencyOf(reason: RepoChangedReason): RepoDependency {
  switch (reason) {
    case "worktree":
      return "worktree";
    case "config":
      return "config";
    case "watcher":
      return "history";
    case "operation":
    case "focus":
    case "manual":
      return "explicit";
  }
}

/**
 * True when commits, refs or the stash may have changed. False for `worktree` and `config`: neither moves
 * a commit or a ref, so the rows already read, the search index and the open `git log` streams stay valid.
 */
export function isHistoryAffecting(reason: RepoChangedReason): boolean {
  return reason !== "worktree" && reason !== "config";
}

const KNOWN_REASONS: ReadonlySet<string> = new Set<RepoChangedReason>(["operation", "watcher", "worktree", "config", "focus", "manual"]);

/** Narrows an untyped event payload's `reason` (it crossed a wire) to a known reason, or `undefined`. */
export function toRepoChangedReason(value: unknown): RepoChangedReason | undefined {
  return typeof value === "string" && KNOWN_REASONS.has(value) ? (value as RepoChangedReason) : undefined;
}
