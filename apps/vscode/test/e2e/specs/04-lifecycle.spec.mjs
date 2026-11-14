// The window's life (plan V1-06, V3-10): Browse follows the repository without being asked, a tab in the background catches up when it is shown, a reload
// of the window brings the panel back as it was, and a window can open Browse by itself.
import { browseFrame, byId, check, click, closeAllEditors, commitFile, extensionState, fireControl, git, openBrowse, page, quickOpen, repos, restoreDemo, rowIds, rowOf, runCommandId, selectedRowIds, setUserSettings, shot, startCommand, statusBarText, suite, test, until, untilState, writeIn, launch, quit, relaunch } from "../lib/harness.mjs";

const demo = () => repos().demo;
const commitsIn = async (frame) => (await rowIds(frame)).filter((id) => id !== "index" && id !== "worktree");
const commitOf = (subject) => git(demo(), "log", "--all", "--format=%H", `--grep=^${subject}`).split("\n")[0];

await suite("lifecycle", {}, async () => {
  let frame;
  await test("Browse shows a commit made in a terminal, and selects it as the new HEAD, without a click", async () => {
    // Scenario: Browse is open; `git commit` runs in another terminal
    frame = await openBrowse();
    const before = await commitsIn(frame);
    const id = commitFile(demo(), "terminal.txt", "from a terminal\n", "Commit from a terminal", 12);
    await until(async () => (await commitsIn(frame))[0] === id, "the new commit at the top of the grid", 30000);
    check((await commitsIn(frame)).length === before.length + 1, "the grid lost or doubled commits");
    // The pointer follows HEAD: the new commit is the selected one (the person had not picked anything else)
    await until(async () => (await selectedRowIds(frame)).join() === id, "the new HEAD to be selected");
    // The Push button counts it
    await until(async () => ((await byId(frame, "fetch-button").locator("xpath=..").textContent()) ?? "").length > 0 && (await frame.getByRole("button", { name: /Push/ }).textContent())?.includes("1"), "the Push button to count one commit");
    restoreDemo();
    await until(async () => !(await commitsIn(frame)).includes(id), "the commit to leave the grid after a reset");
  });

  await test("an edit in the working tree adds the Uncommitted changes row, and undoing it removes the row", async () => {
    // Scenario: edit a tracked file, then restore it
    await rowIds(frame);
    writeIn(demo(), "README.md", "# demo, edited in the terminal\n");
    await rowOf(frame, "worktree").waitFor({ timeout: 20000 });
    check(((await rowOf(frame, "worktree").textContent()) ?? "").includes("1 file"), "the row does not count one file");
    git(demo(), "checkout", "--", "README.md");
    await until(async () => (await rowOf(frame, "worktree").count()) === 0, "the row to go");
    await until(async () => ((await frame.getByRole("button", { name: /Commit/ }).first().textContent()) ?? "").trim().length > 0, "the toolbar to settle");
  });

  await test("a Browse tab in the background catches up when it is shown again", async () => {
    // Scenario: another editor comes to the front, a commit happens, and the Browse tab is clicked
    await quickOpen("README.md");
    await until(async () => (await page().locator(".editor-instance .monaco-editor").count()) > 0, "the text editor in front");
    // The panel is hidden: the page is not asked to read anything meanwhile
    const id = commitFile(demo(), "background.txt", "while hidden\n", "Commit while Browse was in the background", 13);
    await untilState((s) => s.ahead === 1, "the host to notice the commit");
    await page().locator(".tabs-container .tab", { hasText: "GitExt" }).click();
    frame = await browseFrame();
    await until(async () => (await commitsIn(frame))[0] === id, "the commit to be in the grid once the tab is shown", 30000);
    await closeAllEditors();
    restoreDemo();
    await untilState((s) => s.ahead === 0, "the demo repository to read clean");
  });

  await test("reloading the window brings the Browse tab back with the repository and the filter the person had", async () => {
    // Scenario: choose scripts-repo, pick its older commit, type a filter; reload the window
    await runCommandId("gitext.selectActiveRepository", repos().scripts);
    await untilState((s) => s.activeRepo === repos().scripts, "scripts-repo");
    frame = await browseFrame();
    const older = git(repos().scripts, "log", "--format=%H", "--grep=^Add build script");
    await until(async () => (await commitsIn(frame)).includes(older), "scripts-repo's history");
    await click(rowOf(frame, older));
    await until(async () => (await selectedRowIds(frame)).join() === older, "the older commit selected");
    await click(byId(frame, "toolbar-search"));
    await page().keyboard.type("script");
    await until(async () => (await commitsIn(frame)).length === 2, "both commits match");
    await page().waitForTimeout(600);
    // The host ends with the window, so the request is not waited for
    fireControl("command", { id: "workbench.action.reloadWindow" });
    await page().waitForTimeout(2500);
    await page().waitForSelector(".monaco-workbench", { timeout: 60000 });
    await until(async () => { try { return Boolean((await extensionState()).repositories.length); } catch { return false; } }, "the extension to be back", 60000);
    const state = await extensionState();
    check(state.active === repos().scripts, `the active repository after the reload is ${state.active}`);
    // The panel is deserialised: its frame is back, and holds what the person had
    frame = await browseFrame(60000);
    await until(async () => (await byId(frame, "toolbar-search").inputValue().catch(() => "")) === "script", "the filter text to be restored", 40000);
    // The selection is not asserted: the grid's jump to the checked-out commit runs when a repository opens, and after a reload it replaces the commit the person
    // had picked (see the handoff note's findings). What is asserted is what the plan names as certain: the panel, the repository and the filter
    const picked = await until(async () => { const ids = await selectedRowIds(frame); return ids.length ? ids : undefined; }, "a commit to be selected after the reload", 30000);
    console.log(`   (after the reload the grid selects ${picked.map((id) => id.slice(0, 7))}; the person had picked ${older.slice(0, 7)})`);
    check((await extensionState()).browseOpen, "the host does not know about the restored panel");
    await shot("lifecycle-restored");
    await runCommandId("gitext.selectActiveRepository", demo());
    await untilState((s) => s.activeRepo === demo(), "demo-repo again");
    await closeAllEditors();
  });

  await test("closing the Browse tab and running Browse again opens one new panel", async () => {
    // Scenario: close, reopen
    await closeAllEditors();
    await until(async () => !(await extensionState()).browseOpen, "the host to know the panel is gone");
    frame = await openBrowse();
    check((await page().locator(".tabs-container .tab", { hasText: "GitExt" }).count()) === 1, "more than one Browse tab");
    check((await extensionState()).browseOpen, "the host does not know about the new panel");
    await closeAllEditors();
  });
});

await suite("open on startup", { settings: { "gitext.browse.openOnStartup": true }, waitReady: true }, async () => {
  await test("with gitext.browse.openOnStartup the panel is open as soon as a repository is found, with no command run", async () => {
    // Scenario: the window starts with the setting on
    const state = await until(async () => { const s = await extensionState(); return s.browseOpen ? s : undefined; }, "the panel to open by itself", 30000);
    check(state.repositories.length === 2, "the repositories were not found");
    const frame = await browseFrame();
    await byId(frame, "grid-scroll").locator("[data-testid^='row-']").first().waitFor({ timeout: 30000 });
    check((await page().locator(".tabs-container .tab", { hasText: "GitExt" }).count()) === 1, "no Browse tab");
  });
});

await suite("a repository folder opened directly", { folder: repos().demo }, async () => {
  await test("a window opened on a repository's own folder finds that repository, and the status bar names the branch without a repository prefix", async () => {
    // Scenario: `code <repo>`: one repository, at the workspace root
    const state = await extensionState();
    check(state.repositories.length === 1 && state.repositories[0].path === repos().demo, JSON.stringify(state.repositories));
    check(state.contextKeys["gitext.repoCount"] === 1 && state.contextKeys["gitext.hasRepo"] === true, JSON.stringify(state.contextKeys));
    check(state.statusBar.branch === "$(git-branch) main", `the status bar item reads "${state.statusBar.branch}"`);
    await until(async () => (await statusBarText()).includes("main"), "the branch in the status bar");
    const frame = await openBrowse();
    check((await commitsIn(frame)).length === 5, "the history is not complete");
    await closeAllEditors();
  });
});
