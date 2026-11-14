// The first end-to-end spec: VS Code starts with the extension, the repositories of the workspace are found, Browse opens in a webview tab
// and draws the history of the active repository, and the status bar says which branch is checked out.
import { check, extensionState, git, openBrowse, repos, rowIds, shot, statusBarText, suite, test, until } from "../lib/harness.mjs";

await suite("smoke", {}, async () => {
  await test("the extension finds the repositories of the workspace, the nested one included, and makes the first the active one", async () => {
    // Scenario: the workspace holds demo-repo and tools/scripts-repo (two folders deep)
    const state = await extensionState();
    const found = state.repositories.map((r) => r.name);
    check(JSON.stringify(found) === JSON.stringify(["demo-repo", "scripts-repo"]), `found ${found.join(", ")}`);
    check(state.active === repos().demo, `active repository is ${state.active}`);
    check(state.contextKeys["gitext.hasRepo"] === true && state.contextKeys["gitext.repoCount"] === 2, "the context keys do not say there are two repositories");
  });

  await test("Browse opens as a tab and lists the commits of the demo repository, newest first", async () => {
    // Scenario: the command `GitExt: Browse` creates the webview panel; the grid shows every commit of main
    const frame = await openBrowse();
    const ids = await rowIds(frame);
    // (the grid reads history in topological order, as the original does: a merge's side branch is listed together)
    const log = git(repos().demo, "log", "--topo-order", "--format=%H", "main").split("\n");
    // The grid may lead with working-tree rows; the commits that follow are exactly the log
    const commits = ids.filter((id) => id !== "index" && id !== "worktree");
    check(JSON.stringify(commits) === JSON.stringify(log.slice(0, commits.length)) && commits.length >= 4, `rows ${commits.length}, log ${log.length}`);
    check((await extensionState()).browseOpen, "the extension does not report an open Browse panel");
    await shot("smoke-browse");
  });

  await test("the status bar shows the checked-out branch of the active repository", async () => {
    // Scenario: demo-repo is on main and in sync with origin; with two repositories the item names the repository too
    await until(async () => (await statusBarText()).includes("main"), "the branch in the status bar");
    const items = (await extensionState()).statusBar;
    check(items.branch === "$(git-branch) demo-repo · main", `the host's item reads "${items.branch}"`);
    check((await statusBarText()).includes("demo-repo · main"), "the real status bar does not show the item");
  });
});
