// The `gitext:` documents (a file at a revision, the empty side of a diff) and the diff editors the commands open, read through VS Code's own editor API.
import assert from "node:assert/strict";
import { activate, closeAll, commitFile, demo, git, restoreDemo, until, untilState, vscode, workspacePath, writeIn } from "./helpers.mjs";

/** A `gitext:` URI for a file at a revision (the format the content provider documents: path, then `repo` and `ref` in the query). */
const gitextUri = (repo, ref, path) => vscode.Uri.from({ scheme: "gitext", path: `/${path}`, query: `repo=${encodeURIComponent(repo)}&ref=${encodeURIComponent(ref)}` });
const activeTab = () => vscode.window.tabGroups.activeTabGroup.activeTab;

describe("documents and diffs", () => {
  let api;
  before(async () => { api = await activate(); await vscode.commands.executeCommand("gitext.selectActiveRepository", demo); await closeAll(); });
  afterEach(async () => { restoreDemo(); await closeAll(); await untilState(api, (s) => s.activeRepo === demo && s.changedCount === 0, "the demo repository to read as clean again"); });

  it("[content provider] a gitext: document holds the file as it was at that revision, and the empty ref is empty", async () => {
    // Scenario: src/app.ts at the first commit and at the second (the file changed between them)
    // (not `log --reverse -n 2`: git takes the newest two commits first and reverses those)
    const first = git(demo, "rev-list", "--max-parents=0", "HEAD");
    const second = git(demo, "log", "--format=%H", "--grep=^Add auth module").split("\n")[0];
    const readAt = async (ref, path) => (await vscode.workspace.openTextDocument(gitextUri(demo, ref, path))).getText();
    assert.equal(await readAt(first, "src/app.ts"), "export const app = 1;\n");
    assert.equal(await readAt(second, "src/app.ts"), "export const app = 2;\n");
    assert.equal(await readAt("empty", "src/app.ts"), "");
  });

  it("[content provider] a file that did not exist at that revision, or a URI that names nothing, is an empty document and a log line, never an error", async () => {
    // Scenario: the missing side of a diff (a file added later, a root commit's absent parent) is empty by design; the reason goes to the log
    const api = await activate();
    const first = git(demo, "rev-list", "--max-parents=0", "HEAD");
    const text = async (uri) => (await vscode.workspace.openTextDocument(uri)).getText();
    assert.equal(await text(gitextUri(demo, first, "src/auth/login.ts")), "");
    assert.ok(api.logLines().some((line) => line.startsWith("gitext: no content for src/auth/login.ts")), "the missing file was not logged");
    // A hand-typed URI without a repository or a revision, and one for a folder that is not a repository
    assert.equal(await text(vscode.Uri.from({ scheme: "gitext", path: "/README.md", query: "" })), "");
    assert.equal(await text(gitextUri(workspacePath, "HEAD", "notes.txt")), "");
  });

  it("[open at revision] 'Open File at This Revision' shows the file read-only at that commit", async () => {
    // Scenario: the file tree's row passes a `revision` target
    const id = git(demo, "rev-parse", "HEAD~1");
    await vscode.commands.executeCommand("gitext.openFileAtRevision", { fileTarget: { kind: "revision", commitId: id, path: "src/app.ts" } });
    const editor = await until(() => vscode.window.activeTextEditor?.document.uri.scheme === "gitext" && vscode.window.activeTextEditor, "the revision file to open");
    assert.equal(editor.document.getText(), git(demo, "show", `${id}:src/app.ts`) + "\n");
  });

  it("[open at revision] a path that climbs out of the repository is refused", async () => {
    // Scenario: the target comes from a webview
    const id = git(demo, "rev-parse", "HEAD");
    await vscode.commands.executeCommand("gitext.openFileAtRevision", { fileTarget: { kind: "revision", commitId: id, path: "../origin.git/HEAD" } });
    await new Promise((resolve) => setTimeout(resolve, 500));
    assert.equal(vscode.window.tabGroups.all.flatMap((g) => g.tabs).length, 0, "an editor opened for a path outside the repository");
  });

  it("[diff] opening a changed file of a commit opens a diff of that file between the parent and the commit", async () => {
    // Scenario: "Add auth module" modified src/app.ts
    const id = git(demo, "log", "--format=%H", "--grep=^Add auth module").split("\n")[0];
    const file = { path: "src/app.ts", oldPath: undefined, kind: "modified", added: 1, removed: 1, isStaged: false };
    await vscode.commands.executeCommand("gitext.openChanges", { fileTarget: { kind: "commit", commitId: id, file } });
    const tab = await until(() => activeTab()?.input instanceof vscode.TabInputTextDiff && activeTab(), "a diff editor");
    assert.equal(tab.input.original.scheme, "gitext");
    assert.equal(tab.input.modified.scheme, "gitext");
    const original = (await vscode.workspace.openTextDocument(tab.input.original)).getText();
    const modified = (await vscode.workspace.openTextDocument(tab.input.modified)).getText();
    assert.equal(original, "export const app = 1;\n");
    assert.equal(modified, "export const app = 2;\n");
  });

  it("[diff] opening a changed file of the working tree compares the committed text with the real file", async () => {
    // Scenario: README.md edited on disk; the right side is the file itself, so it can be edited
    writeIn(demo, "README.md", "# demo, edited\n");
    await untilState(api, (s) => s.changedCount === 1, "the edit to be seen");
    const file = { path: "README.md", oldPath: undefined, kind: "modified", added: 1, removed: 1, isStaged: false };
    await vscode.commands.executeCommand("gitext.openChanges", { fileTarget: { kind: "worktree", file } });
    const tab = await until(() => activeTab()?.input instanceof vscode.TabInputTextDiff && activeTab(), "a diff editor");
    assert.equal(tab.input.modified.scheme, "file");
    assert.equal(tab.input.modified.fsPath, `${demo}/README.md`);
    assert.equal((await vscode.workspace.openTextDocument(tab.input.original)).getText(), "# demo\n");
  });

  it("[diff] an added file's diff has an empty left side, and a deleted file's an empty right side", async () => {
    // Scenario: a file added by a commit, then deleted by the next
    const added = commitFile(demo, "added.txt", "added\n", "Add added.txt", 17);
    git(demo, "rm", "-q", "added.txt");
    git(demo, "-c", "user.name=T", "-c", "user.email=t@example.com", "commit", "-q", "-m", "Delete added.txt");
    const deleted = git(demo, "rev-parse", "HEAD");
    const file = (kind) => ({ path: "added.txt", oldPath: undefined, kind, added: undefined, removed: undefined, isStaged: false });
    await vscode.commands.executeCommand("gitext.openChanges", { fileTarget: { kind: "commit", commitId: added, file: file("added") } });
    let tab = await until(() => activeTab()?.input instanceof vscode.TabInputTextDiff && activeTab(), "the diff of the added file");
    assert.equal((await vscode.workspace.openTextDocument(tab.input.original)).getText(), "");
    assert.equal((await vscode.workspace.openTextDocument(tab.input.modified)).getText(), "added\n");
    await closeAll();
    await vscode.commands.executeCommand("gitext.openChanges", { fileTarget: { kind: "commit", commitId: deleted, file: file("deleted") } });
    tab = await until(() => activeTab()?.input instanceof vscode.TabInputTextDiff && activeTab(), "the diff of the deleted file");
    assert.equal((await vscode.workspace.openTextDocument(tab.input.original)).getText(), "added\n");
    assert.equal((await vscode.workspace.openTextDocument(tab.input.modified)).getText(), "");
  });
});
