/**
 * `ProcessLauncher` over `child_process.spawn` (architect §4.4). Desktop's real implementation
 * additionally uses Electron's `shell.openPath`/`shell.openExternal` for the "browser" kind (that
 * belongs in `apps/desktop`, which may import Electron — this package may not, convention §5.1);
 * this Node-only version covers difftool/mergetool/editor/terminal/gitk/git-gui launches, which
 * are always a plain external command.
 */
import { spawn } from "node:child_process";
import type { LaunchKind, LaunchRequest, LaunchResult, ProcessLauncher } from "@gitext/core/interfaces";

const SUPPORTED_KINDS: readonly LaunchKind[] = ["difftool", "mergetool", "editor", "gitk", "git-gui", "terminal"];

export const nodeProcessLauncher: ProcessLauncher = {
  supports: new Set(SUPPORTED_KINDS),
  launch(request: LaunchRequest): Promise<LaunchResult> {
    return new Promise((resolve) => {
      const child = spawn(request.command, [...request.args], {
        cwd: request.cwd,
        // Detached so a long-lived tool (an editor, a terminal) doesn't die with the app.
        detached: true,
        stdio: "ignore",
      });
      child.on("error", () => resolve({ exitCode: undefined }));
      child.on("spawn", () => {
        child.unref();
        resolve({ exitCode: undefined });
      });
    });
  },
};
