/**
 * Keeps git's commit-graph file (`objects/info/commit-graph`) present and fresh for an open
 * repository, in the background. History is read with `git log --topo-order`, which without that
 * file must load and sort every commit before printing the first one: ~0.8 s per page on a
 * 70k-commit repository versus ~0.05 s with it. Many clones never get the file (it is written by
 * `git gc`/`git maintenance`, which may never have run), so the app writes it. Shared by every host
 * that reads history (desktop main, the VS Code extension host); they pass their file system in.
 */
import { commands } from "../git/commands/index.js";
import type { FileSystem } from "../interfaces/platform.js";
import type { RepositorySession } from "./workspace-service.js";
import { isHistoryAffecting } from "./repo-changed-bus.js";

/** At open, a graph this old is assumed to be missing commits (some may have landed while the app was closed). */
const MAX_AGE_MS = 24 * 60 * 60 * 1000;
/** After a history change, the graph is brought up to date at most this often. */
const RECHECK_MS = 60 * 60 * 1000;
/** Wait for the first page of history, but not longer than this, before the first commit-graph check. */
const FIRST_PAGE_WAIT_MS = 5000;
/** A pause after the first page has been served, so the page's own work is over before another walk of the history starts. */
const AFTER_FIRST_PAGE_PAUSE_MS = 2000;
/** History events are debounced this long before the graph is considered again (a fetch raises a burst of them). */
const AFTER_EVENT_DEBOUNCE_MS = 10_000;

/** One write per repository at a time (reopening a tab must not start a second one). */
const inFlight = new Set<string>();

/**
 * What is known about one repository's graph in this session, in memory. `generation` counts history-affecting
 * events; a write remembers the generation it covered, so "history changed since the last write" is a comparison.
 */
interface GraphState {
  generation: number;
  writtenGeneration: number;
  /** When the graph was last written, or last judged current. `undefined` until the first check of the session. */
  checkedAt: number | undefined;
}

/**
 * Most repositories whose state is remembered. A session that opens thousands of repositories one after another (a scan, a
 * folder of clones) must not keep an entry for each forever; the oldest-used one is forgotten first. A forgotten
 * repository only loses the "checked within the hour" memory: its next open judges the graph by its age, as a new session would.
 */
export const MAX_TRACKED_GRAPH_STATES = 200;

const states = new Map<string, GraphState>();

function stateOf(repoId: string): GraphState {
  let state = states.get(repoId);
  if (state === undefined) {
    state = { generation: 0, writtenGeneration: 0, checkedAt: undefined };
  } else {
    // Used now: move it to the end of the insertion order, which is the eviction order
    states.delete(repoId);
  }
  states.set(repoId, state);
  if (states.size > MAX_TRACKED_GRAPH_STATES) {
    const oldest = states.keys().next().value;
    if (oldest !== undefined) {
      states.delete(oldest);
    }
  }
  return state;
}

/** How many repositories' states are held (tests and diagnostics). */
export function trackedGraphStateCount(): number {
  return states.size;
}

/** Notes that commits or refs may have changed: the next check may bring the graph up to date. */
export function noteHistoryChange(repoId: string): void {
  stateOf(repoId).generation += 1;
}

/**
 * Writes or refreshes the commit-graph when needed. Never throws: it is only an optimization.
 *
 * | Graph                                                          | What it does                               |
 * |----------------------------------------------------------------|--------------------------------------------|
 * | none (no file, no chain)                                       | a full write                               |
 * | exists; history changed since the last write, last check > 1 h ago (at open: the file is older than a day) | a `--split` write: only the new commits |
 * | otherwise                                                      | nothing                                    |
 *
 * A split write costs about the size of the new commits, not the whole history, which is why it can run again
 * after fetches in a session that stays open for weeks (it used to run once, at open, and rewrote the whole file).
 */
export async function ensureCommitGraph(session: RepositorySession, fileSystem: Pick<FileSystem, "stat">, now: () => number = Date.now): Promise<void> {
  if (inFlight.has(session.repoId)) {
    return;
  }
  inFlight.add(session.repoId);
  try {
    // The user switched the feature off (`core.commitGraph=false`): git would ignore the file anyway
    const entries = await session.info.getConfigEntries();
    const setting = [...entries].reverse().find((entry) => entry.key === "core.commitgraph")?.value;
    if (setting === "false") {
      return;
    }
    // Nobody waits for this: its reads queue behind the user's, and at most two run at once (see `GitRepository.background`)
    const repository = session.repository.background();
    // `--git-path` resolves linked worktrees and `GIT_OBJECT_DIRECTORY`; it may answer relative to the working dir
    const located = await repository.execute(commands.revParse(["--git-path", "objects/info/commit-graph"]));
    if (located.kind !== "succeeded") {
      return;
    }
    const path = resolveFrom(session.workingDir, located.stdout.trim());
    const info = await fileSystem.stat(path).catch(() => undefined);
    // A split graph (`commit-graphs/commit-graph-chain`, from `git maintenance` or our own split write) counts as present too
    const chain = info === undefined ? await fileSystem.stat(`${parentOf(path)}/commit-graphs/commit-graph-chain`).catch(() => undefined) : undefined;
    const existing = info ?? chain;
    const state = stateOf(session.repoId);
    const current = now();
    if (existing === undefined) {
      await repository.execute(commands.writeCommitGraph());
      state.writtenGeneration = state.generation;
      state.checkedAt = current;
      return;
    }
    const isFirstCheck = state.checkedAt === undefined;
    const isStale = isFirstCheck ? current - existing.mtimeMs >= MAX_AGE_MS : state.generation > state.writtenGeneration && current - (state.checkedAt ?? 0) >= RECHECK_MS;
    if (!isStale) {
      state.checkedAt ??= current;
      return;
    }
    await repository.execute(commands.writeCommitGraph({ split: true }));
    state.writtenGeneration = state.generation;
    state.checkedAt = current;
  } catch {
    // Optimization only: a failure (read-only repository, old git) leaves everything working as before
  } finally {
    inFlight.delete(session.repoId);
  }
}

export interface CommitGraphSchedule {
  /** Stops the pending timers and the event subscription. */
  readonly dispose: () => void;
}

/**
 * Runs `ensureCommitGraph` for an open session at the right moments:
 *
 * - **At open**, after the first page of history was served (or 5 s, whichever is first) and a 2 s pause. The first
 *   page and a full write both walk every commit when there is no graph yet; one after the other the page wins
 *   (they used to start together and compete for CPU and disk).
 * - **After history changes** (a fetch, a pull, a commit), debounced by 10 s. The 1-hour rule in `ensureCommitGraph`
 *   keeps this cheap.
 */
export function scheduleCommitGraph(session: RepositorySession, fileSystem: Pick<FileSystem, "stat">, now: () => number = Date.now): CommitGraphSchedule {
  let disposed = false;
  let eventTimer: ReturnType<typeof setTimeout> | undefined;
  let openTimer: ReturnType<typeof setTimeout> | undefined;
  const run = (): void => {
    if (!disposed) {
      void ensureCommitGraph(session, fileSystem, now);
    }
  };

  const firstPageOrTimeout = new Promise<void>((resolve) => {
    const timeout = setTimeout(resolve, FIRST_PAGE_WAIT_MS);
    void session.revisions.firstPageServed().then(() => {
      clearTimeout(timeout);
      resolve();
    });
  });
  void firstPageOrTimeout.then(() => {
    if (!disposed) {
      openTimer = setTimeout(run, AFTER_FIRST_PAGE_PAUSE_MS);
    }
  });

  const stopListening = session.bus.onChanged((event) => {
    if (!isHistoryAffecting(event.reason)) {
      return;
    }
    noteHistoryChange(session.repoId);
    clearTimeout(eventTimer);
    eventTimer = setTimeout(run, AFTER_EVENT_DEBOUNCE_MS);
  });

  return {
    dispose: () => {
      disposed = true;
      clearTimeout(eventTimer);
      clearTimeout(openTimer);
      stopListening();
    },
  };
}

/** `path` as git printed it, made absolute against `base` when it is relative (POSIX or Windows forms). */
function resolveFrom(base: string, path: string): string {
  const isAbsolute = path.startsWith("/") || path.startsWith("\\\\") || /^[A-Za-z]:[\\/]/.test(path);
  return isAbsolute ? path : `${base}/${path}`;
}

/** The folder holding `path` (either separator). */
function parentOf(path: string): string {
  const cut = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return cut <= 0 ? path : path.slice(0, cut);
}
