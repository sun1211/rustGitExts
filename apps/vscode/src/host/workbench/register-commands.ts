/** Binds every contributed `gitext.*` command to its handler (G4: commands are the API). */
import * as vscode from "vscode";
import type { FileTarget } from "../../shared/service-contract.js";
import type { BrowseCommandArg, BrowseCommands } from "./browse-commands.js";
import type { CommitCommandArg, GitExtCommands } from "./command-handlers.js";

export interface CommandBindings {
  readonly commands: GitExtCommands;
  readonly browseCommands: BrowseCommands;
  /** Opens Browse; with a path (a Source Control repository row), on that repository. */
  readonly browse: (repoPath?: string) => void;
  readonly refresh: () => void;
  readonly selectActiveRepository: (path: string | undefined) => Promise<void>;
  readonly openRepository: () => Promise<void>;
  readonly showOutput: () => void;
  readonly openFileChange: (target: FileTarget | undefined, mode: "changes" | "file") => Promise<void>;
  /** The editor title's "Open File" button: the working copy of the `gitext:` document the editor shows. */
  readonly openWorkingCopy: (resource: vscode.Uri) => Promise<void>;
}

/** The `data-vscode-context` object a webview context menu passes to the command. */
interface WebviewContextArg extends CommitCommandArg, BrowseCommandArg {
  readonly fileTarget?: FileTarget;
}

/**
 * A commit-taking command from the palette or a keybinding gets no argument: it acts on the grid's selection,
 * as the desktop's Browse shortcuts do.
 */
function withSelection(
  arg: WebviewContextArg | undefined,
  browse: BrowseCommands,
): CommitCommandArg | undefined {
  if (arg?.id !== undefined) {
    return arg;
  }
  const id = browse.idsOf(arg)[0];
  return id === undefined ? arg : { id };
}

export function registerCommands(bindings: CommandBindings): vscode.Disposable {
  const { commands, browseCommands: grid } = bindings;
  const register = (id: string, handler: (...args: never[]) => unknown): vscode.Disposable =>
    vscode.commands.registerCommand(id, handler as (...args: unknown[]) => unknown);
  const subscriptions = [
    register("gitext.browse", () => bindings.browse()),
    // The Source Control buttons (hover: "Git Extensions"): VS Code passes the row's `SourceControl`, so Browse
    // opens on that repository. Its own command because a menu entry cannot rename the command it runs.
    register("gitext.browseRepository", (arg?: { readonly rootUri?: vscode.Uri }) =>
      bindings.browse(arg?.rootUri?.fsPath),
    ),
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
    register("gitext.checkoutRevision", (arg?: WebviewContextArg) =>
      commands.checkoutRevision(withSelection(arg, grid)),
    ),
    register("gitext.createBranchAt", (arg?: WebviewContextArg) =>
      commands.createBranchAt(withSelection(arg, grid)),
    ),
    register("gitext.createTagAt", (arg?: WebviewContextArg) => grid.createTag(arg)),
    // Several selected commits are cherry-picked together, oldest first
    register("gitext.cherryPick", (arg?: WebviewContextArg) =>
      grid.idsOf(arg).length > 1
        ? grid.cherryPickSelection(arg)
        : commands.cherryPick(withSelection(arg, grid)),
    ),
    register("gitext.revert", (arg?: WebviewContextArg) => commands.revert(withSelection(arg, grid))),
    register("gitext.resetCurrentBranch", (arg?: WebviewContextArg) =>
      commands.resetCurrentBranch(withSelection(arg, grid)),
    ),
    register("gitext.copyCommitHash", (arg?: WebviewContextArg) => grid.copy(arg, "hash")),
    register("gitext.copyShortHash", (arg?: WebviewContextArg) => grid.copy(arg, "shortHash")),
    register("gitext.copyCommitSubject", (arg?: WebviewContextArg) => grid.copy(arg, "subject")),
    register("gitext.copyCommitMessage", (arg?: WebviewContextArg) => grid.copy(arg, "message")),
    register("gitext.copyCommitAuthor", (arg?: WebviewContextArg) => grid.copy(arg, "author")),
    register("gitext.copyCommitDate", (arg?: WebviewContextArg) => grid.copy(arg, "date")),
    register("gitext.copyRefName", (arg?: WebviewContextArg) => grid.copyRefName(arg)),
    register("gitext.copyCommitInfo", (arg?: WebviewContextArg) => grid.copyCommitInfo(arg)),
    register("gitext.checkoutBranchAt", (arg?: WebviewContextArg) => grid.checkoutBranchAt(arg)),
    register("gitext.renameBranch", (arg?: WebviewContextArg) => grid.renameBranch(arg)),
    register("gitext.deleteBranch", (arg?: WebviewContextArg) => grid.deleteBranch(arg)),
    register("gitext.resetAnotherBranch", (arg?: WebviewContextArg) => grid.resetAnotherBranch(arg)),
    register("gitext.mergeInto", (arg?: WebviewContextArg) => grid.mergeInto(arg)),
    register("gitext.pushBranch", (arg?: WebviewContextArg) => grid.pushBranch(arg)),
    register("gitext.createTag", (arg?: WebviewContextArg) => grid.createTag(arg)),
    register("gitext.deleteTag", (arg?: WebviewContextArg) => grid.deleteTag(arg)),
    register("gitext.createFixupCommit", (arg?: WebviewContextArg) => grid.createFixupCommit(arg, "fixup")),
    register("gitext.createSquashCommit", (arg?: WebviewContextArg) => grid.createFixupCommit(arg, "squash")),
    register("gitext.createAmendCommit", (arg?: WebviewContextArg) => grid.createFixupCommit(arg, "amend")),
    register("gitext.rebase", (arg?: WebviewContextArg) => grid.rebaseOnto(arg)),
    register("gitext.archive", (arg?: WebviewContextArg) => grid.archive(arg)),
    register("gitext.editNotes", (arg?: WebviewContextArg) => grid.editNotes(arg)),
    register("gitext.goToParent", () => grid.goTo("parent")),
    register("gitext.goToChild", () => grid.goTo("child")),
    register("gitext.goToCurrentRevision", () => grid.goTo("head")),
    register("gitext.goToCommit", () => grid.goToCommit()),
    register("gitext.goToMergeBase", (arg?: WebviewContextArg) => grid.goToMergeBase(arg)),
    register("gitext.findInList", () => grid.findInList()),
    register("gitext.searchCommits", () => grid.searchCommits()),
    register("gitext.filterForBranch", (name?: unknown) => grid.filterForBranch(name)),
    register("gitext.grep", (arg?: WebviewContextArg) => grid.grep(arg)),
    register("gitext.compareSelected", (arg?: WebviewContextArg) => grid.compareSelected(arg)),
    register("gitext.compareToBranch", (arg?: WebviewContextArg) => grid.compareToBranch(arg)),
    register("gitext.compareWithCurrent", (arg?: WebviewContextArg) => grid.compareWithCurrent(arg)),
    register("gitext.compareToWorkingDirectory", (arg?: WebviewContextArg) =>
      grid.compareToWorkingDirectory(arg),
    ),
    register("gitext.bisectStart", () => grid.bisectStart()),
    register("gitext.bisectGood", (arg?: WebviewContextArg) => grid.bisectMark(arg, "good")),
    register("gitext.bisectBad", (arg?: WebviewContextArg) => grid.bisectMark(arg, "bad")),
    register("gitext.bisectSkip", () => grid.bisectSkip()),
    register("gitext.bisectStop", () => grid.bisectStop()),
    register("gitext.skipOperation", () => grid.skipOperation()),
    register("gitext.resolveConflicts", () => grid.resolveConflicts()),
    register("gitext.resetChanges", () => grid.resetChanges()),
    register("gitext.stage", (arg?: WebviewContextArg) => grid.stageFile(arg, true)),
    register("gitext.unstage", (arg?: WebviewContextArg) => grid.stageFile(arg, false)),
    register("gitext.discard", (arg?: WebviewContextArg) => grid.discardFile(arg)),
    register("gitext.assumeUnchanged", (arg?: WebviewContextArg) => grid.assumeUnchanged(arg, true)),
    register("gitext.skipWorktree", (arg?: WebviewContextArg) => grid.skipWorktree(arg, true)),
    register("gitext.stopTracking", (arg?: WebviewContextArg) => grid.stopTracking(arg)),
    register("gitext.addToGitignore", (arg?: WebviewContextArg) => grid.addToGitignore(arg)),
    register("gitext.copyFilePath", (arg?: WebviewContextArg) => grid.copyFilePath(arg, false)),
    register("gitext.copyFullFilePath", (arg?: WebviewContextArg) => grid.copyFilePath(arg, true)),
    register("gitext.openFileAtRevision", (arg?: WebviewContextArg) => grid.openFileAtRevision(arg)),
    register("gitext.stash", () => grid.stash()),
    register("gitext.stashStaged", () => grid.stash({ staged: true })),
    register("gitext.createStash", () => grid.stash({ askMessage: true })),
    register("gitext.stashPop", () => grid.stashPop()),
    register("gitext.manageStashes", () => grid.manageStashes()),
    register("gitext.openTerminal", () => grid.openTerminal()),
    register("gitext.revealInOS", () => grid.revealInOS()),
    register("gitext.showCommandLog", () => grid.showCommandLog()),
    register("gitext.openChanges", (arg?: WebviewContextArg) =>
      bindings.openFileChange(arg?.fileTarget, "changes"),
    ),
    // One command, two callers: the webview's file menu passes a context object, while the `editor/title` button
    // (a diff or a revision file open in VS Code) passes the editor's `Uri`
    register("gitext.openFile", (arg?: WebviewContextArg | vscode.Uri) =>
      arg instanceof vscode.Uri
        ? bindings.openWorkingCopy(arg)
        : bindings.openFileChange(arg?.fileTarget, "file"),
    ),
  ];
  return vscode.Disposable.from(...subscriptions);
}
