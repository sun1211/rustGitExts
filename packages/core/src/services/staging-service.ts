/**
 * `StagingService` (architect §4.6): stage/unstage by file, and by line/hunk via a pre-built patch
 * (`features/patches`). The caller (an app with `FileSystem`) writes the patch text to a temp file
 * and passes its path — core services never touch `FileSystem` directly (convention §5.1).
 */
import { commands } from "../git/commands/index.js";
import type { OperationResult } from "../engines/git-repository.js";
import type { OperationService } from "./operation-service.js";

export class StagingService {
  private readonly operations: OperationService;

  constructor(operations: OperationService) {
    this.operations = operations;
  }

  stageFiles(paths: readonly string[], signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.stageFiles(paths), undefined, signal);
  }

  unstageFiles(paths: readonly string[], signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.unstageFiles(paths), undefined, signal);
  }

  checkoutFiles(paths: readonly string[], signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.checkoutFiles(paths), undefined, signal);
  }

  assumeUnchanged(paths: readonly string[], assumeUnchanged: boolean, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.assumeUnchangedFiles(paths, assumeUnchanged), undefined, signal);
  }

  skipWorktree(paths: readonly string[], skip: boolean, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.skipWorktreeFiles(paths, skip), undefined, signal);
  }

  /** `git add` by pathspec (`.` = everything), optionally forcing ignored files or only listing what would be added. */
  addFiles(pattern: string, options: { readonly force?: boolean; readonly dryRun?: boolean } = {}, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.addFiles(pattern, options), undefined, signal);
  }

  /** Applies a plain (`git diff` style) patch file to the working tree; a mailbox patch goes through `git am` instead. */
  applyDiffPatch(patchFile: string, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.applyPatch(patchFile), undefined, signal);
  }

  stopTrackingFile(path: string, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.stopTrackingFile(path), undefined, signal);
  }

  /**
   * Stages only the lines already baked into `patchFile` (built by `features/patches`'
   * `buildPartialPatch` from the worktree-vs-index diff). `git apply --check` runs first
   * (convention §11.4: "on failure, nothing is changed") — a failed check returns that failure
   * without ever calling the real apply.
   */
  async stageLines(patchFile: string, signal?: AbortSignal): Promise<OperationResult> {
    const check = await this.operations.execute(commands.applyPatchCheck(patchFile, { cached: true }), undefined, signal);
    if (check.kind !== "succeeded") {
      return check;
    }
    return this.operations.execute(commands.applyPatch(patchFile, { cached: true }), undefined, signal);
  }

  /**
   * Unstages only the lines baked into `patchFile` (built from the index-vs-HEAD diff), via a
   * reverse `git apply --cached`. Same check-then-apply safety rule as {@link stageLines}.
   */
  async unstageLines(patchFile: string, signal?: AbortSignal): Promise<OperationResult> {
    const check = await this.operations.execute(commands.applyPatchCheck(patchFile, { cached: true, reverse: true }), undefined, signal);
    if (check.kind !== "succeeded") {
      return check;
    }
    return this.operations.execute(commands.applyPatch(patchFile, { cached: true, reverse: true }), undefined, signal);
  }

  /**
   * Throws away the lines baked into `patchFile` (built from the worktree-vs-index diff, exactly like
   * {@link stageLines}) by reverse-applying it to the working tree — the "Discard hunk" action. The
   * change is not recoverable, so the caller must have asked first (convention §0.3); `git apply
   * --check` still runs before the real apply, so a patch that no longer fits (the file changed in the
   * meantime) leaves the working tree exactly as it was.
   */
  async discardLines(patchFile: string, signal?: AbortSignal): Promise<OperationResult> {
    const check = await this.operations.execute(commands.applyPatchCheck(patchFile, { reverse: true }), undefined, signal);
    if (check.kind !== "succeeded") {
      return check;
    }
    return this.operations.execute(commands.applyPatch(patchFile, { reverse: true }), undefined, signal);
  }
}
