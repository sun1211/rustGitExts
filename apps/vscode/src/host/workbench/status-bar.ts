/** Status bar items (V2-07): repository · branch with ahead/behind, and a "continue/abort" item while an operation is in progress. */
import * as vscode from "vscode";
import type { BrowseStateModel } from "../../shared/service-contract.js";
import { branchItemText, operationItemText } from "./status-text.js";

export class StatusBar {
  private readonly branch: vscode.StatusBarItem;
  private readonly operation: vscode.StatusBarItem;

  constructor() {
    this.branch = vscode.window.createStatusBarItem("gitext.branch", vscode.StatusBarAlignment.Left, 100);
    this.branch.name = "GitExt: Branch";
    this.branch.command = "gitext.checkoutBranch";
    this.operation = vscode.window.createStatusBarItem(
      "gitext.operation",
      vscode.StatusBarAlignment.Left,
      99,
    );
    this.operation.name = "GitExt: Operation in progress";
    this.operation.command = "gitext.continueOperation";
    this.operation.tooltip =
      "An operation is in progress. Click to continue; use “GitExt: Abort Operation” to cancel it.";
    this.operation.backgroundColor = new vscode.ThemeColor("statusBarItem.warningBackground");
  }

  /** What each item shows now, `undefined` while it is hidden (an end-to-end run compares this with the real status bar). */
  private shown: { branch: string | undefined; operation: string | undefined } = {
    branch: undefined,
    operation: undefined,
  };

  update(state: BrowseStateModel, enabled: boolean): void {
    if (!enabled || state.activeRepo === undefined) {
      this.branch.hide();
      this.operation.hide();
      this.shown = { branch: undefined, operation: undefined };
      return;
    }
    this.branch.text = branchItemText(state);
    this.branch.tooltip = `GitExt: ${state.activeRepo}\nClick to check out a branch`;
    this.branch.show();
    const operationText = operationItemText(state);
    if (operationText === undefined) {
      this.operation.hide();
    } else {
      this.operation.text = operationText;
      this.operation.show();
    }
    this.shown = { branch: this.branch.text, operation: operationText };
  }

  /** The text of the visible items (see `shown`). */
  texts(): { readonly branch: string | undefined; readonly operation: string | undefined } {
    return this.shown;
  }

  dispose(): void {
    this.branch.dispose();
    this.operation.dispose();
  }
}
