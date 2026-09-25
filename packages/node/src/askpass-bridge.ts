/**
 * The askpass bridge (convention §7.6): answers `GIT_ASKPASS` prompts raised by a running `git`
 * process by relaying them to `InteractiveHooks.onCredentialPrompt` and writing the answer back.
 *
 * Git invokes `$GIT_ASKPASS "<prompt text>"` as a separate child process (once per prompt — e.g.
 * once for a username, again for a password) and reads its stdout as the answer. This bridge:
 * 1. Starts a one-shot local TCP server on 127.0.0.1 for the lifetime of the git command.
 * 2. Writes a tiny Node helper script that, when git spawns it as `GIT_ASKPASS`, connects to that
 *    server, sends the prompt text, and prints back whatever the server answers.
 * 3. Points `GIT_ASKPASS` (and, on Windows, a `.cmd` wrapper since git can't exec a bare `.cjs`
 *    directly) at that helper.
 * The server itself calls `onCredentialPrompt(prompt)` for each connection and relays the result
 * (or, if the callback returns `undefined` — the user cancelled — closes with no data, which the
 * helper turns into a non-zero exit so git reports a normal auth failure instead of hanging).
 */
import { createServer, type Server, type Socket } from "node:net";
import { mkdtempSync, writeFileSync, chmodSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { InteractiveHooks } from "@gitext/core/interfaces";

const HELPER_SCRIPT = `#!/usr/bin/env node
"use strict";
const net = require("node:net");
const prompt = process.argv[2] || "";
const port = Number(process.env.GITEXT_ASKPASS_PORT || "0");
const socket = net.connect(port, "127.0.0.1", () => {
  // Half-close after writing: the server's handler waits for 'end' before it knows the whole
  // prompt has arrived, but the socket must stay open (and readable) to receive the answer back.
  socket.end(prompt + "\\n");
});
let data = "";
socket.on("data", (chunk) => {
  data += chunk.toString("utf8");
});
socket.on("close", () => {
  if (data.length === 0) {
    process.exit(1);
  }
  process.stdout.write(data.endsWith("\\n") ? data.slice(0, -1) : data);
  process.exit(0);
});
socket.on("error", () => process.exit(1));
`;

export interface AskpassSession {
  /** Env vars to merge into the git process's environment. */
  readonly env: Readonly<Record<string, string>>;
  /** Stops the server and deletes the temp helper script. Safe to call once the git process exits, whether it used askpass or not. */
  close(): void;
}

function writeHelperFiles(dir: string): { readonly askpassPath: string } {
  const scriptPath = join(dir, "gitext-askpass.cjs");
  writeFileSync(scriptPath, HELPER_SCRIPT, "utf8");
  if (process.platform === "win32") {
    const cmdPath = join(dir, "gitext-askpass.cmd");
    writeFileSync(cmdPath, `@echo off\r\nnode "${scriptPath}" %*\r\n`, "utf8");
    return { askpassPath: cmdPath };
  }
  chmodSync(scriptPath, 0o755);
  return { askpassPath: scriptPath };
}

function handleConnection(socket: Socket, onCredentialPrompt: (prompt: string) => Promise<string | undefined>): void {
  let buffer = "";
  socket.on("data", (chunk) => {
    buffer += chunk.toString("utf8");
  });
  socket.on("end", () => {
    void onCredentialPrompt(buffer.replace(/\n$/, "")).then((answer) => {
      if (answer !== undefined) {
        socket.end(`${answer}\n`);
      } else {
        socket.end();
      }
    });
  });
}

/** Starts the bridge for one git invocation. Callers only need this when `interactive?.onCredentialPrompt` is set — skip it otherwise to avoid the temp-file/server overhead on every command. */
export function startAskpassSession(hooks: InteractiveHooks): Promise<AskpassSession> {
  return new Promise((resolve, reject) => {
    const dir = mkdtempSync(join(tmpdir(), "gitext-askpass-"));
    const { askpassPath } = writeHelperFiles(dir);

    // allowHalfOpen: the helper half-closes its write side right after sending the prompt (so the
    // server knows the whole prompt arrived) but still needs to read the answer back — without
    // this, Node auto-ends the server's write side the moment it sees that FIN.
    const server: Server = createServer({ allowHalfOpen: true }, (socket) => {
      if (hooks.onCredentialPrompt !== undefined) {
        handleConnection(socket, hooks.onCredentialPrompt);
      } else {
        socket.end();
      }
    });

    server.on("error", (error) => {
      rmSync(dir, { recursive: true, force: true });
      reject(error);
    });

    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      const port = typeof address === "object" && address !== null ? address.port : 0;
      resolve({
        env: { GIT_ASKPASS: askpassPath, GITEXT_ASKPASS_PORT: String(port) },
        close: () => {
          server.close();
          rmSync(dir, { recursive: true, force: true });
        },
      });
    });
  });
}
