import { assertNever } from "../primitives.js";

/**
 * The repository's current mid-operation state (Original: the `InTheMiddleOf*` family on
 * `GitModule` — merge/rebase/bisect/cherry-pick/revert/am, each backed by a `.git/<FILE>` marker).
 * A discriminated union, not booleans (convention §7): only one state is active at a time.
 */
export type RepoState =
  | { readonly kind: "clean" }
  | { readonly kind: "merging"; readonly hasConflicts: boolean }
  | { readonly kind: "rebasing"; readonly step: number; readonly total: number; readonly hasConflicts: boolean }
  | {
      readonly kind: "rebasing-interactive";
      readonly step: number;
      readonly total: number;
      readonly hasConflicts: boolean;
    }
  | { readonly kind: "bisecting" }
  | { readonly kind: "cherry-picking"; readonly hasConflicts: boolean }
  | { readonly kind: "reverting"; readonly hasConflicts: boolean }
  | { readonly kind: "applying-mailbox"; readonly hasConflicts: boolean };

/** True for any state other than "clean" — an operation is in progress. */
export function isRepoBusy(state: RepoState): boolean {
  return state.kind !== "clean";
}

/** True when the current state has unresolved conflicts blocking a continue/commit. */
export function hasUnresolvedConflicts(state: RepoState): boolean {
  switch (state.kind) {
    case "clean":
    case "bisecting":
      return false;
    case "merging":
    case "rebasing":
    case "rebasing-interactive":
    case "cherry-picking":
    case "reverting":
    case "applying-mailbox":
      return state.hasConflicts;
    default:
      return assertNever(state);
  }
}

/** A short, stable label for the state's kind, for logs and UI banners (Original: repo-state banners). */
export function getRepoStateLabel(state: RepoState): string {
  switch (state.kind) {
    case "clean":
      return "clean";
    case "merging":
      return "merging";
    case "rebasing":
      return "rebasing";
    case "rebasing-interactive":
      return "rebasing (interactive)";
    case "bisecting":
      return "bisecting";
    case "cherry-picking":
      return "cherry-picking";
    case "reverting":
      return "reverting";
    case "applying-mailbox":
      return "applying a mailbox patch";
    default:
      return assertNever(state);
  }
}
