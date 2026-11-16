// Repositories and the Browse panel as the host sees them: the active repository, one panel per window, settings that change the list, and Source Control.
import assert from "node:assert/strict";
import { activate, browseTabs, closeAll, demo, scripts, setSetting, until, untilState, vscode } from "./helpers.mjs";

describe("repositories and Browse", () => {
  afterEach(async () => {
    await closeAll();
    // Every test leaves the first repository active and the settings at their defaults
    const api = await activate();
    await vscode.commands.executeCommand("gitext.selectActiveRepository", demo);
    for (const key of ["repositoryScanMaxDepth", "repositoryScanIgnoredFolders", "statusBar.enabled", "showAllRepositoriesInSourceControl"]) await setSetting(`gitext.${key}`, undefined);
    await closeAll();
    await until(() => api.repositories().length === 2 && api.activeRepository() === demo && !api.browseOpen(), "the starting state");
  });

  it("[active repository] choosing another one makes it active and updates the model, the status bar and the context keys, and opens Browse", async () => {
    // Scenario: the command the Repositories view's rows run
    const api = await activate();
    await vscode.commands.executeCommand("gitext.selectActiveRepository", scripts);
    const state = await untilState(api, (s) => s.activeRepo === scripts, "scripts-repo to become active");
    assert.equal(state.branch, "main");
    assert.equal(api.statusBar().branch, "$(git-branch) scripts-repo · main");
    assert.equal(api.contextKeys()["gitext.hasRepo"], true);
    assert.equal(api.browseOpen(), true, "choosing a repository also shows its history");
    assert.equal(browseTabs().length, 1);
  });

  it("[one panel] a second Browse reveals the same tab, and closing it leaves none", async () => {
    // Scenario: Browse twice, then close
    const api = await activate();
    await vscode.commands.executeCommand("gitext.browse");
    await until(() => browseTabs().length === 1, "the Browse tab");
    await vscode.commands.executeCommand("gitext.browse");
    await new Promise((resolve) => setTimeout(resolve, 400));
    assert.equal(browseTabs().length, 1, "a second Browse opened a second tab");
    assert.equal(api.browseOpen(), true);
    await closeAll();
    await until(() => !api.browseOpen() && browseTabs().length === 0, "the panel to go away");
    // Opened again, it is a new panel
    await vscode.commands.executeCommand("gitext.browse");
    await until(() => browseTabs().length === 1 && api.browseOpen(), "Browse to open again");
  });

  it("[Source Control button] Browse given a repository's root (what the Source Control button passes) opens on that repository", async () => {
    // Scenario: `gitext.browseRepository` receives the `SourceControl` of a row, whose rootUri is the repository
    const api = await activate();
    await vscode.commands.executeCommand("gitext.browseRepository", { rootUri: vscode.Uri.file(scripts) });
    await untilState(api, (s) => s.activeRepo === scripts, "scripts-repo to become active");
    // A trailing separator (VS Code spells some roots that way) still finds the same repository instead of adding another
    await vscode.commands.executeCommand("gitext.browseRepository", { rootUri: vscode.Uri.file(`${demo}/`) });
    await untilState(api, (s) => s.activeRepo === demo, "demo-repo to become active");
    assert.equal(api.repositories().length, 2, "a repository was listed twice");
  });

  it("[terminal button] Open in Terminal starts a terminal in the root of the active repository, and follows the active repository", async () => {
    // Scenario: the Repositories view's terminal button runs `gitext.openTerminal`; scripts-repo is two folders below the workspace folder, so its root is not where a plain terminal starts
    const api = await activate();
    const before = new Set(vscode.window.terminals);
    try {
      // Each repository in turn: the terminal's start folder is that repository's root
      for (const root of [scripts, demo]) {
        await vscode.commands.executeCommand("gitext.selectActiveRepository", root);
        await untilState(api, (s) => s.activeRepo === root, `${root} to become active`);
        const known = new Set(vscode.window.terminals);
        await vscode.commands.executeCommand("gitext.openTerminal");
        const opened = await until(() => vscode.window.terminals.find((terminal) => !known.has(terminal)), "a terminal to open");
        assert.equal(String(opened.creationOptions.cwd), root);
        assert.equal(opened.name, "GitExt");
      }
    } finally {
      // The test leaves no shell running
      for (const terminal of vscode.window.terminals) {
        // Only the terminals this test opened
        if (!before.has(terminal)) terminal.dispose();
      }
    }
  });

  it("[settings] the scan depth and the ignored folders change the repository list, live", async () => {
    // Scenario: scripts-repo is two folders deep
    const api = await activate();
    await setSetting("gitext.repositoryScanMaxDepth", 1);
    await until(() => api.repositories().map((r) => r.name).join() === "demo-repo", "depth 1 to drop the deep repository");
    await setSetting("gitext.repositoryScanMaxDepth", 5);
    await until(() => api.repositories().length === 2, "the deep repository to come back");
    await setSetting("gitext.repositoryScanIgnoredFolders", ["tools"]);
    await until(() => api.repositories().map((r) => r.name).join() === "demo-repo", "the ignored folder's repository to drop");
  });

  it("[settings] the status bar item follows gitext.statusBar.enabled, live", async () => {
    // Scenario: switch it off and on
    const api = await activate();
    assert.ok(api.statusBar().branch, "no status bar item at the start");
    await setSetting("gitext.statusBar.enabled", false);
    await until(() => api.statusBar().branch === undefined, "the item to hide");
    await setSetting("gitext.statusBar.enabled", true);
    await until(() => api.statusBar().branch !== undefined, "the item to come back");
  });
});
