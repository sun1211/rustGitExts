/**
 * Counting git processes (docs/plan/04-performance R0-03). Subcommand NAMES and counts only: never
 * an argv value, a path or an output byte (plan rule R4, CLAUDE.md rule 7).
 *
 * Two ways in, both counting what actually ran:
 *  - `CountingGitRunner` wraps a `GitRunner`, for scenarios that build services by hand
 *    (`createHostServices({ runnerOverride })`);
 *  - `countCommandLines` reads the "GitExt" output channel, where the host's command log writes one
 *    line per finished process. A scenario that runs the real `ExtensionHost` uses this, because the
 *    host builds its own services and the log sits right above the real runner.
 */
import type { GitProcess, GitRunner, GitRunRequest } from "@gitext/core/interfaces";

/** A git subcommand is lowercase words joined by dashes; anything else (a path, a URL) is not one. */
const SUBCOMMAND = /^[a-z][a-z0-9-]*$/;
/** Global options whose value is the NEXT token (skipped unseen). */
const OPTIONS_WITH_VALUE: ReadonlySet<string> = new Set(["-c", "-C", "--git-dir", "--work-tree", "--namespace", "--exec-path"]);

export function subcommandOf(argv: readonly string[]): string {
  for (let index = 0; index < argv.length; index += 1) {
    const token = argv[index] ?? "";
    if (OPTIONS_WITH_VALUE.has(token)) {
      index += 1;
      continue;
    }
    if (token.startsWith("-")) {
      continue;
    }
    return SUBCOMMAND.test(token) ? token : "?";
  }
  return "?";
}

export class CountingGitRunner implements GitRunner {
  readonly info: GitRunner["info"];
  private readonly inner: GitRunner;
  private readonly counts = new Map<string, number>();

  constructor(inner: GitRunner) {
    this.inner = inner;
    this.info = inner.info;
  }

  run(request: GitRunRequest, signal?: AbortSignal): GitProcess {
    const sub = subcommandOf(request.argv);
    this.counts.set(sub, (this.counts.get(sub) ?? 0) + 1);
    return this.inner.run(request, signal);
  }

  /** Processes started since the last `take()` (or the start), by subcommand. */
  take(): Record<string, number> {
    const snapshot = Object.fromEntries(this.counts);
    this.counts.clear();
    return snapshot;
  }
}

/** `> git status --porcelain=v2 -z  [/path]  exit 0 (12 ms)` → `status`. Anything else (a header line) is not a process. */
export function countCommandLines(lines: readonly string[]): Record<string, number> {
  const counts: Record<string, number> = {};
  for (const line of lines) {
    if (!line.startsWith("> git ")) {
      continue;
    }
    // Only the tokens before the working directory (`  [`) are the command line
    const command = line.slice("> git ".length).split("  [")[0] ?? "";
    const sub = subcommandOf(command.split(" "));
    counts[sub] = (counts[sub] ?? 0) + 1;
  }
  return counts;
}

export function totalOf(counts: Readonly<Record<string, number>>): number {
  return Object.values(counts).reduce((sum, value) => sum + value, 0);
}
