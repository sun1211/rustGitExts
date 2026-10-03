#!/usr/bin/env node
// Regenerates src/webview/design.css from the design system page, so the webview keeps using the
// design's own classes. Takes the <style> block up to (not including) the doc-page chrome (`.shell`, `.rail`...).
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
const html = readFileSync(join(root, "docs/design/design-system.html"), "utf8");
const start = html.indexOf("<style>") + "<style>".length;
const end = html.indexOf("</style>");
const css = html.slice(start, end);
// Everything before the doc-page layout is the design system itself; the page chrome starts at `.shell`
const chromeStart = css.indexOf("* { box-sizing: border-box; }\nhtml, body");
const body = css.slice(0, chromeStart === -1 ? css.length : chromeStart).trimEnd();
const header = `/*
 * GitExt design tokens and component styles, copied (rules unchanged, prettier-formatted) from docs/design/design-system.html
 * (the <style> block up to the doc-page chrome) so the VS Code webview renders the design's own
 * classes (.toolbar, .toolbar-pill, .btn, .grid-row, .ref-badge, .tree-row ...) pixel for pixel.
 * Regenerate with apps/vscode/scripts/sync-design-css.mjs when the design system changes.
 * Light tokens live on :root, dark on :root[data-theme="dark"] (set by theme.ts from VS Code's theme kind).
 */
`;
const target = join(root, "apps/vscode/src/webview/design.css");
writeFileSync(target, `${header}${body}\n`);
// The repo formats every file with prettier; keep the generated file in that shape so regeneration is a no-op diff
execFileSync("pnpm", ["exec", "prettier", "--write", target], { cwd: root, stdio: "ignore" });
console.log("design.css regenerated");
