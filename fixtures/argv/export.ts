/**
 * Exports the argv of every `$SRC` command builder to `fixtures/argv/<builder>.json` (P1-04..06).
 * Run from the repo root in a `$SRC` checkout:  pnpm --filter @gitext/core exec vite-node ../../fixtures/argv/export.ts
 * Each row = the positional arguments (JSON) + what the builder returned. The Rust argv-table test replays the
 * same arguments through the Rust builder and compares the result byte for byte.
 */
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import * as localMutations from "../../packages/core/src/git/commands/local-mutations.js";
import * as remote from "../../packages/core/src/git/commands/remote.js";
import * as read from "../../packages/core/src/git/commands/read.js";
import { CASES } from "./cases.js";

const here = dirname(fileURLToPath(import.meta.url));
// Static imports (vite cannot resolve a computed dynamic import); add one line per new group.
const modules: Record<string, Record<string, unknown>> = { read: read as never, "local-mutations": localMutations as never, remote: remote as never };
const only = process.argv.slice(2).find((a) => a.startsWith("--group="))?.slice("--group=".length);

for (const [group, builders] of Object.entries(CASES)) {
  if (only !== undefined && only !== group) {
    continue;
  }
  const mod = modules[group];
  if (mod === undefined) {
    throw new Error(`no module registered for group ${group}`);
  }
  for (const [name, rows] of Object.entries(builders)) {
    const fn = mod[name] as (...args: unknown[]) => unknown;
    if (typeof fn !== "function") {
      throw new Error(`builder ${group}.${name} not found in $SRC`);
    }
    const out = rows.map((row) => {
      const command = fn(...row.args) as { argv: string[]; accessesRemote: boolean; changesRepoState: boolean; kind: string };
      return {
        label: row.label,
        args: row.args,
        command: { argv: command.argv, accessesRemote: command.accessesRemote, changesRepoState: command.changesRepoState, kind: command.kind },
      };
    });
    mkdirSync(join(here, group), { recursive: true });
    writeFileSync(join(here, group, `${name}.json`), JSON.stringify({ builder: name, group, rows: out }, null, 2) + "\n");
  }
}
