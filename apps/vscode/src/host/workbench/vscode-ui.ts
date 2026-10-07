/** VS Code implementations of the UI interfaces (`CommandUi`, `OperationUi`, `PromptUi`). */
import * as vscode from "vscode";
import type { PromptUi } from "../composition/credential-prompter.js";
import type { OperationUi } from "../services/operation-runner.js";
import type { CommandUi, ConfirmOptions, PickItem, TextOptions } from "./command-ui.js";

export class VsCodeCommandUi implements CommandUi {
  async pick<T>(title: string, items: readonly PickItem<T>[], placeHolder?: string): Promise<T | undefined> {
    const chosen = await vscode.window.showQuickPick(
      items.map((item) => ({
        label: item.label,
        ...(item.description === undefined ? {} : { description: item.description }),
        ...(item.detail === undefined ? {} : { detail: item.detail }),
        value: item.value,
      })),
      { title, ...(placeHolder === undefined ? {} : { placeHolder }), matchOnDescription: true },
    );
    return chosen?.value;
  }

  async pickMany<T>(
    title: string,
    items: readonly PickItem<T>[],
    placeHolder?: string,
  ): Promise<readonly T[] | undefined> {
    const chosen = await vscode.window.showQuickPick(
      items.map((item) => ({
        label: item.label,
        ...(item.description === undefined ? {} : { description: item.description }),
        picked: item.picked === true,
        value: item.value,
      })),
      {
        title,
        ...(placeHolder === undefined ? {} : { placeHolder }),
        canPickMany: true,
        matchOnDescription: true,
      },
    );
    return chosen?.map((entry) => entry.value);
  }

  askText(options: TextOptions): Promise<string | undefined> {
    return Promise.resolve(
      vscode.window.showInputBox({
        title: options.title,
        ...(options.prompt === undefined ? {} : { prompt: options.prompt }),
        ...(options.value === undefined ? {} : { value: options.value }),
        ...(options.placeHolder === undefined ? {} : { placeHolder: options.placeHolder }),
        ...(options.validate === undefined
          ? {}
          : { validateInput: (text: string) => options.validate?.(text) }),
      }),
    );
  }

  async confirm(options: ConfirmOptions): Promise<boolean> {
    const answer = await vscode.window.showWarningMessage(
      options.message,
      { modal: true, ...(options.detail === undefined ? {} : { detail: options.detail }) },
      options.confirmLabel,
    );
    return answer === options.confirmLabel;
  }

  info(message: string): void {
    void vscode.window.showInformationMessage(message);
  }

  error(message: string): void {
    void vscode.window.showErrorMessage(message);
  }

  copyToClipboard(text: string): Promise<void> {
    return Promise.resolve(vscode.env.clipboard.writeText(text));
  }

  async pickFolder(title: string): Promise<string | undefined> {
    const chosen = await vscode.window.showOpenDialog({
      canSelectFolders: true,
      canSelectFiles: false,
      canSelectMany: false,
      title,
      openLabel: "Open Repository",
    });
    return chosen?.[0]?.fsPath;
  }
}

export class VsCodeOperationUi implements OperationUi {
  private readonly output: vscode.LogOutputChannel;
  private readonly showOnError: () => boolean;

  constructor(output: vscode.LogOutputChannel, showOnError: () => boolean) {
    this.output = output;
    this.showOnError = showOnError;
  }

  withProgress<T>(
    title: string,
    task: (report: (message: string) => void, signal: AbortSignal) => Promise<T>,
  ): Promise<T> {
    return Promise.resolve(
      vscode.window.withProgress(
        { location: vscode.ProgressLocation.Notification, title: `GitExt: ${title}`, cancellable: true },
        (progress, token) => {
          // Cancel in the notification becomes an AbortSignal that core turns into a `cancelled` result
          const controller = new AbortController();
          token.onCancellationRequested(() => controller.abort());
          return task((message) => progress.report({ message }), controller.signal);
        },
      ),
    );
  }

  showError(message: string): void {
    if (this.showOnError()) {
      this.output.show(true);
    }
    void vscode.window.showErrorMessage(`GitExt: ${message}`, "Show Output").then((choice) => {
      if (choice === "Show Output") {
        this.output.show();
      }
    });
  }

  showInfo(message: string): void {
    void vscode.window.showInformationMessage(`GitExt: ${message}`);
  }

  log(line: string): void {
    this.output.appendLine(line);
  }
}

/** Credential prompts: input box (masked for passwords) plus a one-time "remember" choice. */
export class VsCodePromptUi implements PromptUi {
  async askText(options: {
    readonly prompt: string;
    readonly password: boolean;
  }): Promise<string | undefined> {
    return vscode.window.showInputBox({
      title: "GitExt: Git needs credentials",
      prompt: options.prompt,
      password: options.password,
      ignoreFocusOut: true,
    });
  }

  async confirmRemember(prompt: string): Promise<boolean> {
    const answer = await vscode.window.showInformationMessage(
      `Remember this answer for “${prompt.slice(0, 80)}”?`,
      "Remember",
      "Don't remember",
    );
    return answer === "Remember";
  }
}
