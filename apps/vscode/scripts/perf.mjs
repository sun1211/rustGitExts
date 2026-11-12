#!/usr/bin/env node
// Entry point of the VS Code host performance harness (docs/plan/04-performance R0-03).
//
//   pnpm --filter @gitext/vscode perf -- [--scenario <id|all>] [--repo <path>] [--multi <path>] [--json <file>]
//
// `--repo` is the single-repository fixture (perf-20k), `--multi` the folder of repositories (multi-30);
// both come from apps/desktop/scripts/perf/mkrepo.mjs. Without them the scenarios build small ones.
import { spawnSync } from "node:child_process";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const appRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2).filter((arg) => arg !== "--");
const flag = (name) => {
  const index = args.indexOf(`--${name}`);
  return index === -1 ? undefined : args[index + 1];
};
const env = { ...process.env };
if (flag("scenario") !== undefined) env.GITEXT_PERF_SCENARIO = flag("scenario");
if (flag("repo") !== undefined) env.GITEXT_PERF_REPO = resolve(flag("repo"));
if (flag("multi") !== undefined) env.GITEXT_PERF_MULTI = resolve(flag("multi"));
if (flag("json") !== undefined) env.GITEXT_PERF_JSON = resolve(flag("json"));
const result = spawnSync("npx", ["vitest", "run", "--config", "vitest.perf.config.ts", "--reporter=basic"], { cwd: appRoot, env, stdio: "inherit" });
process.exit(result.status ?? 1);
