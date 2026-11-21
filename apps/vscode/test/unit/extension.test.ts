import { readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { createRemoteServices, subscribeToEvents } from "@gitext/protocol";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { RevisionService, SearchService } from "@gitext/core/services";
import type { ExtensionContext } from "vscode";
import { activate, deactivate } from "../../src/extension.js";
import { createPostMessageTransport } from "../../src/shared/post-message-transport.js";
import {
  HOST_EVENTS,
  type BrowseStateModel,
  type VsCodeServices,
  DEFAULT_REVISION_FILTER,
} from "../../src/shared/service-contract.js";
import { createFixture, type Fixture } from "../support/fixture-repo.js";
import { fake, resetVscodeFake, Uri, type FakePanel } from "../support/vscode-fake.js";

let fixture: Fixture;

const sleep = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

function makeContext(): ExtensionContext & { subscriptions: { dispose(): void }[] } {
  const memento = new Map<string, unknown>();
  const secrets = new Map<string, string>();
  return {
    subscriptions: [],
    extensionUri: Uri.file("/ext"),
    globalStorageUri: Uri.file(join(fixture.root, "global-storage")),
    workspaceState: {
      get: (key: string) => memento.get(key),
      update: async (key: string, value: unknown) => void memento.set(key, value),
    },
    secrets: {
      get: async (key: string) => secrets.get(key),
      store: async (key: string, value: string) => void secrets.set(key, value),
      delete: async (key: string) => void secrets.delete(key),
    },
  } as unknown as ExtensionContext & { subscriptions: { dispose(): void }[] };
}

async function until<T>(read: () => T | undefined | false, what: string): Promise<T> {
  const deadline = Date.now() + 10_000;
  for (;;) {
    const value = read();
    if (value !== undefined && value !== false) {
      return value;
    }
    if (Date.now() > deadline) {
      throw new Error(`Timed out waiting for ${what}`);
    }
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
}

/** Plays the webview: the same transport and client the real webview bundle builds. */
function connectWebview(panel: FakePanel): {
  services: VsCodeServices;
  events: { name: string; payload: unknown }[];
} {
  const transport = createPostMessageTransport({
    post: (message) => panel.webview.receive(message),
    // Messages the host posts to the panel arrive here
    listen: (handler) => {
      const original = panel.webview.postMessage;
      panel.webview.postMessage = async (message) => {
        queueMicrotask(() => handler(message));
        return original(message);
      };
      return () => undefined;
    },
  });
  const events: { name: string; payload: unknown }[] = [];
  subscribeToEvents(transport, (name, payload) => events.push({ name, payload }));
  return { services: createRemoteServices<VsCodeServices>(transport), events };
}

beforeEach(() => {
  resetVscodeFake();
  fixture = createFixture();
  fake.state.workspaceFolders = [{ uri: Uri.file(fixture.dir), name: "demo-repo" }];
});
afterEach(() => {
  deactivate();
  fixture.cleanup();
});

const manifest = JSON.parse(readFileSync(join(__dirname, "../../package.json"), "utf8")) as {
  contributes: {
    commands: { command: string; icon?: string }[];
    menus: Record<string, { command: string; when?: string; group?: string }[]>;
    keybindings: { command: string }[];
  };
};

describe("manifest", () => {
  it("puts a Git Extensions button with an icon in the Source Control view's title bar for git repositories", () => {
    const entry = manifest.contributes.menus["scm/title"]?.find((item) => item.command === "gitext.browseRepository");
    expect(entry).toMatchObject({ when: "scmProvider == git" });
    // Only the `navigation` group shows as an icon button; any other group lands in the "..." menu. A repository
    // row's toolbar collapses the icons that do not fit from the end, so GitExt sorts first (before GitLens's)
    expect(entry?.group).toBe("navigation@-100");
    // The "Source Control Repositories" list draws its rows from `scm/repository`, inline group
    const row = manifest.contributes.menus["scm/repository"]?.find(
      (item) => item.command === "gitext.browseRepository",
    );
    expect(row).toMatchObject({ when: "scmProvider == git", group: "inline@-100" });
    // A toolbar hover shows the command's title (the category is palette-only) plus its keybinding, and this
    // command has none; without an icon the toolbar would show the text instead
    const command = manifest.contributes.commands.find((item) => item.command === "gitext.browseRepository");
    expect(command).toMatchObject({ title: "Git Extensions" });
    expect(command?.icon).toBeTruthy();
    expect(manifest.contributes.keybindings.some((item) => item.command === "gitext.browseRepository")).toBe(false);
  });

  it("puts a terminal icon button after Refresh in the Repositories view's title bar", () => {
    const buttons = manifest.contributes.menus["view/title"] ?? [];
    const refresh = buttons.find((item) => item.command === "gitext.refresh");
    const terminal = buttons.find((item) => item.command === "gitext.openTerminal");
    // Only the `navigation` group shows as an icon button, and the number after `@` sorts the buttons left to right
    expect(terminal?.group?.startsWith("navigation@")).toBe(true);
    const order = (group: string | undefined): number => Number(group?.split("@")[1]);
    expect(order(terminal?.group)).toBeGreaterThan(order(refresh?.group));
    // Like Refresh, it belongs to this view only and needs a repository to open a terminal in
    expect(terminal?.when).toBe("view == gitext.repositories && gitext.hasRepo");
    // Without an icon the toolbar would draw the title as text
    expect(manifest.contributes.commands.find((item) => item.command === "gitext.openTerminal")?.icon).toBe("$(terminal)");
  });

  it("puts an Open File icon button in the title bar of every editor showing a gitext: document", () => {
    const entry = manifest.contributes.menus["editor/title"]?.find((item) => item.command === "gitext.openFile");
    // A commit diff's right side is a read-only `gitext:` document; a working-tree diff's is the real file, which
    // is already the working copy, so the button must not appear there
    expect(entry).toMatchObject({ when: "resourceScheme == gitext" });
    // Only the `navigation` group shows as an icon button; any other group lands in the "..." menu
    expect(entry?.group?.startsWith("navigation")).toBe(true);
    // Without an icon the toolbar would draw the title as text
    expect(manifest.contributes.commands.find((item) => item.command === "gitext.openFile")?.icon).toBeTruthy();
  });
});

describe("activation", () => {
  it("registers every contributed command, the content provider, the tree and the panel serializer", async () => {
    await activate(makeContext());
    expect([...fake.state.commands.keys()].sort()).toEqual(
      manifest.contributes.commands.map((entry) => entry.command).sort(),
    );
    expect(fake.state.contentProviders.has("gitext")).toBe(true);
    expect(fake.state.treeProviders.has("gitext.repositories")).toBe(true);
    expect(fake.state.serializers.has("gitext.browse")).toBe(true);
  });

  it("discovers the repository, sets the context keys and fills the status bar and the Repositories tree", async () => {
    await activate(makeContext());
    await until(() => fake.state.contexts.get("gitext.hasRepo") === true, "hasRepo context");
    expect(fake.state.contexts.get("gitext.gitFound")).toBe(true);
    expect(fake.state.contexts.get("gitext.repoCount")).toBe(1);
    expect(fake.state.contexts.get("gitext.repoState")).toBe("clean");
    const branch = fake.state.statusBarItems.find((item) => item.id === "gitext.branch");
    expect(branch?.text).toBe("$(git-branch) main");
    expect(branch?.visible).toBe(true);
    expect(branch?.command).toBe("gitext.checkoutBranch");
    expect(fake.state.statusBarItems.find((item) => item.id === "gitext.operation")?.visible).toBe(false);
    const tree = fake.state.treeProviders.get("gitext.repositories");
    const [root] = tree?.getChildren() ?? [];
    const item = tree?.getTreeItem(root);
    expect(item?.label).toBe("demo-repo");
    expect(item?.description).toBe("active");
    expect(item?.command?.command).toBe("gitext.selectActiveRepository");
  });

  it("logs the git command line to the GitExt output channel", async () => {
    await activate(makeContext());
    await until(() => fake.state.contexts.get("gitext.hasRepo") === true, "hasRepo");
    expect(fake.state.outputLines.some((line) => line.startsWith("GitExt using git version"))).toBe(true);
    expect(fake.state.outputLines.some((line) => line.startsWith("> git ") && line.includes("exit 0"))).toBe(
      true,
    );
  });

  it("hides the status bar when disabled in settings", async () => {
    fake.state.config["gitext.statusBar.enabled"] = false;
    await activate(makeContext());
    await until(() => fake.state.contexts.get("gitext.hasRepo") === true, "hasRepo");
    expect(fake.state.statusBarItems.find((item) => item.id === "gitext.branch")?.visible).toBe(false);
  });

  it("waits for workspace trust before touching any repository", async () => {
    fake.state.isTrusted = false;
    await activate(makeContext());
    await new Promise((resolve) => setTimeout(resolve, 150));
    expect(fake.state.contexts.get("gitext.hasRepo")).toBe(false);
    expect(fake.state.infoMessages.some((message) => message.includes("Restricted Mode"))).toBe(true);
    fake.state.isTrusted = true;
    fake.state.trustListeners.fire();
    await until(() => fake.state.contexts.get("gitext.hasRepo") === true, "hasRepo after trust");
  });

  it("reports a missing git clearly and keeps the commands usable (they explain instead of failing)", async () => {
    fake.state.config["gitext.git.path"] = "/definitely/not/git";
    await activate(makeContext());
    expect(fake.state.contexts.get("gitext.gitFound")).toBe(false);
    expect(fake.state.errorMessages[0]).toMatch(/not a working git executable/);
    await fake.state.commands.get("gitext.browse")?.();
    const panel = fake.state.panels[0];
    expect(panel).toBeDefined();
    const { services } = connectWebview(panel as FakePanel);
    expect((await services.getState()).gitFound).toBe(false);
    await fake.state.commands.get("gitext.fetch")?.();
    expect(fake.state.errorMessages.at(-1)).toMatch(/open a git repository/);
  });

  it("does not find repositories outside the workspace and shows none", async () => {
    fake.state.workspaceFolders = [{ uri: Uri.file(join(fixture.root, "origin.git")), name: "bare" }];
    await activate(makeContext());
    await new Promise((resolve) => setTimeout(resolve, 150));
    expect(fake.state.contexts.get("gitext.hasRepo")).toBe(false);
  });
});

describe("Browse panel", () => {
  async function openBrowse(): Promise<{
    panel: FakePanel;
    services: VsCodeServices;
    events: { name: string; payload: unknown }[];
  }> {
    await activate(makeContext());
    await until(() => fake.state.contexts.get("gitext.hasRepo") === true, "hasRepo");
    await fake.state.commands.get("gitext.browse")?.();
    const panel = fake.state.panels[0] as FakePanel;
    return { panel, ...connectWebview(panel) };
  }

  it("leaves no unhandled rejection when the tab is closed while the host is still answering it", async () => {
    // Regression: the host's `post` was `void panel.webview.postMessage(...)`, so a reply (or event) posted after the tab went away rejected with
    // "Webview is disposed" and nobody handled it; VS Code's extension host logs that as "rejected promise not handled"
    const { panel, services } = await openBrowse();
    const unhandled: unknown[] = [];
    const listener = (reason: unknown): void => void unhandled.push(reason);
    process.on("unhandledRejection", listener);
    try {
      // The request is read from git, so its answer is posted after the panel is gone
      const pending = services.getState().catch(() => undefined);
      panel.dispose();
      await Promise.race([pending, sleep(600)]);
      await sleep(200);
    } finally {
      process.off("unhandledRejection", listener);
    }
    expect(unhandled).toEqual([]);
  });

  it("creates one panel with scripts, retained context and a locked-down resource root, and a strict CSP", async () => {
    const { panel } = await openBrowse();
    expect(panel.viewType).toBe("gitext.browse");
    expect(panel.options).toMatchObject({ enableScripts: true, retainContextWhenHidden: true });
    expect(JSON.stringify(panel.options["localResourceRoots"])).toContain("dist/webview");
    expect(panel.webview.html).toContain("script-src 'nonce-");
    expect(panel.webview.html).not.toContain("unsafe-inline");
    expect(panel.webview.html).toContain("vscode-webview:///ext/dist/webview/index.js");
    expect(panel.webview.html).toContain("vscode-webview:///ext/dist/webview/index.css");
    // A second Browse reveals the same panel instead of opening another
    await fake.state.commands.get("gitext.browse")?.();
    expect(fake.state.panels).toHaveLength(1);
  });

  it("a quiet panel releases the active repository's git logs and index (GITEXT_IDLE_RELEASE_MS), and the next request is served as before", async () => {
    // Scenario: idle release shortened to 300 ms; one page, a quiet second, then the next page
    process.env["GITEXT_IDLE_RELEASE_MS"] = "300";
    const streams = vi.spyOn(RevisionService.prototype, "releaseStreams");
    const index = vi.spyOn(SearchService.prototype, "releaseIndex");
    // The variable and the spies are put back whatever happens
    try {
      const { services } = await openBrowse();
      const first = await services.getRevisions({ ...DEFAULT_REVISION_FILTER, scope: "current", maxCount: 50 });
      streams.mockClear();
      index.mockClear();
      // 1. Quiet past both stages (300 ms for the git logs, three times that for the index): each released once
      await sleep(1400);
      expect([streams.mock.calls.length, index.mock.calls.length]).toEqual([1, 1]);
      // 2. The panel asks again: the same rows, read again
      const again = await services.getRevisions({ ...DEFAULT_REVISION_FILTER, scope: "current", maxCount: 50 });
      expect(again.rows.map((row) => row.id)).toEqual(first.rows.map((row) => row.id));
    } finally {
      delete process.env["GITEXT_IDLE_RELEASE_MS"];
      streams.mockRestore();
      index.mockRestore();
    }
  });

  it("serves the typed services to the webview over postMessage", async () => {
    const { services } = await openBrowse();
    const state = await services.getState();
    expect(state).toMatchObject({
      gitFound: true,
      branch: "main",
      activeRepo: fixture.dir,
      upstream: "origin/main",
      repoState: "clean",
    });
    const page = await services.getRevisions({ ...DEFAULT_REVISION_FILTER, scope: "current", maxCount: 50 });
    expect(page.rows[0]?.subject).toBe("Merge branch 'feature/login'");
    const commit = await services.getCommit(page.rows[1]?.id ?? "");
    expect(commit.subject).toBe("Login form");
  });

  it("refuses non-gitext commands from the webview and runs gitext ones", async () => {
    const { services } = await openBrowse();
    await expect(services.runCommand("workbench.action.reloadWindow")).rejects.toThrow(
      /only gitext\.\* commands/,
    );
    expect(fake.state.executed.some((entry) => entry.id === "workbench.action.reloadWindow")).toBe(false);
    await services.runCommand("gitext.refresh");
    expect(fake.state.executed.some((entry) => entry.id === "gitext.refresh")).toBe(true);
  });

  it("opens VS Code's diff editor with gitext: documents the content provider can serve", async () => {
    const { services } = await openBrowse();
    const page = await services.getRevisions({ ...DEFAULT_REVISION_FILTER, scope: "current", maxCount: 50 });
    const addAuth = page.rows.find((row) => row.subject === "Add auth module");
    const commit = await services.getCommit(addAuth?.id ?? "");
    const login = commit.files.files.find((file) => file.path === "src/auth/login.ts");
    await services.openFile({ kind: "commit", commitId: commit.id, file: login as never });
    const diff = fake.state.executed.find((entry) => entry.id === "vscode.diff");
    expect(diff).toBeDefined();
    const [left, right, title] = diff?.args as [Uri, Uri, string];
    expect(title).toBe(`login.ts (${commit.id.slice(0, 7)}^ ↔ ${commit.id.slice(0, 7)})`);
    const provider = fake.state.contentProviders.get("gitext");
    // An added file has an empty left side and its committed content on the right
    expect(await provider?.provideTextDocumentContent(left)).toBe("");
    expect(await provider?.provideTextDocumentContent(right)).toBe("export const login = () => 1;\n");
  });

  it("opens a working-tree change against the index, with the real file on the right so it stays editable", async () => {
    const { services } = await openBrowse();
    fixture.write("README.md", "# edited\n");
    const changes = await services.getWorkingChanges();
    await services.openFile({ kind: "worktree", file: changes.files[0] as never });
    const [left, right] = fake.state.executed.find((entry) => entry.id === "vscode.diff")?.args as [Uri, Uri];
    expect(await fake.state.contentProviders.get("gitext")?.provideTextDocumentContent(left)).toBe(
      "# demo\n",
    );
    expect(right.scheme).toBe("file");
    expect(right.path).toBe(join(fixture.dir, "README.md"));
  });

  describe("Open File button in the title bar of a commit diff", () => {
    /** Opens the diff of `path` in the commit with this subject and returns its right side, as VS Code hands it to the button. */
    async function openCommitDiff(subject: string, path: string): Promise<Uri> {
      const { services } = await openBrowse();
      const page = await services.getRevisions({ ...DEFAULT_REVISION_FILTER, scope: "current", maxCount: 50 });
      const commit = await services.getCommit(page.rows.find((row) => row.subject === subject)?.id ?? "");
      const changed = commit.files.files.find((file) => file.path === path);
      await services.openFile({ kind: "commit", commitId: commit.id, file: changed as never });
      const [, right] = fake.state.executed.find((entry) => entry.id === "vscode.diff")?.args as [Uri, Uri];
      return right;
    }

    it("opens the working copy of the file the diff shows", async () => {
      const right = await openCommitDiff("Add auth module", "src/auth/login.ts");
      expect(right.scheme).toBe("gitext");
      await fake.state.commands.get("gitext.openFile")?.(right);
      const [open] = fake.state.executed.filter((entry) => entry.id === "vscode.open");
      const [target] = open?.args as [Uri];
      expect(target.scheme).toBe("file");
      expect(target.path).toBe(join(fixture.dir, "src/auth/login.ts"));
    });

    it("says so instead of opening anything when the commit deleted the file", async () => {
      fixture.write("gone.txt", "bye\n");
      fixture.git("add", ".");
      fixture.git("commit", "-q", "-m", "Add gone");
      fixture.git("rm", "-q", "gone.txt");
      fixture.git("commit", "-q", "-m", "Remove gone");
      const right = await openCommitDiff("Remove gone", "gone.txt");
      await fake.state.commands.get("gitext.openFile")?.(right);
      expect(fake.state.executed.some((entry) => entry.id === "vscode.open")).toBe(false);
      expect(fake.state.infoMessages.at(-1)).toMatch(/deleted the file/);
    });

    it("says so when the file is no longer in the working tree", async () => {
      const right = await openCommitDiff("Add auth module", "src/auth/login.ts");
      rmSync(join(fixture.dir, "src/auth/login.ts"));
      await fake.state.commands.get("gitext.openFile")?.(right);
      expect(fake.state.executed.some((entry) => entry.id === "vscode.open")).toBe(false);
      expect(fake.state.infoMessages.at(-1)).toMatch(/src\/auth\/login\.ts does not exist in the working tree/);
    });

    it("reports a path that escapes the repository as GitExt's own error, and opens nothing", async () => {
      await openBrowse();
      const escaping = Uri.from({
        scheme: "gitext",
        path: "/../../etc/passwd",
        query: `repo=${encodeURIComponent(fixture.dir)}&ref=HEAD`,
      });
      await fake.state.commands.get("gitext.openFile")?.(escaping);
      expect(fake.state.executed.some((entry) => entry.id === "vscode.open")).toBe(false);
      expect(fake.state.errorMessages.at(-1)).toMatch(/outside the repository/);
    });
  });

  it("answers an empty document for a path that does not exist at that revision", async () => {
    await openBrowse();
    const missing = Uri.from({
      scheme: "gitext",
      path: "/nope.ts",
      query: `repo=${encodeURIComponent(fixture.dir)}&ref=HEAD`,
    });
    expect(await fake.state.contentProviders.get("gitext")?.provideTextDocumentContent(missing)).toBe("");
  });

  it("pushes state to the webview while a command runs and after it finishes", async () => {
    const { events } = await openBrowse();
    pushFromClone();
    await fake.state.commands.get("gitext.fetch")?.();
    const states = await until(() => {
      const list = events
        .filter((event) => event.name === HOST_EVENTS.stateChanged)
        .map((event) => event.payload as BrowseStateModel);
      // The fetch's result and the end of its busy label are two refreshes: wait for the one after it finished, or the
      // poll can land between them (as it did when the machine was loaded)
      return list.some((state) => state.behind === 1 && state.busy === undefined) ? list : undefined;
    }, "stateChanged with behind=1 once the command finished");
    expect(states.at(-1)).toMatchObject({ behind: 1, busy: undefined });
    expect(fake.state.progressTitles).toContain("GitExt: Fetch");
  });

  function pushFromClone(): void {
    const other = join(fixture.root, "clone2");
    fixture.gitIn(fixture.root, "clone", "-q", fixture.remote, other);
    fixture.gitIn(other, "commit", "-q", "--allow-empty", "-m", "Remote work");
    fixture.gitIn(other, "push", "-q", "origin", "main");
  }

  it("tells the webview to refetch when the repository is refreshed", async () => {
    const { events } = await openBrowse();
    await fake.state.commands.get("gitext.refresh")?.();
    await until(
      () =>
        events.some(
          (event) =>
            event.name === HOST_EVENTS.repoChanged &&
            (event.payload as { historyChanged: boolean }).historyChanged,
        ),
      "repoChanged",
    );
  });

  it("holds repository changes back while the panel is in a background tab and sends one when it is shown again", async () => {
    const { panel, events } = await openBrowse();
    // Let the start-up events settle, then hide the tab
    await new Promise((resolve) => setTimeout(resolve, 700));
    panel.setVisible(false);
    const repoChangedCount = (): number => events.filter((event) => event.name === HOST_EVENTS.repoChanged).length;
    const before = repoChangedCount();
    await fake.state.commands.get("gitext.refresh")?.();
    await fake.state.commands.get("gitext.refresh")?.();
    await new Promise((resolve) => setTimeout(resolve, 700));
    // Nothing reached the page while nobody could see it: it would only have fetched data for nothing
    expect(repoChangedCount()).toBe(before);
    panel.setVisible(true);
    await until(() => repoChangedCount() === before + 1, "the held repoChanged after the panel was shown");
    const last = events.filter((event) => event.name === HOST_EVENTS.repoChanged).at(-1);
    expect((last?.payload as { historyChanged: boolean }).historyChanged).toBe(true);
    // One merged event, not one per refresh
    await new Promise((resolve) => setTimeout(resolve, 300));
    expect(repoChangedCount()).toBe(before + 1);
  });

  it("restores the panel after a window reload through the serializer, but never two", async () => {
    await activate(makeContext());
    await until(() => fake.state.contexts.get("gitext.hasRepo") === true, "hasRepo");
    const serializer = fake.state.serializers.get("gitext.browse");
    const first = (await import("../support/vscode-fake.js")).makePanel("gitext.browse", "GitExt", {});
    await serializer?.deserializeWebviewPanel(first, undefined);
    expect(first.webview.html).toContain('<div id="root"></div>');
    const second = (await import("../support/vscode-fake.js")).makePanel("gitext.browse", "GitExt", {});
    await serializer?.deserializeWebviewPanel(second, undefined);
    expect(second.disposed).toBe(true);
    expect(first.disposed).toBe(false);
  });

  it("tracks the Browse panel focus in a context key for keybindings", async () => {
    const { panel } = await openBrowse();
    expect(fake.state.contexts.get("gitext.browseFocused")).toBe(true);
    panel.setActive(false);
    expect(fake.state.contexts.get("gitext.browseFocused")).toBe(false);
    panel.dispose();
    expect(fake.state.contexts.get("gitext.browseFocused")).toBe(false);
  });
});

describe("commands through VS Code UI", () => {
  it("commits through the real pickers: files, then message, with a progress notification", async () => {
    await activate(makeContext());
    await until(() => fake.state.contexts.get("gitext.hasRepo") === true, "hasRepo");
    fixture.write("a.txt", "a\n");
    fake.state.quickPickAnswers.push([{ label: "a.txt", value: "a.txt" }]);
    fake.state.inputAnswers.push("Add a");
    await fake.state.commands.get("gitext.commit")?.();
    expect(fixture.git("log", "-1", "--format=%s")).toBe("Add a");
    expect(fake.state.progressTitles).toContain("GitExt: Commit");
    // The picker preselected the new file (nothing was staged)
    const call = fake.state.quickPickCalls[0];
    expect(call?.options?.["canPickMany"]).toBe(true);
    expect(JSON.stringify(call?.items)).toContain("a.txt");
  });

  it("asks a modal confirmation before a hard reset and passes the commit from the webview context menu", async () => {
    await activate(makeContext());
    await until(() => fake.state.contexts.get("gitext.hasRepo") === true, "hasRepo");
    const target = fixture.git("rev-parse", "HEAD~1");
    fake.state.quickPickAnswers.push({ label: "Hard", value: "hard" });
    fake.state.warningAnswers.push("Hard Reset");
    await fake.state.commands.get("gitext.resetCurrentBranch")?.({
      webviewSection: "grid.commit",
      id: target,
    });
    expect(fake.state.warningMessages[0]).toMatchObject({
      message: expect.stringContaining("Hard reset"),
      options: expect.objectContaining({ modal: true }),
    });
    expect(fixture.git("rev-parse", "HEAD")).toBe(target);
  });

  it("copies the hash from the context menu", async () => {
    await activate(makeContext());
    await fake.state.commands.get("gitext.copyCommitHash")?.({ id: "abc1234" });
    expect(fake.state.clipboard).toBe("abc1234");
  });

  it("selects the active repository from the tree click and opens Browse", async () => {
    await activate(makeContext());
    await until(() => fake.state.contexts.get("gitext.hasRepo") === true, "hasRepo");
    await fake.state.commands.get("gitext.selectActiveRepository")?.(fixture.dir);
    expect(fake.state.panels).toHaveLength(1);
  });

  it("opens Browse on the repository of the Source Control row whose GitExt button was clicked", async () => {
    await activate(makeContext());
    await until(() => fake.state.contexts.get("gitext.hasRepo") === true, "hasRepo");
    // VS Code passes the row's `SourceControl`; its root may be spelled with a trailing separator
    await fake.state.commands.get("gitext.browseRepository")?.({ rootUri: Uri.file(`${fixture.dir}/`) });
    expect(fake.state.panels).toHaveLength(1);
    const { services } = connectWebview(fake.state.panels[0] as FakePanel);
    expect((await services.getState()).activeRepo).toBe(fixture.dir);
  });
});
