/**
 * `NodeGitRunner`: spawns `git` via `child_process.spawn`, never with a shell (convention §11.3).
 * Original: `Executable`/`ExecutableExtensions`. Shared by desktop main and the agent (ADR 0015).
 */
import { spawn, type ChildProcess } from "node:child_process";
import { delimiter } from "node:path";
import type { GitProcess, GitProcessExit, GitRunner, GitRunnerInfo, GitRunRequest } from "@gitext/core/interfaces";
import { startAskpassSession, type AskpassSession } from "./askpass-bridge.js";

function nodeStreamToAsyncIterable(stream: NodeJS.ReadableStream): AsyncIterable<Uint8Array> {
  return {
    async *[Symbol.asyncIterator]() {
      for await (const chunk of stream) {
        yield chunk instanceof Uint8Array ? chunk : new Uint8Array(Buffer.from(chunk as string));
      }
    },
  };
}

export interface NodeGitRunnerOptions {
  /** Absolute path to the `git` executable, from `discoverGit()`. */
  readonly gitPath: string;
  readonly platform: GitRunnerInfo["platform"];
  readonly gitVersion: string;
  /** Folders placed at the front of the child's `PATH` (see `DiscoveredGit.pathPrepend`). */
  readonly pathPrepend?: readonly string[] | undefined;
}

interface SpawnResult {
  readonly child: ChildProcess;
  readonly session: AskpassSession | undefined;
}

/**
 * `env` with `folders` in front of its PATH. The variable is found case-insensitively: on Windows the
 * inherited name is usually `Path`, and adding a second `PATH` key would leave git with whichever the OS picks.
 */
function withPathPrepended(env: Record<string, string | undefined>, folders: readonly string[]): Record<string, string | undefined> {
  const key = Object.keys(env).find((name) => name.toUpperCase() === "PATH") ?? "PATH";
  const current = env[key];
  return { ...env, [key]: [...folders, ...(current === undefined || current.length === 0 ? [] : [current])].join(delimiter) };
}

export class NodeGitRunner implements GitRunner {
  readonly info: GitRunnerInfo;
  private readonly gitPath: string;
  private readonly pathPrepend: readonly string[];

  constructor(options: NodeGitRunnerOptions) {
    this.gitPath = options.gitPath;
    this.pathPrepend = options.pathPrepend ?? [];
    this.info = { gitVersion: options.gitVersion, platform: options.platform };
  }

  run(request: GitRunRequest, signal?: AbortSignal): GitProcess {
    // LC_ALL=C / LANGUAGE= (convention §11.2): reads must never be localized, so parsers can rely
    // on fixed English/porcelain output. GIT_TERMINAL_PROMPT=0: never block on an interactive
    // terminal prompt core can't answer — GIT_ASKPASS (below, only when the caller passed
    // `interactive.onCredentialPrompt`) is the actual credential flow.
    const unpreparedEnv = {
      ...process.env,
      ...request.env,
      LC_ALL: "C",
      LANGUAGE: "",
      GIT_TERMINAL_PROMPT: "0",
      // No terminal exists to run an editor in: `true` accepts git's default message for merge,
      // revert, cherry-pick --edit and reword prompts instead of hanging on `vi`. A caller that
      // really wants an editor passes its own GIT_EDITOR via `request.env`... which is listed
      // *before* this line only for keys the caller may legitimately override, so re-apply it.
      GIT_EDITOR: request.env?.["GIT_EDITOR"] ?? "true",
    };
    // Only when git was resolved past a launcher that adds these folders itself (Windows, opt-in): otherwise untouched
    const baseEnv = this.pathPrepend.length === 0 ? unpreparedEnv : withPathPrepended(unpreparedEnv, this.pathPrepend);

    let spawnedChild: ChildProcess | undefined;

    // The askpass server needs an async setup (spawning a listener) before the child can start
    // with the right env, so the actual spawn happens inside this promise; stdout/stderr/exit
    // below all await it first while keeping `run()`'s own signature synchronous.
    const ready: Promise<SpawnResult> = (async () => {
      const session = request.interactive?.onCredentialPrompt !== undefined ? await startAskpassSession(request.interactive) : undefined;
      const env = session === undefined ? baseEnv : { ...baseEnv, ...session.env };
      const child = spawn(this.gitPath, [...request.argv], { cwd: request.cwd, env, signal });
      spawnedChild = child;
      if (request.stdin !== undefined) {
        child.stdin?.end(Buffer.from(request.stdin));
      } else {
        child.stdin?.end();
      }
      return { child, session };
    })();

    async function* streamOf(pick: (child: ChildProcess) => NodeJS.ReadableStream | null): AsyncIterable<Uint8Array> {
      const { child } = await ready;
      const stream = pick(child);
      if (stream === null) {
        return;
      }
      yield* nodeStreamToAsyncIterable(stream);
    }

    const exit: Promise<GitProcessExit> = ready.then(
      ({ child, session }) =>
        new Promise((resolve) => {
          child.on("close", (code) => {
            session?.close();
            resolve({ code: code ?? -1 });
          });
          child.on("error", () => {
            session?.close();
            resolve({ code: -1 });
          });
        }),
    );

    return {
      stdout: { [Symbol.asyncIterator]: () => streamOf((child) => child.stdout)[Symbol.asyncIterator]() },
      stderr: { [Symbol.asyncIterator]: () => streamOf((child) => child.stderr)[Symbol.asyncIterator]() },
      exit,
      // Kills the whole process tree isn't available portably without extra deps; killing the
      // immediate child covers the common case. A future NODE task can add tree-kill if profiling
      // shows orphaned grandchildren (e.g. a credential-helper subprocess) are a real problem.
      kill: () => spawnedChild?.kill(),
    };
  }
}
