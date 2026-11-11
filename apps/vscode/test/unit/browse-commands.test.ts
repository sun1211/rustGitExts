// The Browse window's commands (grid context menu, toolbar, commit pane, file lists) against real git.
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { createFixture, type Fixture } from "../support/fixture-repo.js";
import { createRealHost, type RealHost } from "../support/real-host.js";
import type { ChangedFileModel } from "../../src/shared/service-contract.js";

let fixture: Fixture;
let host: RealHost;

beforeEach(async () => {
  fixture = createFixture();
  host = await createRealHost(fixture.dir, fixture.root);
});
afterEach(() => fixture.cleanup());

const rev = (expression: string): string => fixture.git("rev-parse", expression);
const subjectOf = (expression: string): string => fixture.git("log", "-1", "--format=%s", expression);
/** The commit the fixture's `feature/login` branch points at ("Login form"). */
const loginForm = (): string => rev("feature/login");

/** A side branch with one commit, forked from the first commit, not merged anywhere. */
function sideBranch(name: string, file: string, message: string): string {
  fixture.git("checkout", "-q", "-b", name, rev("main~3"));
  fixture.write(file, `${message}\n`);
  fixture.git("add", ".");
  fixture.git("commit", "-q", "-m", message);
  const id = rev("HEAD");
  fixture.git("checkout", "-q", "main");
  return id;
}

function worktreeTarget(
  path: string,
  patch: Partial<ChangedFileModel> = {},
): { fileTarget: { kind: "worktree"; file: ChangedFileModel } } {
  return {
    fileTarget: {
      kind: "worktree",
      file: {
        path,
        oldPath: undefined,
        kind: "modified",
        added: undefined,
        removed: undefined,
        isStaged: false,
        ...patch,
      },
    },
  };
}

describe("arguments", () => {
  it("acts on the context menu's selection, else its row, else the grid's selection, and drops non-ids", () => {
    host.workbench.selected = [rev("HEAD")];
    expect(host.grid.idsOf({ id: rev("HEAD~1"), ids: [rev("HEAD~1"), rev("HEAD~2")] })).toEqual([
      rev("HEAD~1"),
      rev("HEAD~2"),
    ]);
    expect(host.grid.idsOf({ id: rev("HEAD~1") })).toEqual([rev("HEAD~1")]);
    expect(host.grid.idsOf(undefined)).toEqual([rev("HEAD")]);
    expect(host.grid.idsOf({ id: "--output=/tmp/x" })).toEqual([]);
  });
});

describe("Copy ▸", () => {
  it("copies the hash, short hash, subject, full message, author and date", async () => {
    const id = rev("main~2");
    await host.grid.copy({ id }, "hash");
    expect(host.ui.clipboard).toBe(id);
    await host.grid.copy({ id }, "shortHash");
    expect(host.ui.clipboard).toBe(id.slice(0, 7));
    await host.grid.copy({ id }, "subject");
    expect(host.ui.clipboard).toBe("Add auth module");
    await host.grid.copy({ id }, "message");
    expect(host.ui.clipboard).toContain("Introduces the login helper");
    await host.grid.copy({ id }, "author");
    expect(host.ui.clipboard).toBe("A. Kim <kim@example.com>");
    await host.grid.copy({ id }, "date");
    expect(host.ui.clipboard?.length).toBeGreaterThan(5);
  });

  it("copies every selected commit, one per line", async () => {
    await host.grid.copy({ id: rev("HEAD"), ids: [rev("HEAD"), rev("HEAD~1")] }, "subject");
    expect(host.ui.clipboard).toBe("Merge branch 'feature/login'\nBump changelog");
  });

  it("copies a branch or tag name, picking when there are several", async () => {
    host.ui.answerPick("v1.0.0");
    await host.grid.copyRefName({ id: rev("HEAD") });
    expect(host.ui.picks.at(-1)?.labels).toEqual(expect.arrayContaining(["main", "origin/main", "v1.0.0"]));
    expect(host.ui.clipboard).toBe("v1.0.0");
  });

  it("copies the commit info block of the commit pane", async () => {
    await host.grid.copyCommitInfo({ id: rev("main~2") });
    expect(host.ui.clipboard).toContain("Author:      A. Kim <kim@example.com>");
    expect(host.ui.clipboard).toContain(`Commit hash: ${rev("main~2")}`);
  });
});

describe("branches at a commit", () => {
  it("checks out the branch that points at the commit", async () => {
    const outcome = await host.grid.checkoutBranchAt({ id: loginForm() });
    expect(outcome?.kind).toBe("succeeded");
    expect(fixture.git("branch", "--show-current")).toBe("feature/login");
  });

  it("renames a branch at the commit", async () => {
    host.ui.answerText("feature/signin");
    expect((await host.grid.renameBranch({ id: loginForm() }))?.kind).toBe("succeeded");
    expect(fixture.git("branch", "--list", "feature/signin")).toContain("feature/signin");
  });

  it("deletes a merged branch after confirmation, and force-deletes an unmerged one only after a second one", async () => {
    host.ui.answerConfirm(true);
    expect((await host.grid.deleteBranch({ id: loginForm() }))?.kind).toBe("succeeded");
    expect(fixture.git("branch", "--list", "feature/login")).toBe("");

    const side = sideBranch("spike", "spike.txt", "Spike");
    host.ui.answerConfirm(true).answerConfirm(true);
    expect((await host.grid.deleteBranch({ id: side }))?.kind).toBe("succeeded");
    expect(host.ui.confirms.at(-1)?.confirmLabel).toBe("Force Delete");
    expect(fixture.git("branch", "--list", "spike")).toBe("");
  });

  it("never offers the checked-out branch for deletion", async () => {
    await host.grid.deleteBranch({ id: rev("main") });
    expect(host.ui.infos.at(-1)).toMatch(/no such local branch/);
  });

  it("resets another branch to the commit (git branch -f), confirmed", async () => {
    host.ui.answerPick("feature/login").answerConfirm(true);
    expect((await host.grid.resetAnotherBranch({ id: rev("main~3") }))?.kind).toBe("succeeded");
    expect(rev("feature/login")).toBe(rev("main~3"));
  });

  it("merges a branch into the current one without fast-forward", async () => {
    const side = sideBranch("topic", "topic.txt", "Topic work");
    host.ui.answerPick("topic").answerPick("no-ff");
    expect((await host.grid.mergeInto({ id: side }))?.kind).toBe("succeeded");
    expect(fixture.git("log", "-1", "--format=%P").split(" ")).toHaveLength(2);
  });

  it("publishes a new local branch to the remote", async () => {
    fixture.git("branch", "to-publish");
    host.ui.answerPick("to-publish").answerConfirm(true);
    expect((await host.grid.pushBranch({ id: rev("main") }))?.kind).toBe("succeeded");
    expect(fixture.gitIn(fixture.remote, "branch", "--list", "to-publish")).toContain("to-publish");
  });
});

describe("tags", () => {
  it("creates lightweight and annotated tags, and deletes one after confirmation", async () => {
    host.ui.answerText("light").answerPick("lightweight");
    expect((await host.grid.createTag({ id: rev("main~1") }))?.kind).toBe("succeeded");
    host.ui.answerText("annotated").answerPick("annotate").answerText("Release notes");
    expect((await host.grid.createTag({ id: rev("main~1") }))?.kind).toBe("succeeded");
    expect(fixture.git("cat-file", "-t", "annotated")).toBe("tag");
    expect(fixture.git("tag", "-n1", "annotated")).toContain("Release notes");

    host.ui.answerPick("light").answerConfirm(true);
    expect((await host.grid.deleteTag({ id: rev("main~1") }))?.kind).toBe("succeeded");
    expect(fixture.git("tag", "--list", "light")).toBe("");
  });
});

describe("commits", () => {
  it("cherry-picks several selected commits, oldest first", async () => {
    fixture.git("checkout", "-q", "-b", "two", rev("main~3"));
    for (const name of ["first", "second"]) {
      fixture.write(`${name}.txt`, `${name}\n`);
      fixture.git("add", ".");
      fixture.git("commit", "-q", "-m", name);
    }
    const [newer, older] = [rev("two"), rev("two~1")];
    fixture.git("checkout", "-q", "main");
    host.ui.answerConfirm(true);
    expect((await host.grid.cherryPickSelection({ id: newer, ids: [newer, older] }))?.kind).toBe("succeeded");
    expect(subjectOf("HEAD")).toBe("second");
    expect(subjectOf("HEAD~1")).toBe("first");
  });

  it("creates a fixup commit for the commit from the staged changes", async () => {
    fixture.write("src/app.ts", "export const app = 3;\n");
    fixture.git("add", ".");
    expect((await host.grid.createFixupCommit({ id: rev("main~2") }, "fixup"))?.kind).toBe("succeeded");
    expect(subjectOf("HEAD")).toBe("fixup! Add auth module");
  });

  it("rebases the current branch on a commit after confirmation", async () => {
    sideBranch("base", "base.txt", "Base work");
    fixture.git("checkout", "-q", "-b", "mine", rev("main~3"));
    fixture.write("mine.txt", "mine\n");
    fixture.git("add", ".");
    fixture.git("commit", "-q", "-m", "Mine");
    host.ui.answerPick({ autoStash: false, autoSquash: false }).answerConfirm(true);
    expect((await host.grid.rebaseOnto({ id: rev("base") }))?.kind).toBe("succeeded");
    expect(rev("HEAD~1")).toBe(rev("base"));
    expect(subjectOf("HEAD")).toBe("Mine");
  });

  it("archives a commit to a zip the user picks", async () => {
    host.workbench.savePath = join(fixture.root, "out.zip");
    host.ui.answerPick("zip");
    expect((await host.grid.archive({ id: rev("main") }))?.kind).toBe("succeeded");
    expect(existsSync(join(fixture.root, "out.zip"))).toBe(true);
  });

  it("adds notes to a commit, shown by the commit pane", async () => {
    host.ui.answerText("Checked on staging");
    expect((await host.grid.editNotes({ id: rev("main~1") }))?.kind).toBe("succeeded");
    expect((await host.browse.getCommit(rev("main~1"))).notes).toBe("Checked on staging");
  });
});

describe("navigation, find and filters", () => {
  it("goes to a revision expression and reports one that does not exist", async () => {
    host.ui.answerText("HEAD~2");
    await host.grid.goToCommit();
    expect(host.workbench.requests.at(-1)).toEqual({ kind: "reveal", id: rev("HEAD~2") });
    host.ui.answerText("no-such-branch");
    await host.grid.goToCommit();
    expect(host.ui.errors.at(-1)).toMatch(/not a revision/);
  });

  it("goes to the merge base of two selected commits", async () => {
    await host.grid.goToMergeBase({ ids: [rev("feature/login"), rev("main~1")] });
    expect(host.workbench.requests.at(-1)).toEqual({ kind: "reveal", id: rev("main~2") });
  });

  it("asks the grid to navigate, find, search and filter", () => {
    host.grid.goTo("parent");
    host.grid.findInList();
    host.grid.searchCommits();
    host.grid.filterForBranch("feature/login");
    host.grid.filterForBranch("--all");
    expect(host.workbench.requests).toEqual([
      { kind: "navigate", to: "parent" },
      { kind: "find" },
      { kind: "search" },
      { kind: "filter", filter: { scope: "filtered", branchFilter: "feature/login" } },
    ]);
  });

  it("finds text in a commit's files and opens the file at the matching line", async () => {
    host.ui.answerText("logout");
    host.ui.answerPick({ path: "src/auth/login.ts", lineNumber: 2, text: "export const logout = () => 0;" });
    await host.grid.grep({ id: loginForm() });
    expect(host.ui.picks.at(-1)?.labels).toEqual(["export const logout = () => 0;"]);
    expect(host.workbench.openedFiles.at(-1)).toEqual({
      ref: loginForm(),
      path: "src/auth/login.ts",
      line: 2,
    });
  });
});

describe("Compare ▸", () => {
  it("opens one multi-file diff from the older to the newer selected commit", async () => {
    await host.grid.compareSelected({ ids: [rev("main"), rev("main~2")] });
    const diff = host.workbench.diffs.at(-1);
    expect(diff?.title).toBe(`${rev("main~2").slice(0, 7)} ↔ ${rev("main").slice(0, 7)}`);
    expect(diff?.plans.map((plan) => plan.right)).toEqual(
      expect.arrayContaining([{ kind: "git", ref: rev("main"), path: "CHANGELOG.md" }]),
    );
    // CHANGELOG.md is new between the two: nothing on the left
    expect(
      diff?.plans.find((plan) => plan.right.kind === "git" && plan.right.path === "CHANGELOG.md")?.left,
    ).toEqual({ kind: "empty" });
  });

  it("compares a commit with the working tree, the right side being the real (editable) file", async () => {
    fixture.write("README.md", "# changed\n");
    await host.grid.compareToWorkingDirectory({ id: rev("main") });
    expect(host.workbench.diffs.at(-1)?.plans).toEqual([
      expect.objectContaining({ right: { kind: "file", path: "README.md" } }),
    ]);
  });

  it("compares with the current branch and with a picked branch", async () => {
    await host.grid.compareWithCurrent({ id: rev("main~3") });
    expect(host.workbench.diffs.at(-1)?.title).toContain("HEAD");
    host.ui.answerPick("feature/login");
    await host.grid.compareToBranch({ id: rev("main") });
    expect(host.workbench.diffs.at(-1)?.title).toContain("feature/login");
  });
});

describe("Bisect ▸ and operations in progress", () => {
  it("starts a bisect, marks revisions and stops after confirmation", async () => {
    expect((await host.grid.bisectStart())?.kind).toBe("succeeded");
    expect((await host.grid.bisectMark({ id: rev("main") }, "bad"))?.kind).toBe("succeeded");
    expect((await host.grid.bisectMark({ id: rev("main~3") }, "good"))?.kind).toBe("succeeded");
    expect((await host.state()).repoState).toBe("bisecting");
    host.ui.answerConfirm(true);
    expect((await host.grid.bisectStop())?.kind).toBe("succeeded");
    expect((await host.state()).repoState).toBe("clean");
  });

  it("says there is nothing to skip when no rebase runs", async () => {
    expect(await host.grid.skipOperation()).toBeUndefined();
    expect(host.ui.infos.at(-1)).toMatch(/nothing to skip/);
  });

  it("opens a conflicted file to resolve it", async () => {
    sideBranch("clash", "CHANGELOG.md", "other changelog");
    fixture.git("checkout", "-q", "-b", "clash-target", rev("main"));
    const merge = await host.session.merge.merge("clash");
    expect(merge.kind).toBe("failed");
    expect((await host.state()).hasConflicts).toBe(true);
    host.ui.answerPick("CHANGELOG.md");
    await host.grid.resolveConflicts();
    expect(host.workbench.workingFiles).toEqual(["CHANGELOG.md"]);
  });
});

describe("working tree", () => {
  it("resets changes, deleting new files only when asked, after confirmation", async () => {
    fixture.write("README.md", "# changed\n");
    fixture.write("scratch.txt", "new\n");
    host.ui.answerPick(false).answerConfirm(true);
    expect((await host.grid.resetChanges())?.kind).toBe("succeeded");
    expect(readFileSync(join(fixture.dir, "README.md"), "utf8")).toBe("# demo\n");
    expect(existsSync(join(fixture.dir, "scratch.txt"))).toBe(true);
    host.ui.answerPick(true).answerConfirm(true);
    expect((await host.grid.resetChanges())?.kind).toBe("succeeded");
    expect(existsSync(join(fixture.dir, "scratch.txt"))).toBe(false);
  });

  it("does nothing when the reset is not confirmed", async () => {
    fixture.write("README.md", "# changed\n");
    host.ui.answerPick(false).answerConfirm(false);
    expect(await host.grid.resetChanges()).toBeUndefined();
    expect(readFileSync(join(fixture.dir, "README.md"), "utf8")).toBe("# changed\n");
  });

  it("stages, unstages and discards a file (discarding is confirmed)", async () => {
    fixture.write("README.md", "# changed\n");
    expect((await host.grid.stageFile(worktreeTarget("README.md"), true))?.kind).toBe("succeeded");
    expect(fixture.git("diff", "--cached", "--name-only")).toBe("README.md");
    expect((await host.grid.stageFile(worktreeTarget("README.md", { isStaged: true }), false))?.kind).toBe(
      "succeeded",
    );
    expect(fixture.git("diff", "--cached", "--name-only")).toBe("");
    host.ui.answerConfirm(true);
    expect((await host.grid.discardFile(worktreeTarget("README.md")))?.kind).toBe("succeeded");
    expect(fixture.git("status", "--porcelain")).toBe("");
  });

  it("refuses a file path outside the repository from a context menu", async () => {
    expect(await host.grid.stageFile(worktreeTarget("../outside.txt"), true)).toBeUndefined();
    expect(host.ui.errors.at(-1)).toMatch(/working tree/);
  });

  it("adds an untracked file to .gitignore once", async () => {
    fixture.write("build.log", "x\n");
    await host.grid.addToGitignore(worktreeTarget("build.log", { kind: "untracked" }));
    await host.grid.addToGitignore(worktreeTarget("build.log", { kind: "untracked" }));
    expect(readFileSync(join(fixture.dir, ".gitignore"), "utf8")).toBe("/build.log\n");
    expect(fixture.git("status", "--porcelain")).toBe("?? .gitignore");
  });

  it("marks a file assume-unchanged and stops tracking another (confirmed)", async () => {
    expect((await host.grid.assumeUnchanged(worktreeTarget("README.md"), true))?.kind).toBe("succeeded");
    expect(fixture.git("ls-files", "-v", "README.md")).toMatch(/^h /);
    host.ui.answerConfirm(true);
    expect((await host.grid.stopTracking(worktreeTarget("src/app.ts")))?.kind).toBe("succeeded");
    expect(fixture.git("ls-files", "src/app.ts")).toBe("");
    expect(existsSync(join(fixture.dir, "src/app.ts"))).toBe(true);
  });

  it("copies a file's relative and absolute path", async () => {
    await host.grid.copyFilePath(worktreeTarget("src/app.ts"), false);
    expect(host.ui.clipboard).toBe("src/app.ts");
    await host.grid.copyFilePath(worktreeTarget("src/app.ts"), true);
    expect(host.ui.clipboard).toBe(join(fixture.dir, "src/app.ts"));
  });

  it("opens a commit's file at that revision", async () => {
    await host.grid.openFileAtRevision({
      fileTarget: {
        kind: "commit",
        commitId: rev("main~2"),
        file: {
          path: "src/app.ts",
          oldPath: undefined,
          kind: "modified",
          added: 1,
          removed: 1,
          isStaged: false,
        },
      },
    });
    expect(host.workbench.openedFiles.at(-1)).toEqual({
      ref: rev("main~2"),
      path: "src/app.ts",
      line: undefined,
    });
  });
});

describe("stash", () => {
  it("stashes, stashes only the staged changes, pops, and drops through Manage stashes (confirmed)", async () => {
    fixture.write("README.md", "# changed\n");
    expect((await host.grid.stash())?.kind).toBe("succeeded");
    expect(fixture.git("status", "--porcelain")).toBe("");
    expect((await host.grid.stashPop())?.kind).toBe("succeeded");
    expect(fixture.git("status", "--porcelain")).toBe("M README.md");

    fixture.write("src/app.ts", "export const app = 9;\n");
    fixture.git("add", "src/app.ts");
    expect((await host.grid.stash({ staged: true }))?.kind).toBe("succeeded");
    expect(fixture.git("status", "--porcelain")).toBe("M README.md");
    expect((await host.state()).stashCount).toBe(1);

    host.ui.answerPick("stash@{0}").answerPick("drop").answerConfirm(true);
    expect((await host.grid.manageStashes())?.kind).toBe("succeeded");
    expect(fixture.git("stash", "list")).toBe("");
  });

  it("creates a stash with a message including untracked files", async () => {
    writeFileSync(join(fixture.dir, "notes.txt"), "todo\n");
    host.ui.answerText("wip notes").answerPick(true);
    expect((await host.grid.stash({ askMessage: true }))?.kind).toBe("succeeded");
    expect(fixture.git("stash", "list")).toContain("wip notes");
    expect(existsSync(join(fixture.dir, "notes.txt"))).toBe(false);
  });
});

describe("toolbar utilities", () => {
  it("opens a terminal and reveals the repository, and shows the command log", async () => {
    host.grid.openTerminal();
    await host.grid.revealInOS();
    host.grid.showCommandLog();
    expect(host.workbench.terminals).toEqual([fixture.dir]);
    expect(host.workbench.revealed).toEqual([fixture.dir]);
    expect(host.workbench.commandLogShown).toBe(1);
  });
});

describe("browse services for the main window", () => {
  it("counts staged and unstaged files for the two working rows", async () => {
    fixture.write("README.md", "# changed\n");
    fixture.write("src/app.ts", "export const app = 9;\n");
    fixture.git("add", "src/app.ts");
    fixture.write("src/app.ts", "export const app = 10;\n");
    const state = await host.state();
    // src/app.ts is both staged and changed again: it is on both rows
    expect(state).toMatchObject({ unstagedCount: 2, stagedCount: 1, changedCount: 2 });
    const changes = await host.browse.getWorkingChanges();
    expect(changes.files.filter((file) => file.path === "src/app.ts").map((file) => file.isStaged)).toEqual([
      true,
      false,
    ]);
  });

  it("views a merge commit against its second parent", async () => {
    const merge = await host.browse.getCommit(rev("main"), 1);
    expect(merge.parentIndex).toBe(1);
    // Against the feature branch, the merge brought in the changelog
    expect(merge.files.files.map((file) => file.path)).toEqual(["CHANGELOG.md"]);
  });

  it("lists the files between two commits and the tree of a commit, folders first", async () => {
    const files = await host.browse.getFilesBetween(rev("main~3"), rev("main"));
    expect(files.files.map((file) => file.path).sort()).toEqual([
      "CHANGELOG.md",
      "src/app.ts",
      "src/auth/login.ts",
    ]);
    const root = await host.browse.getTree(rev("main"), "");
    expect(root.map((entry) => `${entry.kind}:${entry.name}`)).toEqual([
      "tree:src",
      "blob:CHANGELOG.md",
      "blob:README.md",
    ]);
    expect((await host.browse.getTree(rev("main"), "src")).map((entry) => entry.path)).toEqual([
      "src/auth",
      "src/app.ts",
    ]);
    await expect(host.browse.getTree(rev("main"), "../etc")).rejects.toThrow();
  });

  it("reports the desktop's appearance defaults and the configured user.email", async () => {
    fixture.git("config", "user.email", "Kim@Example.com");
    expect(await host.browse.getAppearance()).toEqual({
      dimGraph: true,
      dimText: true,
      alternateRows: true,
      authorEmail: "kim@example.com",
      dateFormat: "relative",
    });
  });

  it("opens only web links and keeps the selection for commands", async () => {
    await host.browse.openLink("https://example.com/x");
    await expect(host.browse.openLink("command:workbench.action.reloadWindow")).rejects.toThrow();
    await expect(host.browse.openLink("file:///etc/passwd")).rejects.toThrow();
    expect(host.openedLinks).toEqual(["https://example.com/x"]);
    await host.browse.setSelection([rev("HEAD"), "worktree", "--all"]);
    expect(host.workbench.selected).toEqual([rev("HEAD")]);
  });
});
