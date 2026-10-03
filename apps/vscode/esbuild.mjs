// Two bundles (plan 03 §5.1): the extension host (Node, CommonJS, `vscode` external) and the webview
// (browser, one script + one stylesheet loaded through `asWebviewUri`).
import { build, context } from "esbuild";

const watch = process.argv.includes("--watch");
const production = process.argv.includes("--production") || !watch;

const common = { bundle: true, sourcemap: !production, minify: production, logLevel: "info" };

/** @type {import("esbuild").BuildOptions} */
const hostOptions = {
  ...common,
  entryPoints: ["src/extension.ts"],
  outfile: "dist/host/extension.cjs",
  platform: "node",
  format: "cjs",
  // VS Code 1.101 ships Node 22
  target: "node22",
  external: ["vscode"],
  // Class names are part of error `name`s the host reports: keep them readable when minified
  keepNames: true,
};

/** @type {import("esbuild").BuildOptions} */
const webviewOptions = {
  ...common,
  entryPoints: ["src/webview/index.tsx"],
  outdir: "dist/webview",
  platform: "browser",
  format: "iife",
  target: "chrome120",
  jsx: "automatic",
  define: { "process.env.NODE_ENV": production ? '"production"' : '"development"' },
  loader: { ".css": "css" },
};

if (watch) {
  const contexts = await Promise.all([context(hostOptions), context(webviewOptions)]);
  await Promise.all(contexts.map((entry) => entry.watch()));
} else {
  await Promise.all([build(hostOptions), build(webviewOptions)]);
}
