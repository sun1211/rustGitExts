// Helpers of the integration suite: the running extension's test API, a wait that polls a condition, the repositories of the fixture workspace and
// the git commands a scenario uses to change them from outside (what a terminal does while the extension is running).
// The tests run inside VS Code's extension host, where `vscode` is reached through `require` (an ES import of it is not intercepted).
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { createRestorer } from "../support/repos.mjs";

export { commitFile, createRestorer, git, gitAt, pushFromAnotherClone, writeIn } from "../support/repos.mjs";

export const vscode = createRequire(import.meta.url)("vscode");
/** The extension's own folder (where package.json is): the workspace is in a temp folder, so the manifest is read from here. */
export const extensionRoot = join(dirname(fileURLToPath(import.meta.url)), "..", "..");

/** The extension's full id: publisher and name (VS Code compares ids without regard to case). */
export const EXTENSION_ID = "gitext.gitext";

/** The folder of the run (workspace, remote), and the repositories in it. */
export const work = process.env.GITEXT_TEST_WORK;
export const workspacePath = process.env.GITEXT_TEST_WORKSPACE;
export const demo = join(workspacePath, "demo-repo");
export const scripts = join(workspacePath, "tools", "scripts-repo");
export const remote = join(work, "origin.git");

/** Activates the extension and returns its test API (present because the run sets GITEXT_E2E). */
export async function activate() {
  const extension = vscode.extensions.getExtension(EXTENSION_ID);
  if (!extension) throw new Error("the extension under test is not installed");
  const api = extension.isActive ? extension.exports : await extension.activate();
  if (!api) throw new Error("the extension returned no test API: is GITEXT_E2E set for this run?");
  return api;
}

/** Polls `condition` until it returns something truthy, or fails with `what` after `timeoutMs`. */
export async function until(condition, what, timeoutMs = 30_000) {
  // Every 50 ms: the host answers through promises, file events and webview messages, never synchronously
  const started = Date.now();
  // The deadline is checked after each look, so a condition that is true at once never waits
  for (;;) {
    const value = await condition();
    if (value) return value;
    if (Date.now() - started > timeoutMs) throw new Error(`timed out waiting for ${what}`);
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
}

/** Waits until the model behind the views satisfies `predicate` (the host refreshes it a moment after a repository changes). */
export const untilState = (api, predicate, what, timeoutMs = 30_000) => until(() => { const s = api.browseState(); return s && predicate(s) ? s : undefined; }, what, timeoutMs);

/** Closes every editor (each test starts from an empty window). */
export async function closeAll() {
  await vscode.commands.executeCommand("workbench.action.closeAllEditors");
}

/** Changes a user setting the way the Settings editor does (`undefined` removes it). */
export const setSetting = (key, value) => vscode.workspace.getConfiguration().update(key, value, vscode.ConfigurationTarget.Global);

/** The Browse panels open in the window (webview tabs of this extension). */
export const browseTabs = () => vscode.window.tabGroups.all.flatMap((group) => group.tabs).filter((tab) => tab.input instanceof vscode.TabInputWebview && String(tab.input.viewType).endsWith("gitext.browse"));

/**
 * Puts the demo repository (and its remote) back as the fixture built them (see `createRestorer`). The starting point is recorded when this file is
 * first loaded, which is before any test has changed anything.
 */
export const restoreDemo = createRestorer({ demo, remote });
