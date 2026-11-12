import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

// Host performance scenarios (docs/plan/04-performance R0-03): `test/perf/*.perf.ts`, which the unit
// config (`test/**/*.test.{ts,tsx}`) does not collect, so `pnpm check` never runs them.
// The same `vscode` stand-in as the unit tests; scenarios run one at a time.
export default defineConfig({
  esbuild: { jsx: "automatic" },
  resolve: { alias: { vscode: fileURLToPath(new URL("./test/support/vscode-fake.ts", import.meta.url)) } },
  test: {
    include: ["test/perf/**/*.perf.ts"],
    testTimeout: 300_000,
    hookTimeout: 120_000,
    fileParallelism: false,
  },
});
