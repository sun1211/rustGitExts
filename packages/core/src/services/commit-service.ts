/**
 * `CommitService` (architect §4.6): commit guards, options, commit-and-push. Original:
 * `FormCommit.DoCommit`. `messageFile`/`getPathForGitExecution` plumbing from the original is
 * simplified — the caller (desktop main, which owns `FileSystem`) writes the message file and
 * passes its path in.
 */
import { canCommit } from "../domain/rules/repo-state-gating.js";
import { ValidationError } from "../errors/index.js";
import { commands, type CommitOptions as GitCommitOptions } from "../git/commands/index.js";
import type { OperationResult } from "../engines/git-repository.js";
import type { OperationService } from "./operation-service.js";
import type { GitRepository } from "../engines/git-repository.js";

export interface CommitOptions extends GitCommitOptions {
  /** Required unless `allowEmptyMessage` — the caller already persisted it to `messageFile`. */
  readonly message: string;
  readonly allowEmptyMessage?: boolean;
}

export class CommitService {
  private readonly repository: GitRepository;
  private readonly operations: OperationService;

  constructor(repository: GitRepository, operations: OperationService) {
    this.repository = repository;
    this.operations = operations;
  }

  /** Creates a fixup/squash/amend commit targeting `revision` from the staged changes. */
  fixup(revision: string, kind: "fixup" | "squash" | "amend", signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.commitFixup(revision, kind), undefined, signal);
  }

  /** Commits the staged changes with `options`; the counterpart of `FormCommit.DoCommit`. */
  async commit(options: CommitOptions, signal?: AbortSignal): Promise<OperationResult> {
    // 1. Guard: git refuses to commit during unresolved conflicts; fail fast with a clear error.
    const state = await this.repository.getState();
    if (!canCommit(state)) {
      throw new ValidationError("cannot commit: unresolved merge conflicts");
    }

    // 2. Guard: an empty message is rejected unless the caller explicitly allows it.
    if (options.message.trim().length === 0 && options.allowEmptyMessage !== true) {
      throw new ValidationError("commit message is empty");
    }

    // 3. Build and run `git commit`; OperationService fires repoChanged (changesRepoState = true).
    return this.operations.execute(commands.commit(options), undefined, signal);
  }
}
