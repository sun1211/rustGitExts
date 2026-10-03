/** VS Code entry point: `activate`/`deactivate` only (CLAUDE.md rule 8 allows these named exports). */
import type * as vscode from "vscode";
import { ExtensionHost } from "./host/extension-host.js";

let host: ExtensionHost | undefined;

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  host = new ExtensionHost(context);
  context.subscriptions.push(host);
  await host.start();
}

export function deactivate(): void {
  host?.dispose();
  host = undefined;
}
