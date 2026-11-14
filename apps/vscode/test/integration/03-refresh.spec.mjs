// The host follows the repository without being asked: a commit made in a terminal, an edited file, a merge that stops on a conflict. The model behind the
// views, the status bar and the context keys all change by themselves, within a moment.
import assert from "node:assert/strict";
import { activate, closeAll, commitFile, demo, git, gitAt, restoreDemo, scripts, until, untilState, vscode, writeIn } from "./helpers.mjs";

describe("refresh on external changes", () => {
  let api;
  before(async () => { api = await activate(); await vscode.commands.executeCommand("gitext.selectActiveRepository", demo); await closeAll(); });
  afterEach(async () => {
    restoreDemo();
    await closeAll();
    await untilState(api, (s) => s.activeRepo === demo && s.changedCount === 0 && s.ahead === 0 && s.repoState === "clean" && !s.hasConflicts, "the demo repository to read as clean again");
  });

  it("[commit] a commit made outside VS Code shows as one commit ahead, in the model and the status bar", async () => {
    // Scenario: `git commit` in a terminal
    commitFile(demo, "terminal.txt", "from a terminal\n", "Commit from a terminal", 12);
    const state = await untilState(api, (s) => s.ahead === 1, "the model to show one commit ahead");
    assert.equal(state.behind, 0);
    await until(() => api.statusBar().branch === "$(git-branch) demo-repo · main ↑1", "the status bar to show ↑1");
  });

  it("[work tree] an edited file, a new file and a staged file are counted, and a save changes the work state only", async () => {
    // Scenario: edit one tracked file, add one untracked, stage a third
    writeIn(demo, "README.md", "# demo, edited\n");
    writeIn(demo, "new.txt", "new\n");
    writeIn(demo, "staged.txt", "staged\n");
    git(demo, "add", "staged.txt");
    const state = await untilState(api, (s) => s.changedCount === 3, "three changed files");
    assert.equal(state.stagedCount, 1);
    assert.equal(state.unstagedCount, 2);
    // The branch and tracking did not need a re-read, and are unchanged
    assert.equal(state.branch, "main");
    assert.equal(state.ahead, 0);
  });

  it("[conflict] a merge that stops on a conflict shows the operation in the status bar and the context keys, and aborting clears them", async () => {
    // Scenario: main and a side branch both change README.md; merging the side branch stops
    git(demo, "checkout", "-q", "-b", "side");
    commitFile(demo, "README.md", "# side\n", "Side change", 13);
    git(demo, "checkout", "-q", "main");
    commitFile(demo, "README.md", "# main\n", "Main change", 14);
    await untilState(api, (s) => s.ahead === 1, "the main commit to be counted");
    // (git exits non-zero when a merge stops on a conflict)
    assert.throws(() => git(demo, "merge", "side"));
    const state = await untilState(api, (s) => s.hasConflicts, "the model to show the conflict");
    assert.equal(state.repoState, "merging");
    await until(() => api.contextKeys()["gitext.repoState"] === "merging" && api.contextKeys()["gitext.hasConflicts"] === true, "the context keys");
    await until(() => api.statusBar().operation?.includes("merging"), "the operation item in the status bar");
    git(demo, "merge", "--abort");
    await untilState(api, (s) => !s.hasConflicts && s.repoState === "clean", "the model to read clean again");
    await until(() => api.statusBar().operation === undefined && api.contextKeys()["gitext.repoState"] === "clean", "the operation item to go away");
  });

  it("[HEAD] a checkout in a terminal moves the model, and a detached HEAD is named as such", async () => {
    // Scenario: `git checkout feature/login`, then `git checkout --detach`
    git(demo, "checkout", "-q", "feature/login");
    await untilState(api, (s) => s.branch === "feature/login", "the model to show feature/login");
    git(demo, "checkout", "-q", "--detach");
    await untilState(api, (s) => s.isDetached, "the model to show a detached HEAD");
    await until(() => api.statusBar().branch.includes("detached HEAD") && api.contextKeys()["gitext.isDetached"] === true, "the detached status");
  });

  it("[inactive repository] a change in a repository that is not active does not touch the active one's model", async () => {
    // Scenario: edit a file of scripts-repo while demo-repo is active
    const before = api.browseState();
    writeIn(scripts, "build.sh", "#!/bin/sh\necho changed\n");
    try {
      await new Promise((resolve) => setTimeout(resolve, 800));
      assert.equal(api.activeRepository(), demo);
      assert.equal(api.browseState().changedCount, before.changedCount);
      // Switching to it shows its own change
      await vscode.commands.executeCommand("gitext.selectActiveRepository", scripts);
      await untilState(api, (s) => s.activeRepo === scripts && s.changedCount === 1, "scripts-repo's one change");
    } finally {
      git(scripts, "checkout", "--", "build.sh");
      await vscode.commands.executeCommand("gitext.selectActiveRepository", demo);
      await closeAll();
    }
  });
});
