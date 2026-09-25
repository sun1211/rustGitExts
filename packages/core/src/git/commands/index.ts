import * as localMutations from "./local-mutations.js";
import * as read from "./read.js";
import * as remote from "./remote.js";

export type { GitCommand, GitCommandKind } from "./types.js";
export type { FsckOptions, CheckoutBranchOptions, CommitOptions, CreateTagOptions, LocalChangesAction, MergeOptions, RebaseOptions, ResetMode, StashSaveOptions, TagOperation, CleanMode } from "./local-mutations.js";
export type { DiffOptions, DiffWhitespaceMode, LogOptions, RefsFilter, StatusOptions } from "./read.js";
export type { CloneOptions, FetchOptions, ForcePushMode, PullOptions, PullStrategy, PushOptions, PushRef, TagOption } from "./remote.js";

/**
 * The full command catalog (architect §4.3 `git/commands`, Appendix B), called as
 * `commands.checkoutBranch(...)`, `commands.pushMultiple(...)` (convention §9 naming). Grouped
 * into read/local-mutation/remote modules internally; callers use the one flat namespace.
 */
export const commands = { ...read, ...localMutations, ...remote };
