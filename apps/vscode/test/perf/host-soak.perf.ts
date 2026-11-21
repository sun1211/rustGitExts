/**
 * Long-run resource soak of the extension host (docs/issues/vscode-resource-use-long-run.md): the real `ExtensionHost`,
 * activated against the `vscode` stand-in, over two real repositories (a 50k-commit one and a small one), driven the way
 * the Browse panel drives it. It measures what the extension costs VS Code's shared extension host over hours:
 *   idle     the panel open on the big repository, nothing happens, IDLE_MIN minutes
 *   running  one round every ROUND_SEC: a history page and the selected commit's details; every 4th an editor save, every
 *            4th a terminal commit; every 6th a search; every 10th the history grown by a page (up to DEEP_ROWS); every 15th
 *            the other repository and back
 *   load     LOAD_MIN minutes of the same, back to back, with an event-loop lag probe
 *   recover  RECOVER_MIN minutes idle again, then a page, a commit's details, a search and a switch: the price of a release
 * A sampler reads every SAMPLE_SEC: this process's heap (after a forced GC, so it is what is still reachable), external
 * memory, resident size and CPU; the live `git` processes it started; on every HEAVY_EVERY-th sample the macOS footprint.
 * Lines go to <out>/samples.jsonl as they are taken; report.md is written at the end.
 *
 * Opt-in, never part of `pnpm check`:
 *   SOAK=1 SOAK_REPO=<soak-50k> SOAK_SIDE=<soak-side> npx vitest run --config vitest.perf.config.ts host-soak   (SMOKE=1: ~5 minutes)
 * Fixtures: `node apps/desktop/scripts/perf/mkrepo.mjs <dir>/soak-50k 50000 --refs 500 --files 3000` (and `soak-side 5000 --files 300`).
 */
import { execFileSync } from "node:child_process";
import { appendFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { setFlagsFromString } from "node:v8";
import { runInNewContext } from "node:vm";
import { createRemoteServices } from "@gitext/protocol";
import { afterAll, describe, it } from "vitest";
import type { ExtensionContext } from "vscode";
import { activate, deactivate } from "../../src/extension.js";
import { createPostMessageTransport } from "../../src/shared/post-message-transport.js";
import { DEFAULT_REVISION_FILTER, type RevisionPageBaseModel, type VsCodeServices } from "../../src/shared/service-contract.js";
import { fake, resetVscodeFake, Uri, type FakePanel } from "../support/vscode-fake.js";

const enabled = process.env["SOAK"] === "1";
const smoke = process.env["SMOKE"] === "1";
/** Minutes of each phase and the cadences; a smoke run shrinks them all. */
const num = (name: string, full: number, small: number): number => Number(process.env[name] ?? (smoke ? small : full));
const IDLE_MIN = num("IDLE_MIN", 20, 1);
const RUN_MIN = num("RUN_MIN", 20, 1.5);
const ROUND_SEC = num("ROUND_SEC", 10, 4);
const LOAD_MIN = num("LOAD_MIN", 10, 1);
const RECOVER_MIN = num("RECOVER_MIN", 15, 1);
const SAMPLE_SEC = num("SAMPLE_SEC", 15, 5);
const HEAVY_EVERY = num("HEAVY_EVERY", 4, 2);
const DEEP_ROWS = num("DEEP_ROWS", 20_000, 5_000);
const PAGE = 1000;

const RESULTS = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "perf-results", "soak");
const runDir = join(RESULTS, `${new Date().toISOString().replace(/[:.]/g, "-")}${process.env["SOAK_LABEL"] === undefined ? "" : `-${process.env["SOAK_LABEL"]}`}`);
const samplesFile = join(runDir, "samples.jsonl");
const sleep = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));
const scratch: string[] = [];
let phase = "start";

interface Sample {
  readonly kind: "sample";
  readonly at: number;
  readonly phase: string;
  readonly cpuPercent: number;
  readonly heapMb: number;
  readonly externalMb: number;
  readonly rssMb: number;
  readonly gitProcesses: number;
  readonly gitRssMb: number;
  readonly footprintMb?: number;
}
interface SoakEvent {
  readonly kind: "event";
  readonly at: number;
  readonly phase: string;
  readonly metric: string;
  readonly value: number;
  readonly unit: string;
  readonly note?: string;
}
type Line = Sample | SoakEvent;

/** Appends a line (a crash loses nothing) and echoes it short. */
const write = (line: Line): void => {
  appendFileSync(samplesFile, `${JSON.stringify(line)}\n`);
  // Events in full, samples in one compact line
  if (line.kind === "event") console.log(`[vsoak] ${line.phase} ${line.metric} ${line.value.toFixed(1)} ${line.unit}${line.note === undefined ? "" : ` (${line.note})`}`);
  else console.log(`[vsoak] ${line.phase} cpu ${line.cpuPercent.toFixed(2)}% heap ${line.heapMb.toFixed(1)} ext ${line.externalMb.toFixed(1)} rss ${line.rssMb.toFixed(0)} git ${line.gitProcesses}`);
};
const event = (metric: string, value: number, unit: string, note?: string): void => write({ kind: "event", at: Date.now(), phase, metric, value, unit, ...(note === undefined ? {} : { note }) });

/** A forced collection (the flag is set once), so the heap reading is what is still reachable. */
const collect = (() => {
  setFlagsFromString("--expose-gc");
  const gc = runInNewContext("gc") as () => void;
  return gc;
})();

/** The `git` processes under this process, with their resident size (MB). */
const gitChildren = (): { count: number; rssMb: number } => {
  const rows = execFileSync("ps", ["-axo", "pid=,ppid=,rss=,comm="], { encoding: "utf8" })
    .split("\n")
    // Matches `pid ppid rss command`
    .map((line) => /^\s*(\d+)\s+(\d+)\s+(\d+)\s+(.+?)\s*$/.exec(line))
    .filter((match): match is RegExpExecArray => match !== null)
    .map((match) => ({ pid: Number(match[1]), ppid: Number(match[2]), rssMb: Number(match[3]) / 1024, command: match[4] ?? "" }));
  const tree = new Set([process.pid]);
  // Walk down until no new child joins
  for (let grew = true; grew; ) {
    grew = false;
    for (const row of rows) {
      // A child of the tree joins it
      if (!tree.has(row.pid) && tree.has(row.ppid)) {
        tree.add(row.pid);
        grew = true;
      }
    }
  }
  const gits = rows.filter((row) => tree.has(row.pid) && (row.command.split("/").pop() ?? "") === "git");
  return { count: gits.length, rssMb: gits.reduce((sum, row) => sum + row.rssMb, 0) };
};

/** This process's macOS physical footprint in MB; undefined elsewhere. */
const footprint = (): number | undefined => {
  // Only macOS has the tool
  if (process.platform !== "darwin") return undefined;
  try {
    const text = execFileSync("footprint", [String(process.pid)], { encoding: "utf8", timeout: 10_000 });
    // Matches "Footprint: 163 MB" (KB, MB or GB)
    const match = /Footprint:\s+([\d.]+)\s+([KMG])B/.exec(text);
    // No such line: not a measurement
    if (match === null) return undefined;
    // The unit scales the number to MB
    return Number(match[1]) * (match[2] === "K" ? 1 / 1024 : match[2] === "G" ? 1024 : 1);
  } catch {
    // The tool may not read this process
    return undefined;
  }
};

/** Samples until stopped; the returned function stops it. */
const startSampler = (): (() => Promise<void>) => {
  let stopped = false;
  let tick = 0;
  let last = { at: performance.now(), cpu: process.cpuUsage() };
  const loop = (async () => {
    // One reading every SAMPLE_SEC
    while (!stopped) {
      await sleep(SAMPLE_SEC * 1000);
      const now = { at: performance.now(), cpu: process.cpuUsage() };
      // Formula: CPU % of one core = (Δuser + Δsystem µs) / (Δwall ms × 1000) × 100
      const cpuPercent = ((now.cpu.user - last.cpu.user + now.cpu.system - last.cpu.system) / ((now.at - last.at) * 1000)) * 100;
      last = now;
      // The stand-in keeps every message posted to the panel and every output line: test bookkeeping, not the extension's
      // memory, so it is emptied before each reading
      fake.state.outputLines.length = 0;
      fake.state.executed.length = 0;
      for (const panel of fake.state.panels) panel.webview.posted.length = 0; // every panel's record of posted messages
      collect();
      const memory = process.memoryUsage();
      const git = gitChildren();
      const heavy = tick % HEAVY_EVERY === 0 ? footprint() : undefined;
      write({
        kind: "sample", at: Date.now(), phase, cpuPercent, heapMb: memory.heapUsed / 1048576, externalMb: memory.external / 1048576, rssMb: memory.rss / 1048576,
        gitProcesses: git.count, gitRssMb: git.rssMb, ...(heavy === undefined ? {} : { footprintMb: heavy }),
      });
      tick += 1;
    }
  })();
  return async () => {
    stopped = true;
    await loop;
  };
};

/** The webview's side of the panel: the same transport and typed client the real bundle builds. */
const connect = (panel: FakePanel): VsCodeServices => {
  const transport = createPostMessageTransport({
    post: (message) => panel.webview.receive(message),
    listen: (handler) => {
      const original = panel.webview.postMessage;
      panel.webview.postMessage = async (message) => {
        queueMicrotask(() => handler(message));
        return original(message);
      };
      return () => undefined;
    },
  });
  return createRemoteServices<VsCodeServices>(transport);
};

/** A fresh copy of a fixture: the soak commits to it. */
const copyFixture = (source: string): string => {
  // Without the fixture there is nothing to measure
  if (!existsSync(source)) throw new Error(`fixture not found: ${source} (see the file header)`);
  const parent = mkdtempSync(join(tmpdir(), "gitext-vsoak-"));
  scratch.push(parent);
  const target = join(parent, basename(source));
  cpSync(source, target, { recursive: true });
  return target;
};

const context = (root: string): ExtensionContext => {
  const memento = new Map<string, unknown>();
  return {
    subscriptions: [],
    extensionUri: Uri.file("/ext"),
    globalStorageUri: Uri.file(join(root, "global-storage")),
    workspaceState: { get: (key: string) => memento.get(key), update: async (key: string, value: unknown) => void memento.set(key, value) },
    secrets: { get: async () => undefined, store: async () => undefined, delete: async () => undefined },
  } as unknown as ExtensionContext;
};

/** Times `step`; a failure is recorded and the soak goes on. */
const timed = async (metric: string, step: () => Promise<unknown>): Promise<void> => {
  const t0 = performance.now();
  try {
    await step();
    event(metric, performance.now() - t0, "ms");
  } catch (error) {
    // Only the first line of the message: it names the step, never repository content
    event("step-error", 1, "count", `${metric}: ${(error instanceof Error ? error.message : String(error)).split("\n")[0] ?? ""}`);
  }
};

/** Runs `body` until `minutes` have passed (at least once). */
const forMinutes = async (minutes: number, body: (i: number) => Promise<void>): Promise<void> => {
  const end = Date.now() + minutes * 60_000;
  let i = 0;
  // Each round runs whole
  do {
    await body(i);
    i += 1;
  } while (Date.now() < end);
};

/** Builds report.md: per phase CPU, heap, external, resident, footprint and git processes; then the timed steps. */
const writeReport = (): void => {
  const lines = readFileSync(samplesFile, "utf8").trim().split("\n").map((line) => JSON.parse(line) as Line);
  const samples = lines.filter((line): line is Sample => line.kind === "sample");
  const events = lines.filter((line): line is SoakEvent => line.kind === "event");
  const f = (value: number | undefined, digits = 1): string => (value === undefined ? "-" : value.toFixed(digits));
  const out = [`# VS Code host soak ${basename(runDir)}`, "", "| phase | samples | CPU % mean | heap MB first → last (max) | external MB first → last | RSS MB first → last | footprint MB first → last | git processes last (max) | git RSS MB last |", "|---|---|---|---|---|---|---|---|---|"];
  // One row per phase, in the order they ran
  for (const name of [...new Set(samples.map((s) => s.phase))]) {
    const own = samples.filter((s) => s.phase === name);
    const first = own[0] as Sample;
    const lastOne = own[own.length - 1] as Sample;
    const fps = own.map((s) => s.footprintMb).filter((v): v is number => v !== undefined);
    out.push(`| ${name} | ${own.length} | ${f(own.reduce((a, s) => a + s.cpuPercent, 0) / own.length, 2)} | ${f(first.heapMb)} → ${f(lastOne.heapMb)} (${f(Math.max(...own.map((s) => s.heapMb)))}) | ${f(first.externalMb)} → ${f(lastOne.externalMb)} | ${f(first.rssMb, 0)} → ${f(lastOne.rssMb, 0)} | ${f(fps[0], 0)} → ${f(fps[fps.length - 1], 0)} | ${lastOne.gitProcesses} (${Math.max(...own.map((s) => s.gitProcesses))}) | ${f(lastOne.gitRssMb)} |`);
  }
  out.push("", "| phase | step | n | median ms | p95 ms | max ms |", "|---|---|---|---|---|---|");
  // One row per (phase, metric)
  for (const key of [...new Set(events.map((e) => `${e.phase}\u0000${e.metric}`))]) {
    const [name, metric] = key.split("\u0000") as [string, string];
    const values = events.filter((e) => e.phase === name && e.metric === metric).map((e) => e.value).sort((a, b) => a - b);
    // Nearest-rank quantile
    const at = (q: number): number => values[Math.min(values.length - 1, Math.ceil(q * values.length) - 1)] as number;
    out.push(`| ${name} | ${metric} | ${values.length} | ${f(at(0.5))} | ${f(at(0.95))} | ${f(values[values.length - 1])} |`);
  }
  const notes = events.filter((e) => e.note !== undefined);
  // Failures, if any
  if (notes.length > 0) out.push("", ...notes.map((e) => `- ${e.phase} ${e.note as string}`));
  writeFileSync(join(runDir, "report.md"), `${out.join("\n")}\n`);
};

afterAll(() => {
  deactivate();
  // Every copied fixture
  for (const folder of scratch.splice(0)) rmSync(folder, { recursive: true, force: true });
  // A run that started has samples
  if (existsSync(samplesFile)) writeReport();
});

describe.runIf(enabled)("vscode host resource soak", () => {
  it("idle, running, load and recover", async () => {
    mkdirSync(runDir, { recursive: true });
    writeFileSync(join(runDir, "config.json"), JSON.stringify({ IDLE_MIN, RUN_MIN, ROUND_SEC, LOAD_MIN, RECOVER_MIN, SAMPLE_SEC, DEEP_ROWS, smoke }, undefined, 2));
    const repo = copyFixture(process.env["SOAK_REPO"] ?? "");
    const side = copyFixture(process.env["SOAK_SIDE"] ?? "");
    const file = execFileSync("git", ["ls-files"], { cwd: repo, encoding: "utf8" }).split("\n").find((path) => path.endsWith(".txt") || path.endsWith(".ts")) ?? "f.txt";
    resetVscodeFake();
    fake.state.workspaceFolders = [{ uri: Uri.file(repo), name: basename(repo) }, { uri: Uri.file(side), name: basename(side) }];
    await activate(context(mkdtempSync(join(tmpdir(), "gitext-vsoak-storage-"))));
    // Both repositories found, the big one active, the panel open and in front
    const deadline = Date.now() + 60_000;
    // Discovery runs in the background
    while (fake.state.contexts.get("gitext.repoCount") !== 2 && Date.now() < deadline) await sleep(50);
    await fake.state.commands.get("gitext.browseRepository")?.();
    const panel = fake.state.panels[0] as FakePanel;
    const services = connect(panel);
    await services.selectRepository(repo);

    // The grid's state: the page it holds (its token and size), like the webview's `mergeRevisionPage`
    let base: RevisionPageBaseModel | undefined;
    let limit = PAGE;
    let rows: readonly { id: string }[] = [];
    const page = async (): Promise<void> => {
      const result = await services.getRevisions({ ...DEFAULT_REVISION_FILTER, maxCount: limit }, base);
      rows = result.reused === undefined || result.reused === 0 ? result.rows : [...rows.slice(0, result.reused), ...result.rows];
      base = result.token === undefined ? undefined : { token: result.token, count: rows.length };
    };
    const details = (index: number): Promise<unknown> => services.getCommit((rows[index % Math.max(1, Math.min(rows.length, 50))] as { id: string }).id);
    let commits = 0;
    const terminalCommit = async (): Promise<void> => {
      commits += 1;
      writeFileSync(join(repo, file), `soak ${commits}\n`);
      execFileSync("git", ["-c", "user.email=soak@example.com", "-c", "user.name=Soak", "commit", "-q", "-a", "-m", `Soak ${commits}`], { cwd: repo });
      // The webview reloads on the change event; this plays that reload once the watcher's quiet period is over
      await sleep(900);
      await page();
    };
    const save = (round: number): void => {
      writeFileSync(join(repo, file), `edit ${round}\n`);
      // VS Code's own watcher reports a save inside a workspace folder; the stand-in plays it by hand
      fake.state.fileWatchers.find((watcher) => watcher.pattern.base === repo)?.fireChange(Uri.file(join(repo, file)));
    };
    const search = (query: string): Promise<unknown> => services.searchCommits({ query, scope: "current-branch", matchCase: false, wholeWord: false, semantic: false });
    const switchAndBack = async (): Promise<void> => {
      // The other repository with a fresh grid (one page, no base), then back the same way
      await services.selectRepository(side);
      base = undefined;
      limit = PAGE;
      await page();
      await services.selectRepository(repo);
      base = undefined;
      await page();
    };
    const deeper = async (pages: number): Promise<void> => {
      // Grow the page like "load more", at most to DEEP_ROWS, then back to one page as the grid does after a change
      for (let index = 0; index < pages && limit < DEEP_ROWS; index += 1) {
        limit += PAGE;
        await page();
      }
      event("rows held", rows.length, "rows");
      limit = PAGE;
    };

    await page();
    await details(0);
    const stop = startSampler();

    phase = "idle";
    await sleep(IDLE_MIN * 60_000);

    phase = "running";
    await forMinutes(RUN_MIN, async (i) => {
      const t0 = Date.now();
      await timed("page + details", async () => {
        await page();
        await details(i);
      });
      // Every 4th round a save, two rounds later a terminal commit
      if (i % 4 === 1) save(i);
      else if (i % 4 === 3) await timed("terminal commit → page", terminalCommit);
      // Every 6th a search; every 10th deeper history; every 15th the other repository and back
      if (i % 6 === 5) await timed("search", () => search(`soak ${i % 7}`));
      if (i % 10 === 9) await timed("load deeper", () => deeper(3));
      if (i % 15 === 14) await timed("switch and back", switchAndBack);
      await sleep(Math.max(0, ROUND_SEC * 1000 - (Date.now() - t0)));
    });

    phase = "load";
    await forMinutes(LOAD_MIN, async (i) => {
      // Event-loop lag over the round: the largest delay past a 10 ms tick
      let lag = 0;
      let tickAt = performance.now();
      const probe = setInterval(() => {
        const now = performance.now();
        lag = Math.max(lag, now - tickAt - 10);
        tickAt = now;
      }, 10);
      await timed("10 × details", async () => {
        // Ten selections in a row
        for (let index = 0; index < 10; index += 1) await details(i * 10 + index);
      });
      // A commit, a search, or deeper history, in turn; every 4th also the other repository and back
      if (i % 3 === 0) await timed("terminal commit → page", terminalCommit);
      else if (i % 3 === 1) await timed("search", () => search(`soak ${i}`));
      else await timed("load deeper", () => deeper(5));
      // Every 4th round
      if (i % 4 === 3) await timed("switch and back", switchAndBack);
      clearInterval(probe);
      event("longest event-loop stall", lag, "ms");
    });

    phase = "recover";
    await sleep(RECOVER_MIN * 60_000);
    await timed("page + details after recovery", async () => {
      await page();
      await details(1);
    });
    await timed("search after recovery", () => search("soak 3"));
    await timed("switch and back after recovery", switchAndBack);
    await sleep(SAMPLE_SEC * 2000);
    await stop();
  }, 24 * 3_600_000);
});
