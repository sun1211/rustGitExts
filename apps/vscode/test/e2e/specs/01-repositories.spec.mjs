// Repositories (plan V1-04, V2-01, V2-10): discovery in a multi-repository workspace, the Repositories view, the active repository, opening a repository by hand,
// settings that change the list live, and the screens of a window with no repository or no git.
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { browseFrame, byId, check, click, closeAllEditors, emptyFolder, extensionState, git, page, paletteCommand, pickFolder, quickInputOpen, quickInputRows, quickInputTitle, repos, rowIds, runCommandId, setUserSettings, shot, statusBarText, suite, test, until, untilFocusSettled, untilState, waitForNotification, waitForQuickPick, writeIn } from "../lib/harness.mjs";

/**
 * The GitExt Repositories pane inside the Source Control sidebar. Source Control's own panes (Changes, Repositories, Graph) and their welcome
 * texts share that sidebar, so every selector below is scoped to this pane.
 */
const repositoriesPane = () => page().locator(".sidebar .pane", { has: page().locator(".pane-header", { hasText: "GitExt Repositories" }) });

/** Reveals the view: VS Code registers `<view id>.focus` for every view, which opens Source Control, expands the pane and focuses it. */
const showRepositoriesView = () => runCommandId("gitext.repositories.focus");

/** The rows of the Repositories view as `{ name, active }` (what a user reads in the sidebar). */
const treeRows = () => page().evaluate(() => {
  // Keep only the GitExt pane (found by its header), then read its tree rows
  const panes = [...document.querySelectorAll(".sidebar .pane")].filter((pane) => (pane.querySelector(".pane-header")?.textContent ?? "").includes("GitExt Repositories"));
  return panes.flatMap((pane) => [...pane.querySelectorAll(".monaco-list-row[role='treeitem']")]).map((row) => {
    const text = row.textContent ?? "";
    return { name: text.replace(/active$/, ""), active: text.endsWith("active"), path: row.getAttribute("aria-label") ?? "" };
  });
});

/** The hashes of a repository's commits in the order the grid lists them. */
const commitsOf = (repo) => git(repo, "log", "--topo-order", "--format=%H", "--all").split("\n");

/** The commit rows of the Browse grid (without the working-tree rows). */
const commitRows = async (frame) => (await rowIds(frame)).filter((id) => id !== "index" && id !== "worktree");

await suite("repositories", {}, async () => {
  await test("the Repositories view lists every repository with the active one marked, and choosing a row makes it active and opens Browse on it", async () => {
    // Scenario: open the GitExt Repositories view in Source Control; click the second row
    await showRepositoriesView();
    await until(async () => (await treeRows()).length === 2, "two rows in the Repositories view");
    let rows = await treeRows();
    check(rows[0].name === "demo-repo" && rows[0].active && rows[1].name === "scripts-repo" && !rows[1].active, JSON.stringify(rows));
    // The row's tooltip is the full path
    check(rows[1].path === repos().scripts, `the second row's path is ${rows[1].path}`);
    await repositoriesPane().locator(".monaco-list-row[role='treeitem']", { hasText: "scripts-repo" }).click();
    const state = await untilState((s) => s.activeRepo === repos().scripts, "scripts-repo to become active");
    check(state.browseOpen, "choosing a repository did not open Browse");
    const frame = await browseFrame();
    // A panel that was just revealed takes the keyboard a moment later (or leaves it in the tree); a palette opened before that would be closed by it
    await untilFocusSettled();
    // The grid now shows that repository's history, and the toolbar its name
    await until(async () => (await commitRows(frame)).join() === commitsOf(repos().scripts).join(), "the history of scripts-repo in the grid");
    check(((await byId(frame, "branch-pill").textContent()) ?? "").includes("main"), "the toolbar does not show the branch");
    rows = await treeRows();
    check(rows[1].active && !rows[0].active, `the tree did not move the marker: ${JSON.stringify(rows)}`);
    await shot("repositories-tree");
  });

  await test("Select Active Repository… from the palette lists the repositories with their folders, and the status bar follows the choice", async () => {
    // Scenario: scripts-repo is active; switch back to demo-repo through the quick pick
    await paletteCommand("GitExt: Select Active Repository");
    const labels = await waitForQuickPick("Select active repository");
    check(labels.length === 2 && labels.some((l) => l.includes("demo-repo") && l.includes(repos().demo)), `quick pick rows: ${labels.join(" | ")}`);
    await page().keyboard.type("demo");
    await page().waitForTimeout(300);
    await page().keyboard.press("Enter");
    await untilState((s) => s.activeRepo === repos().demo, "demo-repo to become active again");
    await until(async () => (await statusBarText()).includes("demo-repo · main"), "the status bar to name demo-repo again");
    const frame = await browseFrame();
    await until(async () => (await commitRows(frame)).join() === commitsOf(repos().demo).join(), "the history of demo-repo in the grid");
  });

  await test("the active repository's commits stay in step when it changes: the context keys follow the model", async () => {
    // Scenario: the keys the manifest's `when` clauses read are set for the active repository
    const { contextKeys } = await extensionState();
    check(contextKeys["gitext.gitFound"] === true && contextKeys["gitext.hasRepo"] === true, JSON.stringify(contextKeys));
    check(contextKeys["gitext.repoState"] === "clean" && contextKeys["gitext.hasConflicts"] === false && contextKeys["gitext.hasStash"] === false, JSON.stringify(contextKeys));
    check(contextKeys["gitext.isDetached"] === false, "isDetached is not false on main");
  });

  await test("Open Repository… takes a folder in VS Code's picker: a folder of repositories offers them in a multi-select, and a folder with none is refused", async () => {
    // Scenario: <work>/projects holds two repositories outside the workspace; only one is kept. Then a plain folder
    const projects = join(repos().root, "projects");
    for (const name of ["alpha", "beta"]) {
      const repo = join(projects, name);
      mkdirSync(repo, { recursive: true });
      git(repo, "init", "-q", "-b", "main");
      writeIn(repo, "a.txt", `${name}\n`);
      git(repo, "add", ".");
      git(repo, "-c", "user.name=T", "-c", "user.email=t@example.com", "commit", "-q", "-m", `First ${name} commit`);
    }
    const plain = join(repos().root, "plain-folder");
    mkdirSync(plain, { recursive: true });

    await closeAllEditors();
    await paletteCommand("GitExt: Open Repository");
    await until(quickInputOpen, "the folder picker");
    await pickFolder(projects);
    // The folder is not a repository but holds two: they are offered, all selected
    await until(async () => (await quickInputTitle()).includes("Open repositories"), "the multi-select of repositories");
    const offered = await quickInputRows();
    check(offered.length === 2 && offered[0].startsWith("alpha") && offered[1].startsWith("beta"), `offered: ${offered.join(" | ")}`);
    // Leave beta out: click its row, then OK
    await page().locator(".quick-input-list .monaco-list-row", { hasText: "beta" }).click();
    await page().locator(".quick-input-widget").getByRole("button", { name: "OK" }).click();
    const alpha = join(projects, "alpha");
    const opened = await untilState((s) => s.activeRepo === alpha, "alpha to become active", 30000);
    check(opened.repositories.length === 3 && opened.repositories.some((r) => r.name === "alpha"), `repositories: ${opened.repositories.map((r) => r.name).join()}`);
    check(!opened.repositories.some((r) => r.name === "beta"), "the unchecked repository was opened");
    check(opened.browseOpen, "Browse did not open on the new repository");
    const frame = await browseFrame();
    await until(async () => (await commitRows(frame)).join() === commitsOf(alpha).join(), "alpha's history in the grid");

    // A folder with no repository inside: an error, and nothing else changes
    await paletteCommand("GitExt: Open Repository");
    await until(quickInputOpen, "the folder picker again");
    await pickFolder(plain);
    await waitForNotification("is not a git repository");
    check((await extensionState()).active === alpha, "a refused folder changed the active repository");
    await closeAllEditors();
  });

  await test("a repository opened by hand stays in the list when discovery runs again", async () => {
    // Scenario: a setting change re-runs discovery; the repository opened by hand is not dropped
    const before = (await extensionState()).repositories.map((r) => r.name);
    check(before.includes("alpha"), `list before: ${before.join(", ")}`);
    await setUserSettings({ "gitext.repositoryScanMaxDepth": 4 });
    try {
      await page().waitForTimeout(1200);
      const after = (await extensionState()).repositories.map((r) => r.name);
      check(after.includes("alpha") && after.includes("demo-repo"), `list after: ${after.join(", ")}`);
    } finally {
      await setUserSettings({ "gitext.repositoryScanMaxDepth": 5 });
    }
  });
});

await suite("settings that change the list", {}, async () => {
  await test("the scan depth and the ignored folders change the repository list live", async () => {
    // Scenario: scripts-repo is two folders deep; depth 1 leaves it out, and so does ignoring `tools`
    const names = async () => (await extensionState()).repositories.map((r) => r.name).join();
    check((await names()) === "demo-repo,scripts-repo", await names());
    try {
      await setUserSettings({ "gitext.repositoryScanMaxDepth": 1 });
      await until(async () => (await names()) === "demo-repo", "the deep repository to leave the list with depth 1", 15000);
      await setUserSettings({ "gitext.repositoryScanMaxDepth": 5 });
      await until(async () => (await names()) === "demo-repo,scripts-repo", "the deep repository to come back", 15000);
      await setUserSettings({ "gitext.repositoryScanIgnoredFolders": ["tools"] });
      await until(async () => (await names()) === "demo-repo", "the ignored folder's repository to leave the list", 15000);
    } finally {
      // The next test starts from the defaults even when this one failed half way
      await setUserSettings({ "gitext.repositoryScanMaxDepth": 5, "gitext.repositoryScanIgnoredFolders": ["node_modules"] });
    }
    await until(async () => (await names()) === "demo-repo,scripts-repo", "the repository to come back", 15000);
  });

  await test("the status bar item can be switched off and on in the settings, live", async () => {
    // Scenario: gitext.statusBar.enabled
    check((await extensionState()).statusBar.branch !== undefined, "no status bar item at the start");
    try {
      await setUserSettings({ "gitext.statusBar.enabled": false });
      await until(async () => (await extensionState()).statusBar.branch === undefined, "the item to hide");
      await until(async () => !(await statusBarText()).includes("demo-repo · main"), "the real status bar to lose the item");
    } finally {
      await setUserSettings({ "gitext.statusBar.enabled": true });
    }
    await until(async () => (await statusBarText()).includes("demo-repo · main"), "the item to come back");
  });
});

await suite("a window with no repository", { folder: emptyFolder() }, async () => {
  await test("the Repositories view explains that there is no repository and offers to open one", async () => {
    // Scenario: the folder holds a single text file
    const state = await extensionState();
    check(state.repositories.length === 0 && state.active === undefined, "a repository was found in a plain folder");
    check(state.contextKeys["gitext.hasRepo"] === false && state.contextKeys["gitext.gitFound"] === true, JSON.stringify(state.contextKeys));
    check(state.statusBar.branch === undefined, "a status bar item shows without a repository");
    await showRepositoriesView();
    // The welcome text is read inside the GitExt pane: Source Control's own "no repository" welcome text is in the same sidebar
    await until(async () => ((await repositoriesPane().locator(".welcome-view-content").textContent().catch(() => "")) ?? "").includes("No git repository was found in this workspace."), "the welcome text");
    check(await repositoriesPane().locator(".welcome-view-content a, .welcome-view-content .monaco-button", { hasText: "Open repository" }).count() > 0, "no Open repository link");
    await shot("no-repository-welcome");
  });

  await test("Browse says there is no repository, and its button starts the folder picker", async () => {
    // Scenario: the panel opens anyway (it is how a user finds the button)
    await runCommandId("gitext.browse");
    const frame = await browseFrame();
    await until(async () => ((await frame.locator(".vsc-root").textContent()) ?? "").includes("No git repository"), "the empty screen");
    await frame.getByRole("button", { name: "Open Repository…" }).waitFor();
    await click(frame.getByRole("button", { name: "Open Repository…" }));
    await until(quickInputOpen, "the folder picker to open from the button");
    await page().keyboard.press("Escape");
    await until(async () => !(await quickInputOpen()), "the picker to close");
    check((await extensionState()).repositories.length === 0, "cancelling the picker added a repository");
    await closeAllEditors();
  });

  await test("a command that needs a repository says so instead of failing silently", async () => {
    // Scenario: Fetch with nothing open
    await runCommandId("notifications.clearAll");
    await runCommandId("gitext.fetch");
    await waitForNotification("open a git repository first");
    await runCommandId("notifications.clearAll");
  });
});

await suite("git is not installed", { settings: { "gitext.git.path": "/definitely/not/git" }, waitReady: false, keepNotifications: true }, async () => {
  await test("the extension says git was not found, in the view, in a message and on the Browse screen, and the commands keep working", async () => {
    // Scenario: the configured git path is not a git
    await until(async () => (await extensionState()).contextKeys["gitext.gitFound"] === false, "gitFound to be false");
    await waitForNotification("not a working git executable");
    await showRepositoriesView();
    // Read inside the GitExt pane, so Source Control's own welcome text cannot satisfy the check
    await until(async () => ((await repositoriesPane().locator(".welcome-view-content").textContent().catch(() => "")) ?? "").includes("git was not found"), "the welcome text");
    await runCommandId("gitext.browse");
    const frame = await browseFrame();
    await until(async () => ((await frame.locator(".vsc-root").textContent()) ?? "").includes("git was not found"), "the Browse screen");
    // The screen's button opens the settings on the git path
    await click(frame.getByRole("button", { name: "Open settings" }));
    await until(async () => (await page().locator(".settings-editor").count()) > 0, "the Settings editor");
    await shot("git-not-found");
    await closeAllEditors();
    // A command still answers, in words
    await runCommandId("notifications.clearAll");
    await runCommandId("gitext.fetch");
    await waitForNotification("open a git repository first");
    check(!(await extensionState()).log.some((l) => l.includes("password")), "the log mentions a password");
  });
});
