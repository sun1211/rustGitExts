import { readFileSync } from "node:fs";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { createFixture, pushFromAnotherClone, type Fixture } from "../support/fixture-repo.js";
import { createRealHost, type RealHost } from "../support/real-host.js";

let fixture: Fixture;
let host: RealHost;

beforeEach(async () => {
  fixture = createFixture();
  host = await createRealHost(fixture.dir, fixture.root);
});
afterEach(() => fixture.cleanup());

const head = (): string => fixture.git("rev-parse", "HEAD");

describe("fetch", () => {
  it("fetches new commits from the remote", async () => {
    const remoteHead = pushFromAnotherClone(fixture, "remote.txt", "Remote work");
    const outcome = await host.commands.fetch();
    expect(outcome?.kind).toBe("succeeded");
    expect(fixture.git("rev-parse", "origin/main")).toBe(remoteHead);
    // The command went through core and was labelled for the progress notification
    expect(host.operationUi.progressTitles).toContain("Fetch");
  });

  it("fetch all with prune also succeeds", async () => {
    const outcome = await host.commands.fetch({ all: true, prune: true });
    expect(outcome?.kind).toBe("succeeded");
  });
});

describe("pull", () => {
  it("merges new upstream commits", async () => {
    const remoteHead = pushFromAnotherClone(fixture, "remote.txt", "Remote work");
    const outcome = await host.commands.pull("merge");
    expect(outcome?.kind).toBe("succeeded");
    expect(head()).toBe(remoteHead);
  });

  it("rebase-pulls local commits on top of upstream, keeping local changes via autostash", async () => {
    pushFromAnotherClone(fixture, "remote.txt", "Remote work");
    fixture.write("local.txt", "l\n");
    fixture.git("add", ".");
    fixture.git("commit", "-q", "-m", "Local work");
    // An uncommitted edit would make a plain `pull --rebase` refuse; autostash carries it across
    fixture.write("README.md", "# edited while pulling\n");
    const outcome = await host.commands.pull("rebase");
    expect(outcome?.kind).toBe("succeeded");
    expect(fixture.git("log", "--format=%s", "-2")).toBe("Local work\nRemote work");
    expect(readFileSync(`${fixture.dir}/README.md`, "utf8")).toBe("# edited while pulling\n");
  });

  it("explains when the branch has no upstream instead of running git", async () => {
    fixture.git("checkout", "-q", "-b", "scratch");
    const outcome = await host.commands.pull("merge");
    expect(outcome).toBeUndefined();
    expect(host.ui.errors[0]).toMatch(/no upstream/);
  });

  it("refuses on a detached HEAD", async () => {
    fixture.git("checkout", "-q", "--detach");
    expect(await host.commands.pull("merge")).toBeUndefined();
    expect(host.ui.errors[0]).toMatch(/detached/);
  });
});

describe("push", () => {
  it("pushes to the configured upstream without asking", async () => {
    fixture.write("local.txt", "l\n");
    fixture.git("add", ".");
    fixture.git("commit", "-q", "-m", "Local work");
    const outcome = await host.commands.push();
    expect(outcome?.kind).toBe("succeeded");
    expect(fixture.gitIn(fixture.remote, "rev-parse", "main")).toBe(head());
    expect(host.ui.confirms).toEqual([]);
  });

  it("publishes a new branch with tracking after a confirmation", async () => {
    fixture.git("checkout", "-q", "-b", "feature/new");
    host.ui.answerConfirm(true);
    const outcome = await host.commands.push();
    expect(outcome?.kind).toBe("succeeded");
    expect(host.ui.confirms[0]?.message).toMatch(/Publish "feature\/new" to origin/);
    expect(fixture.git("rev-parse", "--abbrev-ref", "feature/new@{upstream}")).toBe("origin/feature/new");
  });

  it("does nothing when the publish confirmation is declined", async () => {
    fixture.git("checkout", "-q", "-b", "feature/new");
    host.ui.answerConfirm(false);
    expect(await host.commands.push()).toBeUndefined();
    expect(() => fixture.gitIn(fixture.remote, "rev-parse", "--verify", "feature/new")).toThrow();
  });

  it("only force-pushes with lease and only after confirmation", async () => {
    pushFromAnotherClone(fixture, "remote.txt", "Remote work");
    // Local history diverges from the remote: a plain push is rejected, force-with-lease also is (stale info)
    fixture.write("local.txt", "l\n");
    fixture.git("add", ".");
    fixture.git("commit", "-q", "-m", "Local work");
    host.ui.answerConfirm(false);
    expect(await host.commands.push("force-with-lease")).toBeUndefined();
    expect(host.ui.confirms[0]?.confirmLabel).toBe("Push (Force with Lease)");
    const plain = await host.commands.push();
    expect(plain?.kind).toBe("failed");
    expect(host.operationUi.errors.at(-1)).toMatch(/Push failed/);
  });

  it("refuses on a detached HEAD", async () => {
    fixture.git("checkout", "-q", "--detach");
    expect(await host.commands.push()).toBeUndefined();
    expect(host.ui.errors[0]).toMatch(/detached/);
  });
});

describe("commit", () => {
  it("commits the files the user picked and leaves the others uncommitted", async () => {
    fixture.write("a.txt", "a\n");
    fixture.write("b.txt", "b\n");
    host.ui.answerMany(["a.txt"]).answerText("Add a");
    const outcome = await host.commands.commit();
    expect(outcome?.kind).toBe("succeeded");
    expect(fixture.git("log", "-1", "--format=%s")).toBe("Add a");
    expect(fixture.git("show", "--name-only", "--format=", "HEAD")).toBe("a.txt");
    expect(fixture.git("status", "--porcelain")).toBe("?? b.txt");
  });

  it("preselects staged files when something is staged, everything otherwise", async () => {
    fixture.write("a.txt", "a\n");
    fixture.write("b.txt", "b\n");
    fixture.git("add", "a.txt");
    // Capture the preselection through a UI that returns the preselected values
    let preselected: readonly string[] = [];
    host.ui.pickMany = (async (
      _title: string,
      items: readonly { readonly picked?: boolean; readonly value: unknown }[],
    ) => {
      preselected = items.filter((item) => item.picked === true).map((item) => item.value as string);
      return preselected;
    }) as typeof host.ui.pickMany;
    host.ui.answerText("Only the staged one");
    await host.commands.commit();
    expect(preselected).toEqual(["a.txt"]);
    expect(fixture.git("status", "--porcelain")).toBe("?? b.txt");
  });

  it("unstages a file the user deselected", async () => {
    fixture.write("a.txt", "a\n");
    fixture.write("b.txt", "b\n");
    fixture.git("add", ".");
    host.ui.answerMany(["b.txt"]).answerText("Just b");
    await host.commands.commit();
    expect(fixture.git("show", "--name-only", "--format=", "HEAD")).toBe("b.txt");
    expect(fixture.git("status", "--porcelain")).toBe("?? a.txt");
  });

  it("tells the user when there is nothing to commit", async () => {
    expect(await host.commands.commit()).toBeUndefined();
    expect(host.ui.infos[0]).toMatch(/no changes/);
  });

  it("does not commit when the message prompt is dismissed", async () => {
    fixture.write("a.txt", "a\n");
    const before = head();
    host.ui.answerMany(["a.txt"]).answerText(undefined);
    expect(await host.commands.commit()).toBeUndefined();
    expect(head()).toBe(before);
  });

  it("amends the last commit, prefilled with its message", async () => {
    fixture.write("a.txt", "a\n");
    host.ui.answerMany(["a.txt"]).answerText("Merge branch 'feature/login' + a");
    const before = head();
    const outcome = await host.commands.commit({ amend: true });
    expect(outcome?.kind).toBe("succeeded");
    expect(host.ui.texts[0]?.value).toBe("Merge branch 'feature/login'");
    expect(head()).not.toBe(before);
    expect(fixture.git("rev-list", "--count", "HEAD")).toBe("5");
  });
});

describe("branches, tags and checkout", () => {
  it("creates and checks out a branch from HEAD", async () => {
    host.ui.answerText("feature/new-thing");
    const outcome = await host.commands.createBranch();
    expect(outcome?.kind).toBe("succeeded");
    expect(fixture.git("rev-parse", "--abbrev-ref", "HEAD")).toBe("feature/new-thing");
  });

  it("rejects an invalid branch name before running git", async () => {
    host.ui.answerText("bad name");
    await expect(host.commands.createBranch()).rejects.toThrow(/not a valid git reference name/);
  });

  it("checks out a local branch chosen from the picker", async () => {
    host.ui.answerPick({ name: "feature/login", isRemote: false });
    const outcome = await host.commands.checkoutBranch();
    expect(outcome?.kind).toBe("succeeded");
    expect(fixture.git("rev-parse", "--abbrev-ref", "HEAD")).toBe("feature/login");
    expect(host.ui.picks[0]?.labels).toEqual(
      expect.arrayContaining(["main", "feature/login", "origin/main"]),
    );
  });

  it("checks out a remote branch as a new tracking local branch", async () => {
    fixture.git("push", "-q", "origin", "feature/login");
    fixture.git("fetch", "-q");
    fixture.git("branch", "-D", "feature/login");
    const outcome = await host.commands.checkoutBranchByName("origin/feature/login");
    expect(outcome?.kind).toBe("succeeded");
    expect(fixture.git("rev-parse", "--abbrev-ref", "HEAD")).toBe("feature/login");
    expect(fixture.git("rev-parse", "--abbrev-ref", "@{upstream}")).toBe("origin/feature/login");
  });

  it("checks out a commit (detached) and creates a branch and a tag at it", async () => {
    const target = fixture.git("rev-parse", "HEAD~2");
    expect((await host.commands.checkoutRevision({ id: target }))?.kind).toBe("succeeded");
    expect(head()).toBe(target);
    host.ui.answerText("from-here");
    await host.commands.createBranchAt({ id: target });
    expect(fixture.git("rev-parse", "from-here")).toBe(target);
    host.ui.answerText("v0.1");
    await host.commands.createTagAt({ id: target });
    expect(fixture.git("rev-parse", "v0.1^{commit}")).toBe(target);
  });

  it("refuses an id that is not a hex object id (context-menu arguments come from a webview)", async () => {
    expect(await host.commands.checkoutRevision({ id: "--detach" })).toBeUndefined();
    expect(await host.commands.createTagAt({ id: "main; rm -rf /" })).toBeUndefined();
    expect(host.ui.errors).toEqual(["GitExt: that is not a commit id.", "GitExt: that is not a commit id."]);
    expect(fixture.git("rev-parse", "--abbrev-ref", "HEAD")).toBe("main");
  });

  it("explains when a context command has no commit", async () => {
    expect(await host.commands.checkoutRevision(undefined)).toBeUndefined();
    expect(host.ui.errors[0]).toMatch(/select a commit/);
  });
});

describe("history actions", () => {
  it("cherry-picks a commit after confirmation", async () => {
    const login = fixture.git("rev-parse", "feature/login");
    fixture.git("checkout", "-q", "-b", "pick-target", "HEAD~3");
    host.ui.answerConfirm(true);
    const outcome = await host.commands.cherryPick({ id: login });
    // Applies on top of a base that lacks the previous commit: either applies cleanly or reports a conflict, never silently does nothing
    expect(["succeeded", "failed"]).toContain(outcome?.kind);
    expect(host.ui.confirms[0]?.message).toMatch(/Cherry-pick/);
  });

  it("does not cherry-pick when declined", async () => {
    const before = head();
    host.ui.answerConfirm(false);
    expect(await host.commands.cherryPick({ id: fixture.git("rev-parse", "feature/login") })).toBeUndefined();
    expect(head()).toBe(before);
  });

  it("reverts a commit and asks which parent is the mainline for a merge", async () => {
    host.ui.answerPick(1).answerConfirm(true);
    const outcome = await host.commands.revert({ id: head() });
    expect(host.ui.picks[0]?.title).toMatch(/merge commit/);
    expect(outcome?.kind).toBe("succeeded");
    expect(fixture.git("log", "-1", "--format=%s")).toMatch(/^Revert "Merge branch/);
  });

  it("hard reset needs a modal confirmation and discards changes", async () => {
    const target = fixture.git("rev-parse", "HEAD~1");
    fixture.write("README.md", "# dirty\n");
    host.ui.answerPick("hard").answerConfirm(false);
    expect(await host.commands.resetCurrentBranch({ id: target })).toBeUndefined();
    expect(readFileSync(`${fixture.dir}/README.md`, "utf8")).toBe("# dirty\n");
    expect(host.ui.confirms[0]?.confirmLabel).toBe("Hard Reset");

    host.ui.answerPick("hard").answerConfirm(true);
    const outcome = await host.commands.resetCurrentBranch({ id: target });
    expect(outcome?.kind).toBe("succeeded");
    expect(head()).toBe(target);
    expect(readFileSync(`${fixture.dir}/README.md`, "utf8")).toBe("# demo\n");
  });

  it("soft reset keeps the changes staged and asks no confirmation", async () => {
    const target = fixture.git("rev-parse", "HEAD~1");
    host.ui.answerPick("soft");
    await host.commands.resetCurrentBranch({ id: target });
    expect(host.ui.confirms).toEqual([]);
    expect(head()).toBe(target);
  });

  it("merges a chosen branch into the current one", async () => {
    fixture.git("checkout", "-q", "-b", "side", "HEAD~1");
    host.ui.answerPick("main");
    const outcome = await host.commands.merge();
    expect(outcome?.kind).toBe("succeeded");
    expect(host.ui.picks[0]?.labels).not.toContain("side");
  });
});

describe("in-progress operations", () => {
  async function conflictingMerge(): Promise<void> {
    fixture.git("checkout", "-q", "-b", "left");
    fixture.write("conflict.txt", "left\n");
    fixture.git("add", ".");
    fixture.git("commit", "-q", "-m", "left");
    fixture.git("checkout", "-q", "main");
    fixture.write("conflict.txt", "right\n");
    fixture.git("add", ".");
    fixture.git("commit", "-q", "-m", "right");
    host.ui.answerPick("left");
    const outcome = await host.commands.merge();
    expect(outcome?.kind).toBe("failed");
  }

  it("shows the merge as in progress, can abort it with confirmation, and restores the branch", async () => {
    await conflictingMerge();
    expect((await host.state()).repoState).toBe("merging");
    const before = fixture.git("rev-parse", "main");
    host.ui.answerConfirm(true);
    const outcome = await host.commands.abortOperation();
    expect(outcome?.kind).toBe("succeeded");
    expect((await host.state()).repoState).toBe("clean");
    expect(head()).toBe(before);
  });

  it("does not abort when declined", async () => {
    await conflictingMerge();
    host.ui.answerConfirm(false);
    expect(await host.commands.abortOperation()).toBeUndefined();
    expect((await host.state()).repoState).toBe("merging");
  });

  it("refuses to continue while conflicts remain, then continues once resolved", async () => {
    await conflictingMerge();
    expect(await host.commands.continueOperation()).toBeUndefined();
    expect(host.ui.infos.at(-1)).toMatch(/nothing to continue/);
    fixture.write("conflict.txt", "resolved\n");
    fixture.git("add", "conflict.txt");
    const outcome = await host.commands.continueOperation();
    expect(outcome?.kind).toBe("succeeded");
    expect((await host.state()).repoState).toBe("clean");
  });

  it("reports nothing to abort on a clean repository", async () => {
    expect(await host.commands.abortOperation()).toBeUndefined();
    expect(host.ui.infos[0]).toMatch(/no operation in progress/);
  });
});

describe("clipboard", () => {
  it("copies the full hash and the subject", async () => {
    await host.commands.copyCommitHash({ id: head() });
    expect(host.ui.clipboard).toBe(head());
    await host.commands.copyCommitSubject({ id: head() });
    expect(host.ui.clipboard).toBe("Merge branch 'feature/login'");
  });
});

describe("one operation at a time", () => {
  it("rejects a second operation while the first is running", async () => {
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const first = host.runner.run("Slow", host.session, async () => {
      await gate;
      return { kind: "succeeded", stdout: "", stderr: "", exitCode: 0 };
    });
    const second = await host.runner.run("Fast", host.session, async () => ({
      kind: "succeeded",
      stdout: "",
      stderr: "",
      exitCode: 0,
    }));
    expect(second).toMatchObject({ kind: "rejected" });
    expect(host.operationUi.infos.at(-1)).toMatch(/Slow is still running/);
    release();
    expect((await first).kind).toBe("succeeded");
  });
});
