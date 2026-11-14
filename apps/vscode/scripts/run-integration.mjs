// Runs the integration suite in a real VS Code: builds the extension, then starts `@vscode/test-cli` with this folder's configuration (.vscode-test.mjs).
// Usage: node scripts/run-integration.mjs [--no-build] [--grep=<text>] [--files=<glob>]
//   --no-build  use the dist/ that is already there
//   --grep      only tests whose name contains the text
//   --files     only these test files (comma separated, relative to this folder), in one window
import { existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const argv = process.argv.slice(2);

// 1. Build first, so the tests run the sources as they are now (tests of a stale build prove nothing)
if (!argv.includes("--no-build")) {
  const built = spawnSync(process.execPath, [join(root, "esbuild.mjs")], { cwd: root, stdio: "inherit" });
  if (built.status !== 0) process.exit(built.status ?? 1);
}

// 2. The CLI of @vscode/test-cli, with the options this runner understands passed through
// (the package does not export its bin, so the path inside node_modules is used: with a hoisted install it is at the repository root, otherwise here)
const candidates = [join(root, "node_modules", "@vscode", "test-cli", "out", "bin.mjs"), join(root, "..", "..", "node_modules", "@vscode", "test-cli", "out", "bin.mjs")];
const bin = candidates.find((path) => existsSync(path));
if (!bin) {
  console.error("@vscode/test-cli is not installed: run `pnpm install`.");
  process.exit(2);
}
const grep = argv.find((a) => a.startsWith("--grep="))?.slice("--grep=".length);
const files = argv.find((a) => a.startsWith("--files="))?.slice("--files=".length);
const args = [bin, "--config", join(root, ".vscode-test.mjs"), ...(grep ? ["--grep", grep] : [])];
const result = spawnSync(process.execPath, args, { cwd: root, stdio: "inherit", env: { ...process.env, ...(files ? { GITEXT_TEST_FILES: files } : {}) } });
process.exit(result.status ?? 1);
