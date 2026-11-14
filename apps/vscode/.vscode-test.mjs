// Configuration of `@vscode/test-cli`: the integration suite runs inside a real VS Code (its extension host), on a temporary workspace of git repositories,
// with an empty profile and the end-to-end hooks switched on (`GITEXT_E2E=1`: the extension then returns its test API from `activate`).
// `pnpm --filter ./apps/vscode test:integration` runs it (see scripts/run-integration.mjs).
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig } from "@vscode/test-cli";
import { buildWorkspace } from "./test/support/repos.mjs";
import { findVsCode } from "./test/support/vscode-binary.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const installed = findVsCode();

/**
 * One run: its own VS Code window, empty profile and workspace of repositories (the tests change repositories, and put them back, in their own copy).
 * Files are listed in the order they run (the glob's order is not the name order).
 */
function run(label, files) {
  // (short names: VS Code puts a socket in the user data folder, and a socket path may not be longer than about 100 characters on macOS)
  const work = mkdtempSync(join(tmpdir(), `gxi-${label.slice(0, 3)}-`));
  const { workspace } = buildWorkspace(work);
  return {
    label,
    files,
    extensionDevelopmentPath: here,
    workspaceFolder: workspace,
    // A VS Code from this machine when there is one, otherwise the stable download (version and platform pinned by test-electron)
    ...(installed ? { useInstallation: { fromPath: installed } } : { version: "stable" }),
    // An empty profile; no other extension; no welcome tab; no workspace trust prompt (Restricted Mode is the end-to-end suite's)
    launchArgs: [`--user-data-dir=${join(work, "ud")}`, `--extensions-dir=${join(work, "ext")}`, "--disable-extensions", "--disable-workspace-trust", "--skip-welcome", "--skip-release-notes", "--disable-telemetry"],
    env: { GITEXT_E2E: "1", GITEXT_TEST_WORK: work, GITEXT_TEST_WORKSPACE: workspace },
    mocha: { ui: "bdd", timeout: 60_000, color: false },
  };
}

// GITEXT_TEST_FILES (set by `--files`) runs just those files in one window
export default defineConfig(process.env.GITEXT_TEST_FILES
  ? [run("selected", process.env.GITEXT_TEST_FILES.split(","))]
  : [
      // The activation test needs a window nobody has used yet
      run("activation", ["test/integration/00-activate.spec.mjs"]),
      run("suite", ["01-repositories", "02-commands", "03-refresh", "04-safety-and-log", "05-documents-and-diffs"].map((name) => `test/integration/${name}.spec.mjs`)),
      // Git keeps a repository open once it has opened it: this one needs its own window
      run("source-control", ["test/integration/06-source-control.spec.mjs"]),
    ]);
