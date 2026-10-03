/** Binds every contributed `gitext.*` command to its handler (G4: commands are the API). */
import * as vscode from "vscode";
import type { FileTarget } from "../../shared/service-contract.js";
import type { CommitCommandArg, GitExtCommands } from "./command-handlers.js";

export interface CommandBindings {
  readonly commands: GitExtCommands;
  readonly browse: () => void;
  readonly refresh: () => void;
  readonly selectActiveRepository: (path: string | undefined) => Promise<void>;
  readonly openRepository: () => Promise<void>;
  readonly showOutput: () => void;
  readonly openFileChange: (target: FileTarget | undefined, mode: "changes" | "file") => Promise<void>;
}

/** The `data-vscode-context` object a webview context menu passes to the command. */
interface WebviewContextArg extends CommitCommandArg {
  readonly fileTarget?: FileTarget;
}

export function registerCommands(bindings: CommandBindings): vscode.Disposable {
  const { commands } = bindings;
  const register = (id: string, handler: (...args: never[]) => unknown): vscode.Disposable =>
    vscode.commands.registerCommand(id, handler as (...args: unknown[]) => unknown);
  const subscriptions = [
    register("gitext.browse", () => bindings.browse()),
    register("gitext.refresh", () => bindings.refresh()),
    register("gitext.selectActiveRepository", (path?: string) => bindings.selectActiveRepository(path)),
    register("gitext.openRepository", () => bindings.openRepository()),
    register("gitext.showOutput", () => bindings.showOutput()),
    register("gitext.openSettings", () =>
      vscode.commands.executeCommand("workbench.action.openSettings", "gitext"),
    ),
    register("gitext.fetch", () => commands.fetch()),
    register("gitext.fetchAll", () => commands.fetch({ all: true })),
    register("gitext.fetchPruneAll", () => commands.fetch({ all: true, prune: true })),
    register("gitext.pull", () => commands.pull("merge")),
    register("gitext.pullRebase", () => commands.pull("rebase")),
    register("gitext.push", () => commands.push()),
    register("gitext.pushForceWithLease", () => commands.push("force-with-lease")),
    register("gitext.commit", () => commands.commit()),
    register("gitext.commitAmend", () => commands.commit({ amend: true })),
    // With a name (from the toolbar branch menu) it checks that branch out; without, it opens the picker
    register("gitext.checkoutBranch", (name?: string) =>
      typeof name === "string" ? commands.checkoutBranchByName(name) : commands.checkoutBranch(),
    ),
    register("gitext.createBranch", () => commands.createBranch()),
    register("gitext.merge", () => commands.merge()),
    register("gitext.continueOperation", () => commands.continueOperation()),
    register("gitext.abortOperation", () => commands.abortOperation()),
    register("gitext.checkoutRevision", (arg?: CommitCommandArg) => commands.checkoutRevision(arg)),
    register("gitext.createBranchAt", (arg?: CommitCommandArg) => commands.createBranchAt(arg)),
    register("gitext.createTagAt", (arg?: CommitCommandArg) => commands.createTagAt(arg)),
    register("gitext.cherryPick", (arg?: CommitCommandArg) => commands.cherryPick(arg)),
    register("gitext.revert", (arg?: CommitCommandArg) => commands.revert(arg)),
    register("gitext.resetCurrentBranch", (arg?: CommitCommandArg) => commands.resetCurrentBranch(arg)),
    register("gitext.copyCommitHash", (arg?: CommitCommandArg) => commands.copyCommitHash(arg)),
    register("gitext.copyCommitSubject", (arg?: CommitCommandArg) => commands.copyCommitSubject(arg)),
    register("gitext.openChanges", (arg?: WebviewContextArg) =>
      bindings.openFileChange(arg?.fileTarget, "changes"),
    ),
    register("gitext.openFile", (arg?: WebviewContextArg) =>
      bindings.openFileChange(arg?.fileTarget, "file"),
    ),
  ];
  return vscode.Disposable.from(...subscriptions);
}
