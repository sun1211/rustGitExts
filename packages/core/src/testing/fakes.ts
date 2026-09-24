/**
 * In-memory fakes for core's platform interfaces, used by service unit tests (convention §15).
 * Dev-only: this module is never imported outside `test/` (enforced by dependency-cruiser).
 */
import type { Clock, GitProcess, GitProcessExit, GitRunner, GitRunRequest, KeyValueStore } from "../interfaces/index.js";

/** A scripted git process result: fixed stdout/stderr bytes and an exit code. */
export interface FakeGitRunResult {
  readonly stdout: Uint8Array;
  readonly stderr: Uint8Array;
  readonly exitCode: number;
}

function toAsyncIterable(bytes: Uint8Array): AsyncIterable<Uint8Array> {
  return {
    async *[Symbol.asyncIterator]() {
      if (bytes.length > 0) {
        yield bytes;
      }
    },
  };
}

/**
 * A `GitRunner` that replays scripted results instead of spawning a process (Original intent:
 * `FakeGitRunner` mentioned in convention §15, "replaying recorded output").
 */
export class FakeGitRunner implements GitRunner {
  readonly info = { gitVersion: "2.53.0", platform: "linux" as const };
  readonly calls: GitRunRequest[] = [];
  private readonly results: FakeGitRunResult[];
  private nextIndex = 0;

  constructor(results: readonly FakeGitRunResult[] = []) {
    this.results = [...results];
  }

  /** Queues the next result(s) to hand back, in call order. */
  enqueue(...results: readonly FakeGitRunResult[]): void {
    this.results.push(...results);
  }

  run(request: GitRunRequest): GitProcess {
    this.calls.push(request);
    const result = this.results[this.nextIndex] ?? { stdout: new Uint8Array(), stderr: new Uint8Array(), exitCode: 0 };
    this.nextIndex += 1;
    const exit: Promise<GitProcessExit> = Promise.resolve({ code: result.exitCode });
    return {
      stdout: toAsyncIterable(result.stdout),
      stderr: toAsyncIterable(result.stderr),
      exit,
      kill: () => undefined,
    };
  }
}

/** An in-memory `KeyValueStore` for settings/history tests. */
export class FakeKeyValueStore implements KeyValueStore {
  private readonly data = new Map<string, string>();
  get(key: string): string | undefined {
    return this.data.get(key);
  }
  set(key: string, value: string): void {
    this.data.set(key, value);
  }
  delete(key: string): void {
    this.data.delete(key);
  }
}

/** A `Clock` with a settable, monotonically-advanceable time, for deterministic service tests. */
export class FakeClock implements Clock {
  private currentMs: number;
  constructor(startMs = 0) {
    this.currentMs = startMs;
  }
  now(): number {
    return this.currentMs;
  }
  advance(ms: number): void {
    this.currentMs += ms;
  }
}
