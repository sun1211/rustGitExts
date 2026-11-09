/** Opens VS Code's own diff editor for a changed file (V2-03); the Browse pane never renders a diff itself. */
import { stat } from "node:fs/promises";
import { join } from "node:path";
import * as vscode from "vscode";
import type { RepositorySession } from "@gitext/core/services";
import type { FileTarget } from "../../shared/service-contract.js";
import { isSafeRelativePath } from "../../shared/service-contract.js";
import { planDiff, planRevisionFile, planWorkingCopy, type DiffSide } from "./diff-plan.js";
import { buildGitextQuery, EMPTY_REF, GITEXT_SCHEME } from "./uri-codec.js";

export function sideUri(side: DiffSide, repo: string): vscode.Uri {
  switch (side.kind) {
    case "empty":
      return vscode.Uri.from({
        scheme: GITEXT_SCHEME,
        path: "/empty",
        query: buildGitextQuery(repo, EMPTY_REF),
      });
    case "git":
      return vscode.Uri.from({
        scheme: GITEXT_SCHEME,
        path: `/${side.path}`,
        query: buildGitextQuery(repo, side.ref),
      });
    case "file":
      return vscode.Uri.file(join(repo, side.path));
  }
}

export async function openChangedFile(session: RepositorySession, target: FileTarget): Promise<void> {
  const repo = session.workingDir;
  // A file of the tree at a commit (File tree tab) is shown read-only, not diffed
  if (target.kind === "revision") {
    await vscode.commands.executeCommand("vscode.open", sideUri(planRevisionFile(target), repo), {
      preview: true,
    });
    return;
  }
  const plan = planDiff(target);
  // A deleted file has no working-tree side and a new untracked one no index side: both fall back to opening what exists
  if (target.kind === "worktree" && target.file.kind === "deleted" && !target.file.isStaged) {
    await vscode.commands.executeCommand(
      "vscode.diff",
      sideUri(plan.left, repo),
      sideUri({ kind: "empty" }, repo),
      plan.title,
    );
    return;
  }
  await vscode.commands.executeCommand(
    "vscode.diff",
    sideUri(plan.left, repo),
    sideUri(plan.right, repo),
    plan.title,
    { preview: true, preserveFocus: false },
  );
}

/**
 * The "Open File" button in the title bar of an editor showing a `gitext:` document (a commit diff, or a file opened
 * at a revision): goes to that file in the working tree, where it can be edited. `resource` is what VS Code passes an
 * `editor/title` command, which for a diff is the modified (right) side.
 */
export async function openWorkingCopyOf(resource: vscode.Uri): Promise<void> {
  const plan = planWorkingCopy(resource.path, resource.query);
  if (plan.kind === "unsupported") {
    return;
  }
  if (plan.kind === "empty-side") {
    void vscode.window.showInformationMessage(
      "GitExt: this commit deleted the file, so there is no working copy to open.",
    );
    return;
  }
  const absolute = join(plan.repo, plan.path);
  // The file can be gone from the checked-out tree (renamed or deleted later, or another branch is checked out);
  // say so instead of letting VS Code open an empty tab for a missing file
  if (!(await isFile(absolute))) {
    void vscode.window.showInformationMessage(`GitExt: ${plan.path} does not exist in the working tree.`);
    return;
  }
  await vscode.commands.executeCommand("vscode.open", vscode.Uri.file(absolute));
}

async function isFile(path: string): Promise<boolean> {
  try {
    return (await stat(path)).isFile();
  } catch {
    // Missing, or not readable: either way there is nothing to open
    return false;
  }
}

/** Opens the file as it is in the working tree (the "Open File" action). */
export async function openWorkingFile(session: RepositorySession, relativePath: string): Promise<void> {
  if (!isSafeRelativePath(relativePath)) {
    throw new Error("Refusing to open a path outside the repository.");
  }
  await vscode.commands.executeCommand(
    "vscode.open",
    vscode.Uri.file(join(session.workingDir, relativePath)),
  );
}
