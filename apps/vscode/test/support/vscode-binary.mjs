// Finds the VS Code the end-to-end suite runs against: `GITEXT_VSCODE_PATH` (the Code executable), or a VS Code installed on this machine.
// The suite never downloads one: a run on a bare machine says so and stops (set the variable to a VS Code 1.101 or newer).
import { existsSync } from "node:fs";
import { dirname, join } from "node:path";

/** Where VS Code stable is usually installed, per platform. */
const CANDIDATES = {
  darwin: ["/Applications/Visual Studio Code.app/Contents/MacOS/Code", "/Applications/Visual Studio Code.app/Contents/MacOS/Electron"],
  win32: [`${process.env.LOCALAPPDATA ?? ""}\\Programs\\Microsoft VS Code\\Code.exe`, "C:\\Program Files\\Microsoft VS Code\\Code.exe"],
  linux: ["/usr/share/code/code", "/opt/visual-studio-code/code", "/usr/lib/code/code"],
};

/** The executable path to use, or `undefined` when none is installed. */
export function findVsCode() {
  // 1. An explicit path wins (CI, another version, insiders)
  const given = process.env.GITEXT_VSCODE_PATH;
  if (given) return given;
  // 2. A machine install
  return (CANDIDATES[process.platform] ?? []).find((path) => existsSync(path));
}

/** The `code` command line tool that belongs to a VS Code executable (it installs extensions), or `undefined`. */
export function findVsCodeCli(executablePath) {
  // The tool sits at a fixed place relative to the executable on each platform
  const candidates = {
    darwin: [join(dirname(executablePath), "..", "Resources", "app", "bin", "code")],
    win32: [join(dirname(executablePath), "bin", "code.cmd")],
    linux: [join(dirname(executablePath), "bin", "code")],
  };
  return (candidates[process.platform] ?? []).find((path) => existsSync(path));
}
