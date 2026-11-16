import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { GitProcess, GitRunner } from "@gitext/core/interfaces";
import { DEFAULT_IGNORED_FOLDERS } from "@gitext/node";
import { REPOSITORY_SCAN_DEFAULT_DEPTH } from "../../src/host/repositories/discovery.js";
import { CommandLog, LoggingGitRunner } from "../../src/host/composition/command-log.js";
import { RepositoryRegistry } from "../../src/host/repositories/repository-registry.js";
import { createFixture, type Fixture } from "../support/fixture-repo.js";
import { createRealHost } from "../support/real-host.js";

describe("CommandLog", () => {
  function runnerThatPrints(stderr: string, code: number): GitRunner {
    const encode = (text: string): AsyncIterable<Uint8Array> =>
      (async function* () {
        yield new TextEncoder().encode(text);
      })();
    return {
      info: { gitVersion: "2.43.0", platform: "linux" },
      // Like a real process, `exit` settles only after the streams were read to the end
      run: (): GitProcess => ({
        stdout: encode("SECRET FILE CONTENT"),
        stderr: encode(stderr),
        exit: new Promise((resolve) => setTimeout(() => resolve({ code }), 5)),
        kill: () => undefined,
      }),
    };
  }
  async function drain(process: GitProcess): Promise<void> {
    for await (const chunk of process.stdout) void chunk;
    for await (const chunk of process.stderr) void chunk;
    await process.exit;
  }

  it("writes one line per command with exit code and redacts credentials in the URL", async () => {
    const lines: string[] = [];
    const log = new CommandLog({ appendLine: (line) => lines.push(line) });
    const runner = new LoggingGitRunner(runnerThatPrints("", 0), log);
    await drain(runner.run({ argv: ["fetch", "https://user:hunter2@example.com/r.git"], cwd: "/repo" }));
    expect(lines).toHaveLength(1);
    expect(lines[0]).toMatch(/^> git fetch .* \[\/repo\]  exit 0 \(\d+ ms\)$/);
    expect(lines[0]).not.toContain("hunter2");
  });

  it("includes a redacted first error line for a failed command and never logs stdout", async () => {
    const lines: string[] = [];
    const log = new CommandLog({ appendLine: (line) => lines.push(line) });
    const runner = new LoggingGitRunner(
      runnerThatPrints("fatal: could not read from 'https://u:pw123@h/r.git'\n", 128),
      log,
    );
    await drain(runner.run({ argv: ["push"], cwd: "/repo" }));
    expect(lines[0]).toContain("exit 128");
    expect(lines[0]).toContain("fatal: could not read");
    expect(lines[0]).not.toContain("pw123");
    expect(lines.join("\n")).not.toContain("SECRET FILE CONTENT");
  });

  it("keeps the log bounded", async () => {
    const log = new CommandLog();
    const runner = new LoggingGitRunner(runnerThatPrints("", 0), log);
    for (let index = 0; index < 520; index += 1) {
      await drain(runner.run({ argv: ["status"], cwd: "/r" }));
    }
    expect(log.list().length).toBe(500);
    log.clear();
    expect(log.list()).toEqual([]);
  });
});

/** A watcher that watches nothing: the registry tests drive the session bus themselves. */
function noWatcher(): { stop(): void; checkNow(): Promise<boolean> } {
  return { stop: () => undefined, checkNow: async () => false };
}

describe("RepositoryRegistry", () => {
  let fixture: Fixture;
  beforeEach(() => {
    fixture = createFixture();
  });
  afterEach(() => fixture.cleanup());

  function memoryStore(initial?: string): {
    get(): string | undefined;
    set(path: string | undefined): void;
    value(): string | undefined;
  } {
    let current = initial;
    return { get: () => current, set: (path) => void (current = path), value: () => current };
  }

  it("activates the first repository, opens its session and watches it", async () => {
    const host = await createRealHost(fixture.dir, fixture.root);
    const stops: string[] = [];
    const store = memoryStore();
    const registry = new RepositoryRegistry(
      host.services.workspace,
      store,
      (session) => ({ stop: () => void stops.push(session.repoId), checkNow: async () => false }),
    );
    const activations: (string | undefined)[] = [];
    registry.onDidChangeActive.subscribe((session) => activations.push(session?.repoId));
    registry.setRepositories([{ path: fixture.dir, name: "demo-repo" }]);
    expect(registry.activeRepo).toBe(fixture.dir);
    expect(registry.activeSession?.workingDir).toBe(fixture.dir);
    expect(activations).toEqual([fixture.dir]);
    expect(store.value()).toBe(fixture.dir);
    registry.dispose();
    expect(stops).toEqual([fixture.dir]);
  });

  it("restores the remembered repository when it still exists, else falls back to the first", async () => {
    const host = await createRealHost(fixture.dir, fixture.root);
    const second = join(fixture.root, "second");
    fixture.gitIn(fixture.root, "init", "-q", "-b", "main", second);
    const repos = [
      { path: fixture.dir, name: "demo-repo" },
      { path: second, name: "second" },
    ];
    const remembered = new RepositoryRegistry(
      host.services.workspace,
      memoryStore(second),
      () => noWatcher(),
    );
    remembered.setRepositories(repos);
    expect(remembered.activeRepo).toBe(second);
    const missing = new RepositoryRegistry(
      host.services.workspace,
      memoryStore("/gone"),
      () => noWatcher(),
    );
    missing.setRepositories(repos);
    expect(missing.activeRepo).toBe(fixture.dir);
  });

  it("keeps the active repository across a re-discovery and clears it when it disappears", async () => {
    const host = await createRealHost(fixture.dir, fixture.root);
    const registry = new RepositoryRegistry(host.services.workspace, memoryStore(), () => noWatcher());
    registry.setRepositories([{ path: fixture.dir, name: "demo-repo" }]);
    const session = registry.activeSession;
    registry.setRepositories([{ path: fixture.dir, name: "demo-repo" }]);
    expect(registry.activeSession).toBe(session);
    registry.setRepositories([]);
    expect(registry.activeRepo).toBeUndefined();
    expect(registry.activeSession).toBeUndefined();
  });

  it("forwards repository change events of the active session only", async () => {
    const host = await createRealHost(fixture.dir, fixture.root);
    const registry = new RepositoryRegistry(host.services.workspace, memoryStore(), () => noWatcher());
    registry.setRepositories([{ path: fixture.dir, name: "demo-repo" }]);
    const changes: string[] = [];
    registry.onDidChangeRepo.subscribe((change) => changes.push(change.reason));
    registry.notifyManualRefresh();
    host.session.bus.notify(fixture.dir, "worktree");
    expect(changes).toEqual(["manual", "worktree"]);
    registry.setActive(undefined);
    host.session.bus.notify(fixture.dir, "watcher");
    expect(changes).toEqual(["manual", "worktree"]);
  });

  it("a real commit through core notifies subscribers (the refresh pipeline)", async () => {
    const host = await createRealHost(fixture.dir, fixture.root);
    const registry = new RepositoryRegistry(host.services.workspace, memoryStore(), () => noWatcher());
    registry.setRepositories([{ path: fixture.dir, name: "demo-repo" }]);
    const reasons: string[] = [];
    registry.onDidChangeRepo.subscribe((change) => reasons.push(change.reason));
    fixture.write("a.txt", "a\n");
    host.ui.answerMany(["a.txt"]).answerText("Add a");
    await host.commands.commit();
    expect(reasons).toContain("operation");
  });
});

describe("manifest conformance (contributions-spec)", () => {
  const manifest = JSON.parse(readFileSync(join(__dirname, "../../package.json"), "utf8")) as {
    main: string;
    publisher: string;
    name: string;
    extensionKind: string[];
    engines: { vscode: string };
    capabilities: { virtualWorkspaces: boolean; untrustedWorkspaces: { supported: string } };
    contributes: {
      commands: { command: string; title: string; category: string }[];
      menus: Record<string, { command?: string; submenu?: string; when?: string }[]>;
      submenus?: { id: string; label: string }[];
      keybindings: { command: string }[];
      configuration: { properties: Record<string, { default: unknown; description: string }> };
      views: Record<string, { id: string }[]>;
      viewsWelcome: { view: string }[];
    };
  };
  const registerSource = readFileSync(
    join(__dirname, "../../src/host/workbench/register-commands.ts"),
    "utf8",
  );
  const registered = new Set(
    [...registerSource.matchAll(/register\("(gitext\.[A-Za-z]+)"/g)].map((match) => match[1]),
  );
  const declared = manifest.contributes.commands.map((entry) => entry.command);

  it("has the identity from the spec", () => {
    expect(manifest.name).toBe("gitext");
    expect(manifest.publisher).toBe("gitext");
    expect(manifest.extensionKind).toEqual(["workspace"]);
    expect(manifest.engines.vscode).toBe("^1.101.0");
    expect(manifest.capabilities.virtualWorkspaces).toBe(false);
    expect(manifest.capabilities.untrustedWorkspaces.supported).toBe("limited");
    expect(manifest.main).toBe("./dist/host/extension.cjs");
  });

  it("registers a handler for every declared command and declares every registered one", () => {
    expect([...registered].sort()).toEqual([...declared].sort());
  });

  it("namespaces and categorises every command", () => {
    for (const command of manifest.contributes.commands) {
      expect(command.command.startsWith("gitext.")).toBe(true);
      expect(command.category).toBe("GitExt");
      expect(command.title.length).toBeGreaterThan(0);
    }
  });

  it("only references declared commands and submenus from menus and keybindings", () => {
    const entries = Object.values(manifest.contributes.menus).flat();
    const referenced = [
      ...entries.flatMap((entry) => (entry.command === undefined ? [] : [entry.command])),
      ...manifest.contributes.keybindings.map((entry) => entry.command),
    ];
    for (const command of referenced) {
      expect(declared, command).toContain(command);
    }
    // A submenu entry names a declared submenu, and every declared submenu has its own menu
    const submenus = (manifest.contributes.submenus ?? []).map((entry) => entry.id);
    for (const entry of entries.filter((item) => item.submenu !== undefined)) {
      expect(submenus, entry.submenu).toContain(entry.submenu);
    }
    for (const id of submenus) {
      expect(manifest.contributes.menus[id]?.length ?? 0, id).toBeGreaterThan(0);
    }
  });

  it("hides argument-only commands from the command palette", () => {
    const hidden = new Set(
      manifest.contributes.menus["commandPalette"]
        ?.filter((entry) => entry.when === "false")
        .map((entry) => entry.command),
    );
    for (const command of [
      "gitext.checkoutRevision",
      "gitext.cherryPick",
      "gitext.revert",
      "gitext.copyCommitHash",
      "gitext.openChanges",
    ]) {
      expect(hidden.has(command), command).toBe(true);
    }
  });

  it("scopes webview context menus to the Browse webview", () => {
    for (const entry of manifest.contributes.menus["webview/context"] ?? []) {
      expect(entry.when).toContain("webviewId == 'gitext.browse'");
    }
  });

  it("documents every setting and uses only the spec's keys", () => {
    for (const [key, value] of Object.entries(manifest.contributes.configuration.properties)) {
      expect(key.startsWith("gitext.")).toBe(true);
      expect(value.description.length).toBeGreaterThan(10);
    }
    expect(manifest.contributes.configuration.properties["gitext.git.path"]?.default).toBe("");
    // The manifest default and the host's fallback must agree, or an unset setting would behave differently from the documented one
    expect(manifest.contributes.configuration.properties["gitext.repositoryScanMaxDepth"]?.default).toBe(REPOSITORY_SCAN_DEFAULT_DEPTH);
    expect(manifest.contributes.configuration.properties["gitext.repositoryScanIgnoredFolders"]?.default).toEqual(DEFAULT_IGNORED_FOLDERS);
  });

  it("puts the Repositories view in Source Control, with no activity-bar icon of its own, and contributes its welcome views", () => {
    // The view sits in VS Code's built-in Source Control container, so the manifest must not add a second activity-bar icon
    expect(manifest.contributes.views["scm"]?.map((view) => view.id)).toContain("gitext.repositories");
    expect((manifest.contributes as { viewsContainers?: unknown }).viewsContainers).toBeUndefined();
    // No view may be left under the removed "gitext" container: VS Code would ignore it, and the tree would silently vanish
    expect(Object.keys(manifest.contributes.views)).toEqual(["scm"]);
    expect(manifest.contributes.viewsWelcome.every((entry) => entry.view === "gitext.repositories")).toBe(
      true,
    );
    // The file stays: the Browse panel's tab icon still uses it
    expect(existsSync(join(__dirname, "../../media/gitext.svg"))).toBe(true);
  });
});
