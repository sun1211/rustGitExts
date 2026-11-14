// Commands run against the real VS Code and real repositories: what each one does to the repository (checked with git itself), and to the model, the
// status bar and the context keys. Commands that ask the person something (a quick pick, a confirmation) are the end-to-end suite's.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { activate, closeAll, commitFile, demo, git, pushFromAnotherClone, remote, restoreDemo, until, untilState, vscode, work, writeIn } from "./helpers.mjs";

/** The commit a test acts on: the "Add auth module" commit of the demo history. */
const commitByMessage = (message) => git(demo, "log", "--all", "--format=%H", `--grep=^${message}`).split("\n")[0];

describe("commands", () => {
  let api;
  before(async () => { api = await activate(); await vscode.commands.executeCommand("gitext.selectActiveRepository", demo); await closeAll(); });
  afterEach(async () => {
    restoreDemo();
    await closeAll();
    await untilState(api, (s) => s.activeRepo === demo && s.branch === "main" && s.changedCount === 0 && s.ahead === 0 && s.behind === 0 && s.stashCount === 0, "the demo repository to read as clean again");
  });

  it("[checkout] checks a branch out by name, and the model, the status bar and the context keys follow", async () => {
    // Scenario: the toolbar's branch menu passes the name
    await vscode.commands.executeCommand("gitext.checkoutBranch", "feature/login");
    assert.equal(git(demo, "rev-parse", "--abbrev-ref", "HEAD"), "feature/login");
    const state = await untilState(api, (s) => s.branch === "feature/login", "the model to show feature/login");
    assert.equal(state.isDetached, false);
    await until(() => api.statusBar().branch === "$(git-branch) demo-repo · feature/login", "the status bar item");
  });

  it("[checkout] checking a commit out detaches HEAD, and the status bar says so", async () => {
    // Scenario: "Checkout this commit" from a grid row
    const id = commitByMessage("Add auth module");
    await vscode.commands.executeCommand("gitext.checkoutRevision", { id });
    assert.equal(git(demo, "rev-parse", "HEAD"), id);
    const state = await untilState(api, (s) => s.isDetached, "the model to show a detached HEAD");
    assert.equal(state.branch, undefined);
    await until(() => api.statusBar().branch.includes("detached HEAD") && api.contextKeys()["gitext.isDetached"] === true, "the detached status");
  });

  it("[checkout] a command argument that is not a commit id is refused before git sees it", async () => {
    // Scenario: the id comes from a webview: anything but hex is rejected
    const head = git(demo, "rev-parse", "HEAD");
    await vscode.commands.executeCommand("gitext.checkoutRevision", { id: "HEAD; touch pwned" });
    await vscode.commands.executeCommand("gitext.checkoutRevision", { id: "--orphan=x" });
    assert.equal(git(demo, "rev-parse", "HEAD"), head);
    assert.equal(git(demo, "status", "--porcelain"), "");
    assert.equal(git(demo, "rev-parse", "--abbrev-ref", "HEAD"), "main");
  });

  it("[fetch, pull] fetch finds a commit pushed by someone else (one behind), and pull brings it in", async () => {
    // Scenario: another clone pushes to origin/main
    const pushed = pushFromAnotherClone(work, "remote.txt", "Add remote file");
    await vscode.commands.executeCommand("gitext.fetch");
    const behind = await untilState(api, (s) => s.behind === 1, "the model to show one commit behind");
    assert.equal(behind.ahead, 0);
    await until(() => api.statusBar().branch.endsWith("↓1"), "the status bar to show ↓1");
    await vscode.commands.executeCommand("gitext.pull");
    await untilState(api, (s) => s.behind === 0, "the pull to bring the commit in");
    assert.equal(git(demo, "rev-parse", "HEAD"), pushed);
    assert.equal(readFileSync(join(demo, "remote.txt"), "utf8"), "Add remote file\n");
  });

  it("[push] pushes a local commit to the upstream, and the model reads in sync afterwards", async () => {
    // Scenario: one commit ahead, then push
    const local = commitFile(demo, "local.txt", "local\n", "Add local file", 11);
    const ahead = await untilState(api, (s) => s.ahead === 1, "the model to show one commit ahead");
    assert.equal(ahead.behind, 0);
    await vscode.commands.executeCommand("gitext.push");
    await untilState(api, (s) => s.ahead === 0, "the push to finish");
    assert.equal(git(remote, "rev-parse", "main"), local, "the remote does not have the commit");
  });

  it("[stash] stash sets the changes aside and pop brings them back", async () => {
    // Scenario: one modified tracked file
    writeIn(demo, "README.md", "# demo, edited\n");
    await untilState(api, (s) => s.changedCount === 1, "the model to show one changed file");
    await vscode.commands.executeCommand("gitext.stash");
    const stashed = await untilState(api, (s) => s.stashCount === 1 && s.changedCount === 0, "the stash to be taken");
    assert.equal(stashed.changedCount, 0);
    assert.equal(readFileSync(join(demo, "README.md"), "utf8"), "# demo\n");
    await until(() => api.contextKeys()["gitext.hasStash"] === true, "hasStash");
    await vscode.commands.executeCommand("gitext.stashPop");
    await untilState(api, (s) => s.stashCount === 0 && s.changedCount === 1, "the stash to be popped");
    assert.equal(readFileSync(join(demo, "README.md"), "utf8"), "# demo, edited\n");
  });

  it("[stage] stage and unstage act on a working-tree file", async () => {
    // Scenario: the file menu of the working-tree row passes the file
    writeIn(demo, "README.md", "# demo, staged\n");
    await untilState(api, (s) => s.changedCount === 1, "one changed file");
    const file = { path: "README.md", oldPath: undefined, kind: "modified", added: undefined, removed: undefined, isStaged: false };
    await vscode.commands.executeCommand("gitext.stage", { fileTarget: { kind: "worktree", file } });
    await untilState(api, (s) => s.stagedCount === 1, "the file to be staged");
    assert.equal(git(demo, "diff", "--cached", "--name-only"), "README.md");
    await vscode.commands.executeCommand("gitext.unstage", { fileTarget: { kind: "worktree", file: { ...file, isStaged: true } } });
    await untilState(api, (s) => s.stagedCount === 0 && s.unstagedCount === 1, "the file to be unstaged");
    assert.equal(git(demo, "diff", "--cached", "--name-only"), "");
  });

  it("[copy] the copy commands put the commit's hash, short hash, subject and message on the clipboard", async () => {
    // Scenario: "Copy" submenu of a grid row
    const id = commitByMessage("Add auth module");
    await vscode.env.clipboard.writeText("");
    await vscode.commands.executeCommand("gitext.copyCommitHash", { id });
    assert.equal(await vscode.env.clipboard.readText(), id);
    await vscode.commands.executeCommand("gitext.copyShortHash", { id });
    assert.ok(id.startsWith(await vscode.env.clipboard.readText()) && (await vscode.env.clipboard.readText()).length >= 7);
    await vscode.commands.executeCommand("gitext.copyCommitSubject", { id });
    assert.equal(await vscode.env.clipboard.readText(), "Add auth module");
    await vscode.commands.executeCommand("gitext.copyCommitMessage", { id });
    assert.ok((await vscode.env.clipboard.readText()).startsWith("Add auth module"));
  });

  it("[invalid id] every commit command refuses an id that is not a commit before it asks anything, and changes nothing", async () => {
    // Scenario: the id of a context menu comes from a webview. (Without an id a command acts on the grid's selection, which a Browse panel sets to the HEAD
    // row as soon as it has drawn: so the refusal is tested with an id that is present and wrong, and can never reach a prompt)
    const head = git(demo, "rev-parse", "HEAD");
    const branches = git(demo, "branch", "--list");
    for (const command of ["createBranchAt", "createTagAt", "checkoutRevision", "cherryPick", "revert", "resetCurrentBranch"]) {
      await vscode.commands.executeCommand(`gitext.${command}`, { id: "not-a-commit" });
    }
    assert.equal(git(demo, "rev-parse", "HEAD"), head);
    assert.equal(git(demo, "branch", "--list"), branches);
    assert.equal(git(demo, "tag", "--list"), "v1.0.0");
    assert.equal(git(demo, "status", "--porcelain"), "");
  });
});
