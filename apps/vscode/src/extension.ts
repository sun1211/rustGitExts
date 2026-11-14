/** VS Code entry point: `activate`/`deactivate` only (CLAUDE.md rule 8 allows these named exports). */
import type * as vscode from "vscode";
import { ExtensionHost } from "./host/extension-host.js";
import { startE2EControl } from "./host/testing/e2e-control.js";
import type { GitExtTestApi } from "./host/testing/test-api.js";

let host: ExtensionHost | undefined;

/**
 * Returns the test API only for an end-to-end run (`GITEXT_E2E=1`): the extension exports nothing to other
 * extensions in a user's window.
 */
export async function activate(context: vscode.ExtensionContext): Promise<GitExtTestApi | undefined> {
  const e2e = process.env["GITEXT_E2E"] === "1";
  host = new ExtensionHost(context, { e2e });
  context.subscriptions.push(host);
  await host.start();
  if (!e2e) {
    return undefined;
  }
  const api = host.testApi();
  const control = startE2EControl(api);
  if (control !== undefined) {
    context.subscriptions.push(control);
  }
  return api;
}

export function deactivate(): void {
  host?.dispose();
  host = undefined;
}
