/**
 * `AskpassSafeGitRunner` (V1-03, risk R1): wraps a `GitRunner` so credential prompts work in VS Code
 * even when no `node` is on PATH. `@gitext/node`'s own askpass helper starts with `#!/usr/bin/env node`;
 * a VS Code user may not have Node installed. This wrapper replaces it with a helper that runs VS Code's
 * own Node (`process.execPath` with `ELECTRON_RUN_AS_NODE=1`, what the built-in git extension does) and
 * hands the inner runner a `GIT_ASKPASS` through `request.env`, with `interactive` removed so the inner
 * runner starts no askpass server of its own. `@gitext/node` is not modified (isolation rule I6).
 */
import { chmodSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer, type Server, type Socket } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { GitProcess, GitRunner, GitRunRequest, InteractiveHooks } from "@gitext/core/interfaces";

/** The Node script git runs as `GIT_ASKPASS`: asks the local server for the answer and prints it. */
export const ASKPASS_HELPER_SOURCE = `"use strict";
const net = require("node:net");
const prompt = process.argv[2] || "";
const port = Number(process.env.GITEXT_ASKPASS_PORT || "0");
const socket = net.connect(port, "127.0.0.1", () => {
  // Half-close after writing: the server knows the whole prompt arrived but can still answer
  socket.end(prompt + "\\n");
});
let data = "";
socket.on("data", (chunk) => { data += chunk.toString("utf8"); });
socket.on("close", () => {
  // No data means the user cancelled: a non-zero exit makes git report a normal auth failure
  if (data.length === 0) { process.exit(1); }
  process.stdout.write(data.endsWith("\\n") ? data.slice(0, -1) : data);
  process.exit(0);
});
socket.on("error", () => process.exit(1));
`;

export interface AskpassSession {
  readonly env: Readonly<Record<string, string>>;
  close(): void;
}

export interface AskpassPlatform {
  /** The executable that runs the helper script (VS Code's own Node when run with `ELECTRON_RUN_AS_NODE`). */
  readonly nodePath: string;
  readonly isWindows: boolean;
}

/** The launcher git executes: a shell script (POSIX) or `.cmd` (Windows) that runs the helper with the right Node. */
export function buildLauncherScript(platform: AskpassPlatform, helperPath: string): string {
  if (platform.isWindows) {
    return `@echo off\r\nset ELECTRON_RUN_AS_NODE=1\r\n"${platform.nodePath}" "${helperPath}" %*\r\n`;
  }
  // Single quotes keep spaces in paths intact; embedded quotes are closed and re-opened
  const quote = (value: string): string => `'${value.replaceAll("'", `'\\''`)}'`;
  return `#!/bin/sh\nELECTRON_RUN_AS_NODE=1 exec ${quote(platform.nodePath)} ${quote(helperPath)} "$@"\n`;
}

function handleConnection(socket: Socket, onPrompt: (prompt: string) => Promise<string | undefined>): void {
  let buffer = "";
  socket.on("data", (chunk) => {
    buffer += chunk.toString("utf8");
  });
  socket.on("end", () => {
    void onPrompt(buffer.replace(/\n$/, "")).then((answer) => {
      if (answer === undefined) {
        socket.end();
      } else {
        socket.end(`${answer}\n`);
      }
    });
  });
}

/** Starts a one-shot loopback server and the launcher files for one git invocation. */
export function startAskpass(hooks: InteractiveHooks, platform: AskpassPlatform): Promise<AskpassSession> {
  return new Promise((resolve, reject) => {
    const dir = mkdtempSync(join(tmpdir(), "gitext-askpass-"));
    const helperPath = join(dir, "askpass-helper.cjs");
    writeFileSync(helperPath, ASKPASS_HELPER_SOURCE, "utf8");
    const launcherPath = join(dir, platform.isWindows ? "askpass.cmd" : "askpass.sh");
    writeFileSync(launcherPath, buildLauncherScript(platform, helperPath), "utf8");
    if (!platform.isWindows) {
      chmodSync(launcherPath, 0o755);
    }
    // allowHalfOpen: the helper half-closes after sending the prompt but must still read the answer
    const server: Server = createServer({ allowHalfOpen: true }, (socket) => {
      if (hooks.onCredentialPrompt === undefined) {
        socket.end();
        return;
      }
      handleConnection(socket, hooks.onCredentialPrompt);
    });
    server.on("error", (error) => {
      rmSync(dir, { recursive: true, force: true });
      reject(error);
    });
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      const port = typeof address === "object" && address !== null ? address.port : 0;
      resolve({
        env: {
          GIT_ASKPASS: launcherPath,
          GITEXT_ASKPASS_PORT: String(port),
          // Also asked by git for ssh passphrases; same bridge
          SSH_ASKPASS: launcherPath,
          SSH_ASKPASS_REQUIRE: "force",
        },
        close: () => {
          server.close();
          rmSync(dir, { recursive: true, force: true });
        },
      });
    });
  });
}

export class AskpassSafeGitRunner implements GitRunner {
  readonly info: GitRunner["info"];
  private readonly inner: GitRunner;
  private readonly platform: AskpassPlatform;

  constructor(inner: GitRunner, platform: AskpassPlatform) {
    this.inner = inner;
    this.platform = platform;
    this.info = inner.info;
  }

  run(request: GitRunRequest, signal?: AbortSignal): GitProcess {
    const hooks = request.interactive;
    // No prompt handler: nothing to bridge, skip the server and temp files entirely
    if (hooks?.onCredentialPrompt === undefined) {
      return this.inner.run(request, signal);
    }
    const ready = startAskpass(hooks, this.platform);
    // The inner runner must not start its own askpass server (it would overwrite GIT_ASKPASS)
    const rest: GitRunRequest = { ...request, interactive: undefined };
    let inner: GitProcess | undefined;
    const started = ready.then((session) => {
      inner = this.inner.run({ ...rest, env: { ...rest.env, ...session.env } }, signal);
      void inner.exit.then(() => session.close());
      return inner;
    });
    async function* forward(
      pick: (process: GitProcess) => AsyncIterable<Uint8Array>,
    ): AsyncGenerator<Uint8Array> {
      yield* pick(await started);
    }
    return {
      stdout: { [Symbol.asyncIterator]: () => forward((process) => process.stdout) },
      stderr: { [Symbol.asyncIterator]: () => forward((process) => process.stderr) },
      exit: started.then((process) => process.exit),
      kill: () => inner?.kill(),
    };
  }
}
