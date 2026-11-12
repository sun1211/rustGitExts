/**
 * Host performance scenarios (docs/plan/04-performance R0-03): the real `ExtensionHost`, activated against
 * the `vscode` stand-in of the unit tests, over real repositories. They count what the extension does:
 * git processes (from the "GitExt" output channel, where the host's command log writes one line per
 * process), `openRepository` calls into VS Code's Git, timer ticks and recursive `fs.watch` handles.
 *
 * Not collected by `pnpm check` (the file ends in `.perf.ts`; `vitest.perf.config.ts` is the way in):
 *
 *   pnpm --filter @gitext/vscode perf -- --repo <perf-20k> --multi <multi-30> [--scenario <id|all>] [--json <file>]
 *
 * Without `--repo` / `--multi` the scenarios build a small fixture themselves.
 */
import { cpSync, existsSync, mkdtempSync, readdirSync, writeFileSync } from "node:fs";
import { createRequire, syncBuiltinESMExports } from "node:module";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { createRemoteServices, subscribeToEvents } from "@gitext/protocol";
import { afterAll, afterEach, beforeEach, describe, it } from "vitest";
import type { ExtensionContext } from "vscode";
import { activate, deactivate } from "../../src/extension.js";
import { createPostMessageTransport } from "../../src/shared/post-message-transport.js";
import { DEFAULT_REVISION_FILTER, HOST_EVENTS, type RepoChangedPayload, type VsCodeServices } from "../../src/shared/service-contract.js";
import { createFixture, type Fixture } from "../support/fixture-repo.js";
import { createFakeGitApi, fake, resetVscodeFake, Uri, type FakePanel } from "../support/vscode-fake.js";
import { countCommandLines, totalOf } from "./counting-runner.js";

const SCENARIOS = ["save-panel-closed", "save-panel-hidden", "discover-multi", "idle"] as const;
type ScenarioId = (typeof SCENARIOS)[number];

const selected = new Set((process.env["GITEXT_PERF_SCENARIO"] ?? "all").split(",").map((id) => id.trim()));
const isSelected = (id: ScenarioId): boolean => selected.has("all") || selected.has(id);
const SOURCE_REPO = process.env["GITEXT_PERF_REPO"];
const SOURCE_MULTI = process.env["GITEXT_PERF_MULTI"];
const JSON_OUT = process.env["GITEXT_PERF_JSON"];

const sleep = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

/** Every scenario's numbers, printed as one table each when the file finishes (and written to `--json`). */
const results: Record<string, Record<string, number | string | Record<string, number>>> = {};

function record(scenario: ScenarioId, metrics: Record<string, number | string | Record<string, number>>): void {
  results[scenario] = metrics;
}

afterAll(() => {
  for (const [scenario, metrics] of Object.entries(results)) {
    const lines = [`\n## vscode host · ${scenario}`, "", "| metric | value |", "|---|---:|"];
    for (const [key, value] of Object.entries(metrics)) {
      lines.push(`| ${key} | ${typeof value === "object" ? JSON.stringify(value) : value} |`);
    }
    process.stdout.write(`${lines.join("\n")}\n`);
  }
  if (JSON_OUT !== undefined) {
    writeFileSync(JSON_OUT, `${JSON.stringify(results, undefined, 2)}\n`);
  }
});

let fixture: Fixture | undefined;
/** Where the single-repository scenarios write: a copy of `--repo`, or the generated fixture. */
let workingDir: string;

function makeContext(root: string): ExtensionContext {
  const memento = new Map<string, unknown>();
  const secrets = new Map<string, string>();
  return {
    subscriptions: [],
    extensionUri: Uri.file("/ext"),
    globalStorageUri: Uri.file(join(root, "global-storage")),
    workspaceState: { get: (key: string) => memento.get(key), update: async (key: string, value: unknown) => void memento.set(key, value) },
    secrets: { get: async (key: string) => secrets.get(key), store: async (key: string, value: string) => void secrets.set(key, value), delete: async (key: string) => void secrets.delete(key) },
  } as unknown as ExtensionContext;
}

async function until(read: () => boolean, what: string, timeoutMs = 60_000): Promise<void> {
  const deadline = Date.now() + timeoutMs;
  while (!read()) {
    if (Date.now() > deadline) {
      throw new Error(`Timed out waiting for ${what}`);
    }
    await sleep(20);
  }
}

/** Plays the webview: the same transport and client the real bundle builds, refetching like `BrowsePanel` does. */
function connectWebview(panel: FakePanel): { requests: () => number } {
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
  const services = createRemoteServices<VsCodeServices>(transport);
  let requests = 0;
  subscribeToEvents(transport, (name, payload) => {
    if (name !== HOST_EVENTS.repoChanged) {
      return;
    }
    // What the grid does on every change (`useRepoChangeCounter`): the working changes always, the history when it moved
    requests += 1;
    void services.getWorkingChanges().catch(() => undefined);
    if ((payload as RepoChangedPayload).historyChanged) {
      requests += 1;
      void services.getRevisions({ ...DEFAULT_REVISION_FILTER, maxCount: 100 }).catch(() => undefined);
    }
  });
  return { requests: () => requests };
}

/** Starts the real extension on `workingDir` and waits until it has found the repository. */
async function startHost(folders: readonly string[]): Promise<void> {
  fake.state.workspaceFolders = folders.map((folder) => ({ uri: Uri.file(folder), name: basename(folder) }));
  // GitExt's own storage goes to a temp folder, never into the repository under measurement
  await activate(makeContext(mkdtempSync(join(tmpdir(), "gitext-vscode-storage-"))));
  await until(() => fake.state.contexts.get("gitext.hasRepo") === true, "the repository to be found");
  // Initial state, status and the watcher's first poll
  await sleep(1500);
}

/** Git processes started since `mark` (an index into the output lines). */
function processesSince(mark: number): Record<string, number> {
  return countCommandLines(fake.state.outputLines.slice(mark));
}

async function saveTenTimes(): Promise<void> {
  for (let index = 1; index <= 10; index += 1) {
    writeFileSync(join(workingDir, "f.txt"), `save ${index}\n`);
    // A repository inside a workspace folder is watched by VS Code's own watcher (R5-06), which the fake plays by hand:
    // it reports the save, as the real one would. Outside a workspace folder the native watcher sees the write itself
    fake.state.fileWatchers.find((watcher) => watcher.pattern.base === workingDir)?.fireChange(Uri.file(join(workingDir, "f.txt")));
    await sleep(1000);
  }
  // The watcher's quiet period and the debounced status refresh
  await sleep(1500);
}

beforeEach(() => {
  resetVscodeFake();
  if (SOURCE_REPO === undefined) {
    fixture = createFixture();
    workingDir = fixture.dir;
  } else {
    const parent = mkdtempSync(join(tmpdir(), "gitext-vscode-perf-"));
    workingDir = join(parent, basename(SOURCE_REPO));
    cpSync(SOURCE_REPO, workingDir, { recursive: true });
  }
});

afterEach(() => {
  deactivate();
  fixture?.cleanup();
  fixture = undefined;
});

describe("vscode host performance scenarios", () => {
  it.skipIf(!isSelected("save-panel-closed"))(
    "save-panel-closed: write a tracked file ten times with no Browse panel open",
    async () => {
      await startHost([workingDir]);
      const mark = fake.state.outputLines.length;
      await saveTenTimes();
      const processes = processesSince(mark);
      record("save-panel-closed", { saves: 10, "git.total": totalOf(processes), "git.perSave": totalOf(processes) / 10, "git.byCommand": processes });
    },
    300_000,
  );

  it.skipIf(!isSelected("save-panel-hidden"))(
    "save-panel-hidden: the same, with a Browse panel open in a background tab",
    async () => {
      await startHost([workingDir]);
      await fake.state.commands.get("gitext.browseRepository")?.();
      const panel = fake.state.panels[0];
      if (panel === undefined) {
        throw new Error("The Browse panel did not open");
      }
      const webview = connectWebview(panel);
      // The tab goes to the background: `retainContextWhenHidden` keeps its page alive
      panel.setVisible(false);
      await sleep(500);
      const mark = fake.state.outputLines.length;
      const requestsBefore = webview.requests();
      await saveTenTimes();
      const processes = processesSince(mark);
      record("save-panel-hidden", {
        saves: 10,
        "git.total": totalOf(processes),
        "git.perSave": totalOf(processes) / 10,
        "git.byCommand": processes,
        // What the page asked the host for while nobody could see it (zero once hidden panels hold events back)
        "webview.requestsWhileHidden": webview.requests() - requestsBefore,
      });
    },
    300_000,
  );

  it.skipIf(!isSelected("discover-multi"))(
    "discover-multi: discover a folder of repositories and count what is opened in Source Control",
    async () => {
      const multi = SOURCE_MULTI ?? makeSmallMulti();
      // Only folders that are repositories (the fixture folder itself must stay untouched: GitExt's own storage goes to a temp folder)
      const count = readdirSync(multi, { withFileTypes: true }).filter((entry) => entry.isDirectory() && existsSync(join(multi, entry.name, ".git"))).length;
      const storageRoot = mkdtempSync(join(tmpdir(), "gitext-vscode-storage-"));
      // A real Source Control starts empty here: only what GitExt opens shows up in `openedPaths`
      const defaultApi = createFakeGitApi();
      fake.state.gitApi = defaultApi;
      fake.state.workspaceFolders = [{ uri: Uri.file(multi), name: basename(multi) }];
      await activate(makeContext(storageRoot));
      await until(() => fake.state.contexts.get("gitext.repoCount") === count, `${count} repositories`);
      await sleep(1500);
      const defaultCalls = defaultApi.openedPaths.length;
      deactivate();

      // Same folder with the setting switched on: the cap and the "no repeats" rule apply
      resetVscodeFake();
      const enabledApi = createFakeGitApi();
      fake.state.gitApi = enabledApi;
      fake.state.config["gitext.showAllRepositoriesInSourceControl"] = true;
      fake.state.workspaceFolders = [{ uri: Uri.file(multi), name: basename(multi) }];
      await activate(makeContext(storageRoot));
      await until(() => fake.state.contexts.get("gitext.repoCount") === count, `${count} repositories`);
      await sleep(1500);
      record("discover-multi", { repositories: count, "openRepository.calls.default": defaultCalls, "openRepository.calls.settingOn": enabledApi.openedPaths.length });
    },
    300_000,
  );

  it.skipIf(!isSelected("idle"))(
    "idle: open one repository and do nothing for 60 seconds",
    async () => {
      // Installed before the host starts: the watcher opens its handles and timer during activation
      const stats = countTimersAndWatchers();
      await startHost([workingDir]);
      const ticksAtStart = stats.peek().intervalTicks;
      const mark = fake.state.outputLines.length;
      await sleep(60_000);
      const processes = processesSince(mark);
      const observed = stats.stop();
      record("idle", {
        seconds: 60,
        "timer.intervalTicks": observed.intervalTicks - ticksAtStart,
        "timer.intervalsStarted": observed.intervalsStarted,
        "fs.watch.recursiveOpened": observed.recursiveWatches,
        "fs.watch.recursiveWorkingTree": observed.recursiveWorkingTreeWatches,
        "git.total": totalOf(processes),
      });
    },
    300_000,
  );
});

interface Observed {
  readonly intervalTicks: number;
  readonly intervalsStarted: number;
  readonly recursiveWatches: number;
  /** Recursive watches outside the git dir: the working tree itself. */
  readonly recursiveWorkingTreeWatches: number;
}

/** A folder of three tiny repositories, for runs without `--multi`. */
function makeSmallMulti(): string {
  const parent = mkdtempSync(join(tmpdir(), "gitext-vscode-multi-"));
  for (const name of ["one", "two", "three"]) {
    const made = createFixture();
    cpSync(made.dir, join(parent, name), { recursive: true });
    made.cleanup();
  }
  return parent;
}

/**
 * Counts interval ticks and recursive `fs.watch` handles opened while it runs. `fs.watch` is replaced on
 * the CommonJS module object and `syncBuiltinESMExports` makes the ESM named import see the replacement.
 */
function countTimersAndWatchers(): { peek(): Observed; stop(): Observed } {
  const require = createRequire(import.meta.url);
  const fs = require("node:fs") as { watch: (...args: unknown[]) => unknown };
  const originalWatch = fs.watch;
  const originalSetInterval = globalThis.setInterval;
  let recursiveWatches = 0;
  let recursiveWorkingTreeWatches = 0;
  let intervalTicks = 0;
  let intervalsStarted = 0;
  fs.watch = (...args: unknown[]): unknown => {
    const options = args[1];
    if (typeof options === "object" && options !== null && (options as { recursive?: boolean }).recursive === true) {
      recursiveWatches += 1;
      // Inside the git dir it is the small `refs/` tree; anywhere else it is the whole working tree (what R5-06 hands to VS Code)
      if (!String(args[0]).replaceAll("\\", "/").includes("/.git")) {
        recursiveWorkingTreeWatches += 1;
      }
    }
    return originalWatch(...args);
  };
  syncBuiltinESMExports();
  globalThis.setInterval = ((handler: unknown, delay?: number, ...rest: unknown[]) => {
    if (typeof handler !== "function") {
      return originalSetInterval(handler as never, delay, ...rest);
    }
    intervalsStarted += 1;
    return originalSetInterval(
      (...args: unknown[]) => {
        intervalTicks += 1;
        (handler as (...values: unknown[]) => void)(...args);
      },
      delay,
      ...rest,
    );
  }) as typeof setInterval;
  return {
    peek: () => ({ intervalTicks, intervalsStarted, recursiveWatches, recursiveWorkingTreeWatches }),
    stop: () => {
      fs.watch = originalWatch;
      syncBuiltinESMExports();
      globalThis.setInterval = originalSetInterval;
      return { intervalTicks, intervalsStarted, recursiveWatches, recursiveWorkingTreeWatches };
    },
  };
}
