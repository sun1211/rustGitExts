// End-to-end entry (convention §15): prepares the workspace, then runs every spec in specs/ against the real VS Code with the built extension.
// Flags: --spec=<name> runs one spec file, --grep=<text> runs tests whose name contains the text, --visual includes the pixel comparisons,
// --update-baselines rewrites the visual baselines (review the images before committing them), --vsix adds the installed-VSIX suite.
import { readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { findVsCode } from "../support/vscode-binary.mjs";
import { cleanup, prepare, report } from "./lib/harness.mjs";

const specsDir = join(dirname(fileURLToPath(import.meta.url)), "specs");
const only = process.argv.find((a) => a.startsWith("--spec="))?.slice(7);

console.log("GitExt VS Code end-to-end");
const vscodePath = findVsCode();
if (!vscodePath) {
  console.error("No VS Code found. Install VS Code (1.101 or newer) or set GITEXT_VSCODE_PATH to its executable.");
  process.exit(2);
}
console.log(`VS Code: ${vscodePath}`);
prepare();
// Specs register and run their tests when imported, in file-name order
for (const file of readdirSync(specsDir).filter((f) => f.endsWith(".spec.mjs")).sort()) {
  if (only && !file.includes(only)) continue;
  await import(join(specsDir, file));
}
const code = report();
cleanup();
process.exit(code);
