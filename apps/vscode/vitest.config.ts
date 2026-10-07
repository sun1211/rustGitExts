import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

// Host and shared logic run in Node; webview tests opt into jsdom with a `@vitest-environment` docblock.
// Real-git tests build fixture repositories in temp folders, so give them room.
// `vscode` only exists inside VS Code: tests get the in-memory stand-in from test/support.
export default defineConfig({
  esbuild: { jsx: "automatic" },
  resolve: { alias: { vscode: fileURLToPath(new URL("./test/support/vscode-fake.ts", import.meta.url)) } },
  test: {
    include: ["test/**/*.test.{ts,tsx}"],
    testTimeout: 30_000,
    hookTimeout: 30_000,
  },
});
