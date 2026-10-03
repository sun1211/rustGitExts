/**
 * Runs every mutating git action (V1-07, principle G2): one at a time per repository, with a
 * cancellable progress notification, live progress text from core, an output line, and a clear error
 * when it fails. The action itself is a core service call, so auto-stash, force-with-lease and abort
 * paths stay in core and cannot be bypassed from here (CLAUDE.md rule 3).
 */
import type { OperationResult } from "@gitext/core/engines";
import type { RepositorySession } from "@gitext/core/services";
import { redactUrlsInText } from "@gitext/core/log";
import { Emitter } from "../events.js";

/** What the runner needs from VS Code; the production implementation is in `workbench/vscode-ui.ts`. */
export interface OperationUi {
  /** Shows a cancellable progress notification while `task` runs; `report` updates its message. */
  withProgress<T>(
    title: string,
    task: (report: (message: string) => void, signal: AbortSignal) => Promise<T>,
  ): Promise<T>;
  showError(message: string): void;
  showInfo(message: string): void;
  log(line: string): void;
}

export type OperationOutcome =
  | { readonly kind: "succeeded"; readonly result: OperationResult }
  | { readonly kind: "failed"; readonly message: string }
  | { readonly kind: "cancelled" }
  | { readonly kind: "rejected"; readonly message: string };

/** First meaningful stderr line, with credentials in URLs removed: enough to say why it failed. */
export function summarizeFailure(result: OperationResult): string {
  const text = redactUrlsInText(`${result.stderr}\n${result.stdout}`);
  const line = text
    .split("\n")
    .map((entry) => entry.trim())
    .find((entry) => entry.length > 0);
  return line ?? `git exited with code ${result.exitCode}`;
}

export class OperationRunner {
  private readonly ui: OperationUi;
  private readonly running = new Map<string, string>();

  /** Fires with the running label (or `undefined` when idle) for the active repository's toolbar. */
  readonly onDidChangeBusy = new Emitter<{ readonly repoId: string; readonly label: string | undefined }>();

  constructor(ui: OperationUi) {
    this.ui = ui;
  }

  /** Label of the operation running in `repoId`, if any. */
  busyLabel(repoId: string): string | undefined {
    return this.running.get(repoId);
  }

  async run(
    label: string,
    session: RepositorySession,
    work: (signal: AbortSignal) => Promise<OperationResult>,
  ): Promise<OperationOutcome> {
    const active = this.running.get(session.repoId);
    // One operation per repository: two git processes writing the index at once fail with lock errors
    if (active !== undefined) {
      const message = `${active} is still running. Wait for it to finish or cancel it.`;
      this.ui.showInfo(message);
      return { kind: "rejected", message };
    }
    this.running.set(session.repoId, label);
    this.onDidChangeBusy.emit({ repoId: session.repoId, label });
    this.ui.log(`# ${label}`);
    try {
      const result = await this.ui.withProgress(label, async (report, signal) => {
        const stop = session.operations.onProgress((event) => {
          const text = redactUrlsInText(event.text).trim();
          if (text.length > 0) {
            report(text);
          }
        });
        try {
          return await work(signal);
        } finally {
          stop();
        }
      });
      return this.settle(label, result);
    } catch (error) {
      // Core guards (nothing to commit, operation in progress...) throw typed errors with a user-facing message
      const message = error instanceof Error ? error.message : String(error);
      this.ui.showError(`${label} failed: ${message}`);
      return { kind: "failed", message };
    } finally {
      this.running.delete(session.repoId);
      this.onDidChangeBusy.emit({ repoId: session.repoId, label: undefined });
    }
  }

  private settle(label: string, result: OperationResult): OperationOutcome {
    if (result.kind === "cancelled") {
      this.ui.showInfo(`${label} cancelled.`);
      return { kind: "cancelled" };
    }
    if (result.kind === "failed") {
      const message = summarizeFailure(result);
      this.ui.showError(`${label} failed: ${message}`);
      return { kind: "failed", message };
    }
    return { kind: "succeeded", result };
  }
}
