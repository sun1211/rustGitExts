/**
 * A structured git invocation (architect §4.3 `git/commands`). Both flags are required and
 * accurate: `OperationService` uses them to choose the process UI, the credential flow, and the
 * repo-changed notification (convention §11.1).
 */
export type GitCommandKind = "read" | "mutate" | "remote";

export interface GitCommand {
  /** Built only by `ArgumentBuilder`/`GitArgumentBuilder` — never string concatenation (convention §11.1). */
  readonly argv: readonly string[];
  /** True when the command talks to a remote (needs credentials, shows network progress). */
  readonly accessesRemote: boolean;
  /** True when the command can change refs, the index, or the working tree (invalidates caches, fires `repoChanged`). */
  readonly changesRepoState: boolean;
  readonly kind: GitCommandKind;
}

function gitCommand(argv: readonly string[], accessesRemote: boolean, changesRepoState: boolean): GitCommand {
  const kind: GitCommandKind = accessesRemote ? "remote" : changesRepoState ? "mutate" : "read";
  return { argv, accessesRemote, changesRepoState, kind };
}

/** A read-only local command: no network access, no repo-state change. */
export function readCommand(argv: readonly string[]): GitCommand {
  return gitCommand(argv, false, false);
}

/** A local command that mutates refs/index/working tree but never touches the network. */
export function mutateCommand(argv: readonly string[]): GitCommand {
  return gitCommand(argv, false, true);
}

/** A command that accesses a remote. Almost always also changes repo state (fetch updates remote-tracking refs). */
export function remoteCommand(argv: readonly string[], changesRepoState = true): GitCommand {
  return gitCommand(argv, true, changesRepoState);
}
