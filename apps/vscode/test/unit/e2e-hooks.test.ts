// The end-to-end test hooks (src/host/testing): inert in a user's window, accurate in an end-to-end run.
import { existsSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { ExtensionContext, LogOutputChannel } from "vscode";
import { activate, deactivate } from "../../src/extension.js";
import { runControlAction, startE2EControl } from "../../src/host/testing/e2e-control.js";
import { recordOutput } from "../../src/host/testing/output-recorder.js";
import type { GitExtTestApi } from "../../src/host/testing/test-api.js";
import { StatusBar } from "../../src/host/workbench/status-bar.js";
import { createRemoteServices, subscribeToEvents } from "@gitext/protocol";
import { createPostMessageTransport } from "../../src/shared/post-message-transport.js";
import type { BrowseStateModel, VsCodeServices } from "../../src/shared/service-contract.js";
import { createFixture, type Fixture } from "../support/fixture-repo.js";
import { fake, resetVscodeFake, Uri, type FakePanel } from "../support/vscode-fake.js";

const sleep = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

async function until<T>(read: () => T | undefined | false, what: string, timeoutMs = 10_000): Promise<T> {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    const value = read();
    if (value !== undefined && value !== false) {
      return value;
    }
    if (Date.now() > deadline) {
      throw new Error(`Timed out waiting for ${what}`);
    }
    await sleep(20);
  }
}

/** A channel that keeps what it was given, with the writer methods of VS Code's log channel. */
function fakeChannel(): { channel: LogOutputChannel; written: string[]; shown: { count: number } } {
  const written: string[] = [];
  const shown = { count: 0 };
  const channel = {
    // State on `this`, like VS Code's channel: a method called on the wrong object would fail
    label: "GitExt",
    appendLine(this: { label: string }, line: string) {
      written.push(`${this.label}:${line}`);
    },
    append(this: { label: string }, text: string) {
      written.push(`${this.label}:${text}`);
    },
    info: (message: string) => void written.push(`info:${message}`),
    warn: (message: string) => void written.push(`warn:${message}`),
    error: (message: string | Error) => void written.push(`error:${String(message)}`),
    show: () => void shown.count++,
  };
  return { channel: channel as unknown as LogOutputChannel, written, shown };
}

describe("recordOutput", () => {
  it("keeps a copy of every written line and still writes to the real channel", () => {
    const { channel, written } = fakeChannel();
    const recording = recordOutput(channel);
    recording.channel.appendLine("> git status");
    recording.channel.info("hello");
    recording.channel.warn("careful");
    recording.channel.error(new Error("boom"));
    expect(recording.lines()).toEqual(["> git status", "hello", "careful", "boom"]);
    // The real channel got the same writes, and methods ran on the real object (`this.label` is read)
    expect(written).toEqual(["GitExt:> git status", "info:hello", "warn:careful", "error:Error: boom"]);
  });

  it("passes through what is not a write: show() reaches the real channel and is not recorded", () => {
    const { channel, shown } = fakeChannel();
    const recording = recordOutput(channel);
    recording.channel.show();
    expect(shown.count).toBe(1);
    expect(recording.lines()).toEqual([]);
  });

  it("keeps at most the last 1000 lines", () => {
    const recording = recordOutput(fakeChannel().channel);
    for (let line = 0; line < 1200; line++) {
      recording.channel.appendLine(`line ${line}`);
    }
    const lines = recording.lines();
    expect(lines).toHaveLength(1000);
    expect(lines[0]).toBe("line 200");
    expect(lines.at(-1)).toBe("line 1199");
  });

  it("hands out a copy: later writes do not change a list already read", () => {
    const recording = recordOutput(fakeChannel().channel);
    recording.channel.appendLine("one");
    const before = recording.lines();
    recording.channel.appendLine("two");
    expect(before).toEqual(["one"]);
  });
});

/** A test API with fixed answers. */
function stubApi(overrides: Partial<GitExtTestApi> = {}): GitExtTestApi {
  return {
    repositories: () => [{ path: "/work/demo", name: "demo" }],
    activeRepository: () => "/work/demo",
    browseOpen: () => true,
    browseState: () => undefined,
    selection: () => ["abc"],
    statusBar: () => ({ branch: "$(git-branch) main", operation: undefined }),
    contextKeys: () => ({ "gitext.hasRepo": true }),
    logLines: () => ["a line"],
    openedUrls: () => [],
    ...overrides,
  };
}

beforeEach(() => resetVscodeFake());

describe("runControlAction", () => {
  it("answers `state` with everything the API reports and whether the workspace is trusted", async () => {
    fake.state.isTrusted = false;
    const answer = await runControlAction(stubApi(), { id: 1, action: "state" });
    expect(answer).toMatchObject({
      repositories: [{ path: "/work/demo", name: "demo" }],
      active: "/work/demo",
      browseOpen: true,
      selection: ["abc"],
      statusBar: { branch: "$(git-branch) main" },
      contextKeys: { "gitext.hasRepo": true },
      log: ["a line"],
      openedUrls: [],
      trusted: false,
    });
  });

  it("runs a command by id with its arguments, and answers true when the command returns nothing", async () => {
    const calls: unknown[][] = [];
    fake.state.commands.set("gitext.selectActiveRepository", (...args) => void calls.push(args));
    const answer = await runControlAction(stubApi(), {
      id: 2,
      action: "command",
      args: { id: "gitext.selectActiveRepository", args: ["/work/other"] },
    });
    expect(calls).toEqual([["/work/other"]]);
    expect(answer).toBe(true);
  });

  it("returns what a command returns", async () => {
    fake.state.commands.set("x.answer", () => ({ value: 42 }));
    expect(await runControlAction(stubApi(), { id: 3, action: "command", args: { id: "x.answer" } })).toEqual({
      value: 42,
    });
  });

  it("answers at once for `wait: false` while the command is still waiting, and swallows its failure", async () => {
    // A command that waits for a person: it settles only when the test says so
    let finish: (() => void) | undefined;
    let settled = false;
    fake.state.commands.set("x.waits", () => new Promise<void>((resolve) => { finish = () => { settled = true; resolve(); }; }));
    fake.state.commands.set("x.fails", () => Promise.reject(new Error("refused")));
    expect(await runControlAction(stubApi(), { id: 5, action: "command", args: { id: "x.waits", wait: false } })).toBe(true);
    expect(settled).toBe(false);
    finish?.();
    // The failure of an unwaited command is not an unhandled rejection: the driver reads its effects, not its result
    expect(await runControlAction(stubApi(), { id: 6, action: "command", args: { id: "x.fails", wait: false } })).toBe(true);
    await sleep(10);
    // Waited for (the default), the same failure is an error answer
    await expect(runControlAction(stubApi(), { id: 7, action: "command", args: { id: "x.fails" } })).rejects.toThrow("refused");
  });

  it("changes a user setting through the configuration API, so the extension hears it like a Settings editor change, and removes one with undefined", async () => {
    const heard: boolean[] = [];
    const { workspace } = await import("vscode");
    workspace.onDidChangeConfiguration((event) => heard.push(event.affectsConfiguration("gitext.repositoryScanMaxDepth")));
    expect(await runControlAction(stubApi(), { id: 8, action: "setting", args: { key: "gitext.repositoryScanMaxDepth", value: 1 } })).toBe(true);
    expect(fake.state.config["gitext.repositoryScanMaxDepth"]).toBe(1);
    await runControlAction(stubApi(), { id: 9, action: "setting", args: { key: "gitext.repositoryScanMaxDepth" } });
    expect(fake.state.config["gitext.repositoryScanMaxDepth"]).toBeUndefined();
    expect(heard).toEqual([true, true]);
  });

  it("refuses an action it does not know", async () => {
    await expect(runControlAction(stubApi(), { id: 4, action: "format-disk" })).rejects.toThrow(/unknown action/);
  });
});

describe("startE2EControl", () => {
  let dir: string;
  beforeEach(() => {
    dir = mkdtempSync(join(tmpdir(), "gitext-control-"));
  });
  afterEach(() => rmSync(dir, { recursive: true, force: true }));

  /** Sends a request the way the driver does (write, then rename) and waits for the answer with the same id. */
  async function ask(request: object): Promise<{ id: number; result?: unknown; error?: string }> {
    writeFileSync(join(dir, "in.json.tmp"), JSON.stringify(request));
    renameSync(join(dir, "in.json.tmp"), join(dir, "in.json"));
    const out = join(dir, "out.json");
    return until(() => (existsSync(out) ? (JSON.parse(readFileSync(out, "utf8")) as { id: number }) : undefined), "an answer");
  }

  it("does nothing without the control folder or without an API (a user's window)", () => {
    expect(startE2EControl(stubApi(), {})).toBeUndefined();
    expect(startE2EControl(stubApi(), { GITEXT_E2E_CONTROL: "" })).toBeUndefined();
    expect(startE2EControl(undefined, { GITEXT_E2E_CONTROL: dir })).toBeUndefined();
  });

  it("answers a request by id, and removes the request file", async () => {
    const control = startE2EControl(stubApi(), { GITEXT_E2E_CONTROL: dir });
    try {
      const answer = await ask({ id: 7, action: "state" });
      expect(answer.id).toBe(7);
      expect(answer.result).toMatchObject({ active: "/work/demo", trusted: true });
      expect(existsSync(join(dir, "in.json"))).toBe(false);
    } finally {
      control?.dispose();
    }
  });

  it("answers a failing action with its message instead of staying silent", async () => {
    const control = startE2EControl(stubApi(), { GITEXT_E2E_CONTROL: dir });
    try {
      const answer = await ask({ id: 8, action: "nope" });
      expect(answer).toMatchObject({ id: 8, error: 'unknown action "nope"' });
    } finally {
      control?.dispose();
    }
  });

  it("stops polling when disposed", async () => {
    const control = startE2EControl(stubApi(), { GITEXT_E2E_CONTROL: dir });
    control?.dispose();
    writeFileSync(join(dir, "in.json"), JSON.stringify({ id: 9, action: "state" }));
    await sleep(350);
    expect(existsSync(join(dir, "out.json"))).toBe(false);
  });
});

describe("StatusBar.texts", () => {
  const state = (overrides: Partial<BrowseStateModel>): BrowseStateModel =>
    ({
      gitFound: true,
      repos: [{ path: "/r", name: "r" }],
      activeRepo: "/r",
      branch: "main",
      isDetached: false,
      upstream: undefined,
      ahead: 2,
      behind: 0,
      changedCount: 0,
      unstagedCount: 0,
      stagedCount: 0,
      hasConflicts: false,
      stashCount: 0,
      rebaseStep: undefined,
      repoState: "clean",
      busy: undefined,
      ...overrides,
    }) as BrowseStateModel;

  it("reports the text of the visible items and nothing for hidden ones", () => {
    const bar = new StatusBar();
    expect(bar.texts()).toEqual({ branch: undefined, operation: undefined });
    bar.update(state({}), true);
    expect(bar.texts()).toEqual({ branch: "$(git-branch) main ↑2", operation: undefined });
    bar.update(state({ repoState: "rebase" as BrowseStateModel["repoState"] }), true);
    expect(bar.texts().operation).toContain("rebase");
    bar.update(state({}), false);
    expect(bar.texts()).toEqual({ branch: undefined, operation: undefined });
  });
});

describe("activation in an end-to-end run", () => {
  let fixture: Fixture;
  const saved = process.env["GITEXT_E2E"];

  function makeContext(): ExtensionContext & { subscriptions: { dispose(): void }[] } {
    const memento = new Map<string, unknown>();
    return {
      subscriptions: [],
      extensionUri: Uri.file("/ext"),
      globalStorageUri: Uri.file(join(fixture.root, "global-storage")),
      workspaceState: {
        get: (key: string) => memento.get(key),
        update: async (key: string, value: unknown) => void memento.set(key, value),
      },
      secrets: { get: async () => undefined, store: async () => undefined, delete: async () => undefined },
    } as unknown as ExtensionContext & { subscriptions: { dispose(): void }[] };
  }

  beforeEach(() => {
    fixture = createFixture();
    fake.state.workspaceFolders = [{ uri: Uri.file(fixture.dir), name: "demo-repo" }];
  });
  afterEach(() => {
    deactivate();
    fixture.cleanup();
    if (saved === undefined) {
      delete process.env["GITEXT_E2E"];
    } else {
      process.env["GITEXT_E2E"] = saved;
    }
  });

  it("exports nothing in a user's window", async () => {
    delete process.env["GITEXT_E2E"];
    expect(await activate(makeContext())).toBeUndefined();
  });

  it("exports the test API that reports repositories, state, status bar, context keys and the log", async () => {
    process.env["GITEXT_E2E"] = "1";
    const api = await activate(makeContext());
    expect(api).toBeDefined();
    const probe = api as GitExtTestApi;
    await until(() => probe.browseState() !== undefined, "the first published state");
    expect(probe.repositories()).toEqual([{ path: fixture.dir, name: "demo-repo" }]);
    expect(probe.activeRepository()).toBe(fixture.dir);
    expect(probe.browseState()?.branch).toBe("main");
    expect(probe.statusBar().branch).toBe("$(git-branch) main");
    expect(probe.contextKeys()).toMatchObject({ "gitext.hasRepo": true, "gitext.repoCount": 1, "gitext.repoState": "clean" });
    // The recorded log is the output channel's content, git command lines included
    expect(probe.logLines().some((line) => line.startsWith("GitExt using git version"))).toBe(true);
    expect(probe.browseOpen()).toBe(false);
    await fake.state.commands.get("gitext.browse")?.();
    expect(probe.browseOpen()).toBe(true);
  });

  it("notes a link the webview asks to open, and does not open it", async () => {
    process.env["GITEXT_E2E"] = "1";
    const api = (await activate(makeContext())) as GitExtTestApi;
    await until(() => api.browseState() !== undefined, "state");
    await fake.state.commands.get("gitext.browse")?.();
    const panel = fake.state.panels[0] as FakePanel;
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
    subscribeToEvents(transport, () => undefined);
    const services = createRemoteServices<VsCodeServices>(transport);
    // (the fake `vscode.env` has no `openExternal`: opening it for real would throw, so this also proves it was not tried)
    await services.openLink("https://example.com/issue/12");
    expect(api.openedUrls()).toEqual(["https://example.com/issue/12"]);
    await expect(services.openLink("file:///etc/passwd")).rejects.toThrow(/http and https/);
    expect(api.openedUrls()).toHaveLength(1);
  });
});
