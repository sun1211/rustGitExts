/** Opens VS Code's own diff editor for a changed file (V2-03); the Browse pane never renders a diff itself. */
import { join } from "node:path";
import * as vscode from "vscode";
import type { RepositorySession } from "@gitext/core/services";
import type { FileTarget } from "../../shared/service-contract.js";
import { isSafeRelativePath } from "../../shared/service-contract.js";
import { planDiff, planRevisionFile, type DiffSide } from "./diff-plan.js";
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
