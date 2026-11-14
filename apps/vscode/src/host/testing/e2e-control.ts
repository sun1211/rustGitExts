/**
 * A file-based control channel for end-to-end runs (convention §15). A driver that cannot call the extension API
 * (Playwright drives VS Code from outside the extension host) writes a request to `<dir>/in.json` and reads the answer
 * from `<dir>/out.json`. It exists only when the run sets `GITEXT_E2E=1` and `GITEXT_E2E_CONTROL` to a folder;
 * otherwise nothing is created or watched.
 */
import * as vscode from "vscode";
import { existsSync, readFileSync, renameSync, unlinkSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { GitExtTestApi } from "./test-api.js";

/** A request from the driver: an id (so the answer can be matched), an action and its arguments. */
interface ControlRequest {
  readonly id: number;
  readonly action: string;
  readonly args?: Readonly<Record<string, unknown>>;
}

/** How often the folder is looked at (ms). */
const POLL_MS = 100;

/** Runs one action and returns its JSON-able result. */
export async function runControlAction(api: GitExtTestApi, request: ControlRequest): Promise<unknown> {
  const args = request.args ?? {};
  switch (request.action) {
    // What the driver cannot see from outside: repositories, the model behind the views, context keys, the output channel
    case "state":
      return {
        repositories: api.repositories(),
        active: api.activeRepository(),
        browseOpen: api.browseOpen(),
        state: api.browseState(),
        selection: api.selection(),
        statusBar: api.statusBar(),
        contextKeys: api.contextKeys(),
        log: api.logLines(),
        openedUrls: api.openedUrls(),
        trusted: vscode.workspace.isTrusted,
      };
    // Any command by id (`gitext.*`, `workbench.action.*`): the same entry every palette, menu and keybinding uses
    case "command": {
      const commandArgs = Array.isArray(args["args"]) ? (args["args"] as unknown[]) : [];
      const running = vscode.commands.executeCommand(String(args["id"]), ...commandArgs);
      // A command that waits for a person (a quick pick, a confirmation) would hold the channel until it is answered, and the driver
      // answers it through the window: with `wait: false` the request is answered at once and the command finishes on its own
      if (args["wait"] === false) {
        void Promise.resolve(running).catch(() => undefined);
        return true;
      }
      return (await running) ?? true;
    }
    // Changes a user setting the way the Settings editor does: VS Code writes the file and raises the change event itself. (Editing settings.json
    // from outside depends on VS Code's file watcher noticing it, which now and then it does not; `undefined` removes the setting)
    case "setting":
      await vscode.workspace.getConfiguration().update(String(args["key"]), args["value"], vscode.ConfigurationTarget.Global);
      return true;
    default:
      throw new Error(`unknown action "${request.action}"`);
  }
}

/** Turns a result into text for the answer file; a value that cannot be written (a cycle, a class) answers `true`. */
function serialize(answer: { readonly id: number; readonly result?: unknown; readonly error?: string }): string {
  try {
    return JSON.stringify(answer);
  } catch {
    return JSON.stringify({ id: answer.id, result: true });
  }
}

/** Starts watching the control folder; returns how to stop (`undefined` when the run did not ask for the channel). */
export function startE2EControl(
  api: GitExtTestApi | undefined,
  env: NodeJS.ProcessEnv = process.env,
): vscode.Disposable | undefined {
  // 1. Inert unless the run is an end-to-end run with a control folder
  const dir = env["GITEXT_E2E_CONTROL"];
  if (api === undefined || dir === undefined || dir === "") {
    return undefined;
  }
  const inFile = join(dir, "in.json");
  const outFile = join(dir, "out.json");
  let busy = false;
  // 2. Poll for a request, run it, answer by writing out.json atomically (write then rename), and delete the request
  const timer = setInterval(() => {
    if (busy || !existsSync(inFile)) {
      return;
    }
    busy = true;
    let request: ControlRequest;
    try {
      request = JSON.parse(readFileSync(inFile, "utf8")) as ControlRequest;
      unlinkSync(inFile);
    } catch {
      // A half-written request is read again on the next poll
      busy = false;
      return;
    }
    void runControlAction(api, request)
      .then(
        (result) => ({ id: request.id, result }),
        (error: unknown) => ({ id: request.id, error: error instanceof Error ? error.message : String(error) }),
      )
      .then((answer) => {
        writeFileSync(`${outFile}.tmp`, serialize(answer));
        renameSync(`${outFile}.tmp`, outFile);
        busy = false;
      });
  }, POLL_MS);
  return new vscode.Disposable(() => {
    clearInterval(timer);
  });
}
