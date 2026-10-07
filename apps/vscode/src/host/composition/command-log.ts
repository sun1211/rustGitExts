// Ported from apps/desktop/src/main/command-log.ts @ 91672f7; keep behaviour in step.
// Difference: finished entries are also written to a `LineSink` (the "GitExt" output channel) instead of
// only being kept for a log window, because VS Code's OutputChannel is the command log here (V1-08).
/**
 * The Git command log: every git process the extension runs, with its redacted command line, working
 * directory, duration and exit code. It wraps the real `GitRunner`, so it sees exactly what executed.
 * Credentials never appear: argv goes through core's `redactArgv`, and output (which echoes remote
 * URLs) through `redactUrlsInText` (CLAUDE.md rule 7). Repository content is never written: only the
 * command line and the exit code are logged, never stdout.
 */
import type { GitProcess, GitRunner, GitRunRequest } from "@gitext/core/interfaces";
import { redactArgv, redactUrlsInText } from "@gitext/core/log";

/** Where log lines go (an `OutputChannel` in production, an array in tests). */
export interface LineSink {
  appendLine(line: string): void;
}

export interface CommandLogEntry {
  readonly id: number;
  readonly startedAt: number;
  readonly durationMs: number | undefined;
  readonly command: string;
  readonly workingDir: string;
  readonly exitCode: number | undefined;
  /** First stderr line of a failed command, redacted: enough to explain the failure without leaking content. */
  readonly errorSummary: string | undefined;
}

const MAX_ENTRIES = 500;

export class CommandLog {
  private readonly entries: CommandLogEntry[] = [];
  private readonly sink: LineSink | undefined;
  private nextId = 1;

  constructor(sink?: LineSink) {
    this.sink = sink;
  }

  start(request: GitRunRequest): number {
    const id = this.nextId++;
    this.entries.push({
      id,
      startedAt: Date.now(),
      durationMs: undefined,
      command: ["git", ...redactArgv(request.argv).map(quoteIfNeeded)].join(" "),
      workingDir: request.cwd,
      exitCode: undefined,
      errorSummary: undefined,
    });
    // Bounded: a long session must not grow the log without limit
    if (this.entries.length > MAX_ENTRIES) {
      this.entries.shift();
    }
    return id;
  }

  finish(id: number, exitCode: number, stderr: string): void {
    const index = this.entries.findIndex((entry) => entry.id === id);
    const entry = this.entries[index];
    if (index === -1 || entry === undefined) {
      return;
    }
    const firstLine = redactUrlsInText(stderr)
      .split("\n")
      .find((line) => line.trim().length > 0);
    const errorSummary = exitCode === 0 ? undefined : firstLine?.trim();
    const finished = { ...entry, durationMs: Date.now() - entry.startedAt, exitCode, errorSummary };
    this.entries[index] = finished;
    const failure = errorSummary === undefined ? "" : ` — ${errorSummary}`;
    this.sink?.appendLine(
      `> ${finished.command}  [${finished.workingDir}]  exit ${exitCode} (${finished.durationMs} ms)${failure}`,
    );
  }

  list(afterId = 0): readonly CommandLogEntry[] {
    return this.entries.filter((entry) => entry.id > afterId);
  }

  clear(): void {
    this.entries.length = 0;
  }
}

/** Quotes a token containing whitespace so the logged line can be pasted into a shell. */
function quoteIfNeeded(token: string): string {
  if (/[\s"'\\]/.test(token) || token.length === 0) {
    return `"${token.replaceAll('"', '\\"')}"`;
  }
  return token;
}

/** Wraps a runner so every process is recorded in `log`; behaviour is otherwise untouched. */
export class LoggingGitRunner implements GitRunner {
  readonly info: GitRunner["info"];
  private readonly inner: GitRunner;
  private readonly log: CommandLog;

  constructor(inner: GitRunner, log: CommandLog) {
    this.inner = inner;
    this.log = log;
    this.info = inner.info;
  }

  run(request: GitRunRequest, signal?: AbortSignal): GitProcess {
    const id = this.log.start(request);
    const process = this.inner.run(request, signal);
    const decoder = new TextDecoder();
    let stderr = "";
    // Only stderr is copied: it explains a failure. stdout (repository content) is never read here.
    const teeStderr: AsyncIterable<Uint8Array> = {
      async *[Symbol.asyncIterator]() {
        for await (const chunk of process.stderr) {
          stderr += decoder.decode(chunk, { stream: true });
          yield chunk;
        }
      },
    };
    const exit = process.exit.then((result) => {
      this.log.finish(id, result.code, stderr);
      return result;
    });
    return { stdout: process.stdout, stderr: teeStderr, exit, kill: () => process.kill() };
  }
}
