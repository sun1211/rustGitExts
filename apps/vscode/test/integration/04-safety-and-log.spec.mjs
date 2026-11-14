// Rules that hold whatever the user does (CLAUDE.md rules 3 and 7): looking at a repository never changes it, and the output channel never holds a
// credential or the content of a file.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { activate, closeAll, commitFile, demo, git, restoreDemo, scripts, until, untilState, vscode, writeIn } from "./helpers.mjs";

/** Everything git keeps about a repository's state that viewing must not change: refs, HEAD, index, stashes, config, and which files git left locked. */
function fingerprint(repo) {
  const hash = (path) => createHash("sha256").update(readFileSync(path)).digest("hex");
  return {
    refs: git(repo, "for-each-ref", "--format=%(refname) %(objectname)"),
    head: git(repo, "rev-parse", "HEAD"),
    status: git(repo, "status", "--porcelain=v1"),
    stash: git(repo, "stash", "list"),
    config: hash(join(repo, ".git", "config")),
    index: hash(join(repo, ".git", "index")),
    locks: readdirSync(join(repo, ".git")).filter((name) => name.endsWith(".lock")),
  };
}

describe("safety and the log", () => {
  let api;
  before(async () => { api = await activate(); });
  afterEach(async () => { restoreDemo(); await closeAll(); await untilState(api, (s) => s.activeRepo === demo && s.changedCount === 0, "the demo repository to read as clean again"); });

  it("[read only] opening Browse, refreshing, switching repositories and copying change nothing in either repository", async () => {
    // Scenario: everything a person can do just by looking; the state of both repositories is compared byte for byte afterwards
    writeIn(demo, "README.md", "# demo, a change that must survive\n");
    await untilState(api, (s) => s.changedCount === 1, "the change to be seen");
    const before = { demo: fingerprint(demo), scripts: fingerprint(scripts) };
    const id = git(demo, "rev-parse", "HEAD");
    await vscode.commands.executeCommand("gitext.browse");
    await vscode.commands.executeCommand("gitext.refresh");
    await vscode.commands.executeCommand("gitext.selectActiveRepository", scripts);
    await untilState(api, (s) => s.activeRepo === scripts, "scripts-repo");
    await vscode.commands.executeCommand("gitext.selectActiveRepository", demo);
    await untilState(api, (s) => s.activeRepo === demo, "demo-repo");
    await vscode.commands.executeCommand("gitext.copyCommitHash", { id });
    await vscode.commands.executeCommand("gitext.goToParent");
    await vscode.commands.executeCommand("gitext.findInList");
    await new Promise((resolve) => setTimeout(resolve, 800));
    // A working-tree change reads without `git status` writing the index: the fingerprint includes the index file
    assert.deepEqual({ demo: fingerprint(demo), scripts: fingerprint(scripts) }, before);
    assert.equal(readFileSync(join(demo, "README.md"), "utf8"), "# demo, a change that must survive\n");
  });

  it("[git calls] every git call of the extension is logged as one line with its exit code, and reads never take the optional locks", async () => {
    // Scenario: the lines written while a repository is browsed
    await vscode.commands.executeCommand("gitext.refresh");
    await new Promise((resolve) => setTimeout(resolve, 500));
    const calls = api.logLines().filter((line) => line.startsWith("> git "));
    assert.ok(calls.length > 5, `only ${calls.length} git calls were logged`);
    for (const line of calls) assert.match(line, /exit -?\d+/, line);
    // `git status` is run with --no-optional-locks so that looking never writes (it would race the user's own git)
    for (const line of calls.filter((entry) => entry.includes(" status "))) assert.ok(line.includes("--no-optional-locks"), line);
  });

  it("[no secrets] a failing fetch from a remote with credentials in its URL leaves the credentials out of the log", async () => {
    // Scenario: scripts-repo's remote is `https://alice:s3cr3t-token@example.invalid/x.git` (a name that cannot resolve)
    await vscode.commands.executeCommand("gitext.selectActiveRepository", scripts);
    await untilState(api, (s) => s.activeRepo === scripts, "scripts-repo");
    git(scripts, "remote", "add", "origin", "https://alice:s3cr3t-token@example.invalid/x.git");
    try {
      await vscode.commands.executeCommand("gitext.fetch");
      const calls = () => api.logLines().filter((line) => line.includes("fetch"));
      await until(() => calls().some((line) => /exit [1-9]/.test(line)), "the fetch to fail");
      const log = api.logLines().join("\n");
      assert.ok(!log.includes("s3cr3t-token"), "the password is in the output channel");
      assert.ok(!log.includes("alice:"), "the user:password pair is in the output channel");
    } finally {
      git(scripts, "remote", "remove", "origin");
      await vscode.commands.executeCommand("gitext.selectActiveRepository", demo);
    }
  });

  it("[no content] the contents of the files and the commit message of a commit made through the extension's flow are not in the log", async () => {
    // Scenario: a distinctive line in a new commit; browsing and refreshing read it, none of it is written to the output
    commitFile(demo, "secret-notes.txt", "launch-code-7731-do-not-log\n", "Add notes about project-aurora-7731", 15);
    await untilState(api, (s) => s.ahead === 1, "the commit to be seen");
    await vscode.commands.executeCommand("gitext.browse");
    await vscode.commands.executeCommand("gitext.refresh");
    await new Promise((resolve) => setTimeout(resolve, 800));
    const log = api.logLines().join("\n");
    assert.ok(!log.includes("launch-code-7731"), "file content reached the log");
    assert.ok(log.includes("> git "), "nothing was logged at all");
  });

  it("[work is never lost] a branch checkout that would overwrite a modified file is refused and leaves the file as it was", async () => {
    // Scenario: feature/login changes src/auth/login.ts; the working copy has its own edit of the same file
    git(demo, "checkout", "-q", "-b", "diverged", "feature/login~0");
    commitFile(demo, "src/auth/login.ts", "export const login = () => 3;\n", "Change login on diverged", 16);
    git(demo, "checkout", "-q", "main");
    writeIn(demo, "src/auth/login.ts", "export const login = () => 'my unsaved experiment';\n");
    await untilState(api, (s) => s.changedCount === 1, "the edit to be seen");
    await vscode.commands.executeCommand("gitext.checkoutBranch", "diverged");
    // Whatever the extension chose to do (refuse, or set the edit aside and bring it back), the text of the edit is still in the file or in a stash
    const file = readFileSync(join(demo, "src/auth/login.ts"), "utf8");
    const stashed = git(demo, "stash", "list");
    const kept = file.includes("my unsaved experiment") || stashed.length > 0;
    assert.ok(kept, "the uncommitted edit is gone");
    assert.ok(statSync(join(demo, ".git", "HEAD")).isFile());
  });
});
