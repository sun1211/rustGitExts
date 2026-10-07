// Two bundles (plan 03 §5.1): the extension host (Node, CommonJS, `vscode` external) and the webview
// (browser, one script + one stylesheet loaded through `asWebviewUri`).
import { build, context } from "esbuild";

const watch = process.argv.includes("--watch");
const production = process.argv.includes("--production") || !watch;

const common = { bundle: true, sourcemap: !production, minify: production, logLevel: "info" };

/** The `require("./iconv.cjs")` of `text-codec.ts` stays a runtime require of the sibling bundle. */
const keepIconvBundleExternal = {
  name: "keep-iconv-bundle-external",
  setup(pluginBuild) {
    pluginBuild.onResolve({ filter: /^\.\/iconv\.cjs$/ }, (args) => ({ path: args.path, external: true }));
  },
};

/** @type {import("esbuild").BuildOptions} */
const hostOptions = {
  ...common,
  entryPoints: { extension: "src/extension.ts", iconv: "src/host/composition/iconv-entry.ts" },
  outdir: "dist/host",
  entryNames: "[name]",
  outExtension: { ".js": ".cjs" },
  platform: "node",
  format: "cjs",
  // VS Code 1.101 ships Node 22
  target: "node22",
  external: ["vscode"],
  // `iconv-lite` is 2/3 of the host: a separate bundle, loaded only for a non-UTF-8 repository (`text-codec.ts`)
  define: { "process.env.GITEXT_ICONV_PATH": '"./iconv.cjs"' },
  plugins: [keepIconvBundleExternal],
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
