/** The "GitExt Repositories" tree in the Source Control container (V2-01): one row per repository, the active one marked. */
import * as vscode from "vscode";
import type { RepoSummaryModel } from "../../shared/service-contract.js";

export class RepositoriesTreeProvider implements vscode.TreeDataProvider<RepoSummaryModel> {
  private readonly changed = new vscode.EventEmitter<void>();
  readonly onDidChangeTreeData = this.changed.event;
  private repos: readonly RepoSummaryModel[] = [];
  private active: string | undefined;

  update(repos: readonly RepoSummaryModel[], active: string | undefined): void {
    this.repos = repos;
    this.active = active;
    this.changed.fire();
  }

  getTreeItem(element: RepoSummaryModel): vscode.TreeItem {
    const isActive = element.path === this.active;
    const item = new vscode.TreeItem(element.name, vscode.TreeItemCollapsibleState.None);
    item.description = isActive ? "active" : "";
    item.tooltip = element.path;
    item.iconPath = new vscode.ThemeIcon(isActive ? "repo-selected" : "repo");
    item.contextValue = isActive ? "repo.active" : "repo";
    // Selecting a row makes it the active repository and opens Browse on it
    item.command = {
      command: "gitext.selectActiveRepository",
      title: "Select Repository",
      arguments: [element.path],
    };
    return item;
  }

  getChildren(element?: RepoSummaryModel): RepoSummaryModel[] {
    // Repository rows are leaves; only the root level has children
    return element === undefined ? [...this.repos] : [];
  }
}
