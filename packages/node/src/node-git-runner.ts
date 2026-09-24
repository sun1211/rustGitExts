/**
 * `NodeGitRunner`: spawns `git` via `child_process.spawn`, never with a shell (convention §11.3).
 * Original: `Executable`/`ExecutableExtensions`. Shared by desktop main and the agent (ADR 0015).
 */
import { spawn } from "node:child_process";
import type { GitProcess, GitProcessExit, GitRunner, GitRunnerInfo, GitRunRequest } from "@gitext/core/interfaces";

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
}

export class NodeGitRunner implements GitRunner {
  readonly info: GitRunnerInfo;
  private readonly gitPath: string;

  constructor(options: NodeGitRunnerOptions) {
    this.gitPath = options.gitPath;
    this.info = { gitVersion: options.gitVersion, platform: options.platform };
  }

  run(request: GitRunRequest, signal?: AbortSignal): GitProcess {
    // LC_ALL=C / LANGUAGE= (convention §11.2): reads must never be localized, so parsers can rely
    // on fixed English/porcelain output. GIT_TERMINAL_PROMPT=0: never block on an interactive
    // terminal prompt core can't answer; credential flow goes through the askpass bridge instead.
    const env = {
      ...process.env,
      ...request.env,
      LC_ALL: "C",
      LANGUAGE: "",
      GIT_TERMINAL_PROMPT: "0",
    };

    const child = spawn(this.gitPath, [...request.argv], { cwd: request.cwd, env, signal });

    if (request.stdin !== undefined) {
      child.stdin?.end(Buffer.from(request.stdin));
    } else {
      child.stdin?.end();
    }

    const exit: Promise<GitProcessExit> = new Promise((resolve) => {
      child.on("close", (code) => resolve({ code: code ?? -1 }));
      child.on("error", () => resolve({ code: -1 }));
    });

    return {
      stdout: nodeStreamToAsyncIterable(child.stdout),
      stderr: nodeStreamToAsyncIterable(child.stderr),
      exit,
      // Kills the whole process tree isn't available portably without extra deps; killing the
      // immediate child covers the common case. A future NODE task can add tree-kill if profiling
      // shows orphaned grandchildren (e.g. a credential-helper subprocess) are a real problem.
      kill: () => child.kill(),
    };
  }
}
