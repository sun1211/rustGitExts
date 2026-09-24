import { assertNever } from "../primitives.js";
import type { RepoState } from "../models/repo-state.js";
import { hasUnresolvedConflicts } from "../models/repo-state.js";

/**
 * Whether committing is allowed in `state` (Original: guard in `FormCommit`/`CommitService`).
 * Git itself refuses to commit with unresolved conflicts; a clean bisect/cherry-pick/revert in
 * progress is fine to commit through (that's how you continue them).
 */
export function canCommit(state: RepoState): boolean {
  return !hasUnresolvedConflicts(state);
}

/**
 * Whether starting a *new* checkout/merge/rebase/cherry-pick/revert is allowed. Git refuses these
 * while another one is already in progress; the user must finish or abort it first.
 */
export function canStartNewOperation(state: RepoState): boolean {
  return state.kind === "clean";
}

/** Whether "continue" (after resolving conflicts) is offered for the current operation. */
export function canContinueOperation(state: RepoState): boolean {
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
      return true;
    default:
      return assertNever(state);
  }
}

/**
 * Whether "abort" is offered. Contract safety rule (convention §11.4): abort is always available
 * for any in-progress operation, so the user can never get stuck.
 */
export function canAbortOperation(state: RepoState): boolean {
  return state.kind !== "clean";
}
