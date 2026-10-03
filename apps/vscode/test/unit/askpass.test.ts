import { execFile } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { createServer, type IncomingMessage, type Server } from "node:http";
import { devNull } from "node:os";
import type { AddressInfo } from "node:net";
import { promisify } from "node:util";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { GitProcess, GitRunner, GitRunRequest } from "@gitext/core/interfaces";
import {
  AskpassSafeGitRunner,
  ASKPASS_HELPER_SOURCE,
  buildLauncherScript,
  startAskpass,
} from "../../src/host/composition/askpass-runner.js";
import {
  CredentialPrompter,
  isSecretPrompt,
  type PromptUi,
} from "../../src/host/composition/credential-prompter.js";
import { createFixture, type Fixture } from "../support/fixture-repo.js";
import { createRealHost } from "../support/real-host.js";

const exec = promisify(execFile);
const PLATFORM = { nodePath: process.execPath, isWindows: false } as const;

describe("launcher script", () => {
  it("runs VS Code's own Node with ELECTRON_RUN_AS_NODE, not whatever `node` is on PATH", () => {
    const script = buildLauncherScript(
      { nodePath: "/Applications/Visual Studio Code.app/Contents/MacOS/Electron", isWindows: false },
      "/tmp/x y/helper.cjs",
    );
    expect(script.startsWith("#!/bin/sh\n")).toBe(true);
    expect(script).toContain(
      "ELECTRON_RUN_AS_NODE=1 exec '/Applications/Visual Studio Code.app/Contents/MacOS/Electron' '/tmp/x y/helper.cjs' \"$@\"",
    );
    expect(script).not.toContain("env node");
  });
  it("quotes embedded single quotes safely", () => {
    expect(buildLauncherScript({ nodePath: "/o'brien/node", isWindows: false }, "/h.cjs")).toContain(
      "'/o'\\''brien/node'",
    );
  });
  it("builds a .cmd for Windows", () => {
    const script = buildLauncherScript(
      { nodePath: "C:\\VS Code\\Code.exe", isWindows: true },
      "C:\\t\\h.cjs",
    );
    expect(script).toContain("set ELECTRON_RUN_AS_NODE=1");
    expect(script).toContain('"C:\\VS Code\\Code.exe" "C:\\t\\h.cjs" %*');
  });
  it("ships a helper that treats an empty answer as cancel (non-zero exit)", () => {
    expect(ASKPASS_HELPER_SOURCE).toContain("process.exit(1)");
  });
});

describe("askpass session", () => {
  it("relays a prompt to the hook and prints the answer, as git's askpass child would", async () => {
    const prompts: string[] = [];
    const session = await startAskpass(
      { onCredentialPrompt: async (prompt) => (prompts.push(prompt), "s3cret") },
      PLATFORM,
    );
    try {
      const { stdout } = await exec(session.env["GIT_ASKPASS"] ?? "", ["Password for 'https://u@h': "], {
        env: { ...process.env, ...session.env },
      });
      expect(stdout).toBe("s3cret");
      expect(prompts).toEqual(["Password for 'https://u@h': "]);
    } finally {
      session.close();
    }
  });

  it("exits non-zero when the user cancels", async () => {
    const session = await startAskpass({ onCredentialPrompt: async () => undefined }, PLATFORM);
    try {
      await expect(
        exec(session.env["GIT_ASKPASS"] ?? "", ["Username: "], { env: { ...process.env, ...session.env } }),
      ).rejects.toMatchObject({ code: 1 });
    } finally {
      session.close();
    }
  });

  it("removes its temp files when closed", async () => {
    const session = await startAskpass({ onCredentialPrompt: async () => "x" }, PLATFORM);
    const launcher = session.env["GIT_ASKPASS"] ?? "";
    expect(existsSync(launcher)).toBe(true);
    expect(readFileSync(launcher, "utf8")).toContain("ELECTRON_RUN_AS_NODE=1");
    session.close();
    expect(existsSync(launcher)).toBe(false);
  });
});

describe("AskpassSafeGitRunner", () => {
  function fakeInner(onRun: (request: GitRunRequest) => void): GitRunner {
    return {
      info: { gitVersion: "git version 2.43.0", platform: "linux" },
      run(request): GitProcess {
        onRun(request);
        return {
          stdout: (async function* () {})(),
          stderr: (async function* () {})(),
          exit: Promise.resolve({ code: 0 }),
          kill: () => undefined,
        };
      },
    };
  }
  const request = (patch: Partial<GitRunRequest>): GitRunRequest => ({
    argv: ["fetch"],
    cwd: "/repo",
    ...patch,
  });

  it("hands requests without a prompt handler straight through", () => {
    const seen: GitRunRequest[] = [];
    new AskpassSafeGitRunner(
      fakeInner((r) => seen.push(r)),
      PLATFORM,
    ).run(request({}));
    expect(seen).toEqual([request({})]);
  });

  it("replaces the interactive hooks with GIT_ASKPASS pointing at the VS Code launcher", async () => {
    const seen: GitRunRequest[] = [];
    const runner = new AskpassSafeGitRunner(
      fakeInner((r) => seen.push(r)),
      PLATFORM,
    );
    const process = runner.run(
      request({ env: { KEEP: "1" }, interactive: { onCredentialPrompt: async () => "x" } }),
    );
    await process.exit;
    const forwarded = seen[0];
    expect(forwarded?.interactive).toBeUndefined();
    expect(forwarded?.env?.["KEEP"]).toBe("1");
    expect(forwarded?.env?.["GIT_ASKPASS"]).toMatch(/askpass\.sh$/);
    expect(forwarded?.env?.["GITEXT_ASKPASS_PORT"]).toMatch(/^\d+$/);
  });

  it("cleans up its launcher once the git process has exited", async () => {
    let launcher = "";
    const runner = new AskpassSafeGitRunner(
      fakeInner((r) => (launcher = r.env?.["GIT_ASKPASS"] ?? "")),
      PLATFORM,
    );
    await runner.run(request({ interactive: { onCredentialPrompt: async () => "x" } })).exit;
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(existsSync(launcher)).toBe(false);
  });
});

describe("CredentialPrompter", () => {
  function memoryStore(): {
    store: import("@gitext/core/interfaces").SecureStore;
    data: Map<string, string>;
  } {
    const data = new Map<string, string>();
    return {
      data,
      store: {
        get: async (key) => data.get(key),
        set: async (key, value) => void data.set(key, value),
        delete: async (key) => void data.delete(key),
      },
    };
  }
  function ui(
    answers: (string | undefined)[],
    remember: boolean,
  ): { ui: PromptUi; asked: { prompt: string; password: boolean }[] } {
    const asked: { prompt: string; password: boolean }[] = [];
    return {
      asked,
      ui: {
        askText: async (options) => (asked.push(options), answers.shift()),
        confirmRemember: async () => remember,
      },
    };
  }

  it("masks password prompts but not username prompts", () => {
    expect(isSecretPrompt("Password for 'https://github.com': ")).toBe(true);
    expect(isSecretPrompt("Enter passphrase for key '/home/me/.ssh/id_ed25519': ")).toBe(true);
    expect(isSecretPrompt("Username for 'https://github.com': ")).toBe(false);
  });

  it("remembers an answer in the secret store and does not ask twice", async () => {
    const { store, data } = memoryStore();
    const { ui: promptUi, asked } = ui(["token-123"], true);
    const hooks = new CredentialPrompter(promptUi, store).createInteractiveHooks();
    expect(await hooks.onCredentialPrompt?.("Password for 'https://h': ")).toBe("token-123");
    expect(await hooks.onCredentialPrompt?.("Password for 'https://h': ")).toBe("token-123");
    expect(asked).toHaveLength(1);
    expect(asked[0]?.password).toBe(true);
    expect(data.get("Password for 'https://h': ")).toBe("token-123");
  });

  it("does not store anything when the user declines to remember", async () => {
    const { store, data } = memoryStore();
    const hooks = new CredentialPrompter(ui(["pw"], false).ui, store).createInteractiveHooks();
    await hooks.onCredentialPrompt?.("Password: ");
    expect(data.size).toBe(0);
  });

  it("returns undefined on cancel so git reports an ordinary authentication failure", async () => {
    const { store, data } = memoryStore();
    const hooks = new CredentialPrompter(ui([undefined], true).ui, store).createInteractiveHooks();
    expect(await hooks.onCredentialPrompt?.("Username: ")).toBeUndefined();
    expect(data.size).toBe(0);
  });
});

describe("HTTPS credential flow end to end (fetch with a prompt answered through the UI)", () => {
  let server: Server;
  let fixture: Fixture;
  const authorizations: (string | undefined)[] = [];
  let port = 0;

  beforeEach(async () => {
    process.env["GIT_CONFIG_GLOBAL"] = devNull;
    process.env["GIT_CONFIG_SYSTEM"] = devNull;
    authorizations.length = 0;
    server = createServer((request: IncomingMessage, response) => {
      authorizations.push(request.headers.authorization);
      if (request.headers.authorization === undefined) {
        response.writeHead(401, { "WWW-Authenticate": 'Basic realm="gitext-test"' }).end();
        return;
      }
      // Credentials arrived: that is all this test needs to see
      response.writeHead(404).end();
    });
    await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
    port = (server.address() as AddressInfo).port;
    fixture = createFixture();
    fixture.git("remote", "set-url", "origin", `http://127.0.0.1:${port}/demo.git`);
  });
  afterEach(async () => {
    await new Promise((resolve) => server.close(resolve));
    fixture.cleanup();
  });

  it("asks for a username then a password, sends them to git, and remembers them", async () => {
    const answers = ["kim", "p@ss word"];
    const asked: { prompt: string; password: boolean }[] = [];
    const saved = new Map<string, string>();
    const prompter = new CredentialPrompter(
      {
        askText: async (options) => (asked.push(options), answers.shift()),
        confirmRemember: async () => true,
      },
      {
        get: async (key) => saved.get(key),
        set: async (key, value) => void saved.set(key, value),
        delete: async (key) => void saved.delete(key),
      },
    );
    const host = await createRealHost(fixture.dir, fixture.root, prompter.createInteractiveHooks());

    const first = await host.commands.fetch();
    // The remote answers 404 after authenticating, so the fetch itself fails: the point is what git sent
    expect(first?.kind).toBe("failed");
    expect(asked.map((entry) => entry.prompt)).toEqual([
      expect.stringMatching(/^Username for 'http:\/\/127\.0\.0\.1:\d+'/),
      expect.stringMatching(/^Password for 'http:\/\/kim@127\.0\.0\.1:\d+'/),
    ]);
    expect(asked.map((entry) => entry.password)).toEqual([false, true]);
    const sent = authorizations.find((value) => value !== undefined);
    expect(sent).toBe(`Basic ${Buffer.from("kim:p@ss word").toString("base64")}`);

    // Remembered: a second fetch authenticates without asking again
    authorizations.length = 0;
    await host.commands.fetch();
    expect(asked).toHaveLength(2);
    expect(authorizations.some((value) => value !== undefined)).toBe(true);
    // The password never reached the command log
    expect(JSON.stringify(host.services.commandLog.list())).not.toContain("p@ss word");
  });

  it("cancelling the prompt fails the fetch cleanly instead of hanging", async () => {
    const prompter = new CredentialPrompter(
      { askText: async () => undefined, confirmRemember: async () => false },
      { get: async () => undefined, set: async () => undefined, delete: async () => undefined },
    );
    const host = await createRealHost(fixture.dir, fixture.root, prompter.createInteractiveHooks());
    const outcome = await host.commands.fetch();
    expect(outcome?.kind).toBe("failed");
  });
});
