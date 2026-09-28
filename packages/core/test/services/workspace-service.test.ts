import { describe, expect, it } from "vitest";
import { WorkspaceService } from "../../src/services/workspace-service.js";
import { RepoHistoryService } from "../../src/services/repo-history-service.js";
import { FakeClock, FakeGitRepository, FakeKeyValueStore } from "../../src/testing/fakes.js";

function makeWorkspace() {
  const history = new RepoHistoryService(new FakeKeyValueStore(), new FakeClock());
  const createRepository = (workingDir: string) => new FakeGitRepository(workingDir);
  return { workspace: new WorkspaceService({ createRepository, clock: new FakeClock(), history }), history };
}

describe("WorkspaceService", () => {
  it("opening a repo makes it current and wires every sub-service", () => {
    const { workspace } = makeWorkspace();
    const session = workspace.openRepository("/repo-a");
    expect(session.workingDir).toBe("/repo-a");
    expect(workspace.getCurrent()).toBe(session);
    expect(session.commit).toBeDefined();
    expect(session.staging).toBeDefined();
    expect(session.branch).toBeDefined();
  });

  it("reopening the same repo returns the same session instance", () => {
    const { workspace } = makeWorkspace();
    const first = workspace.openRepository("/repo-a");
    const second = workspace.openRepository("/repo-a");
    expect(first).toBe(second);
  });

  it("opening a second repo switches current but keeps the first session alive", () => {
    const { workspace } = makeWorkspace();
    const first = workspace.openRepository("/repo-a");
    const second = workspace.openRepository("/repo-b");
    expect(workspace.getCurrent()).toBe(second);
    expect(workspace.openRepository("/repo-a")).toBe(first);
  });

  it("closeRepository drops the session and clears current if it was current", () => {
    const { workspace } = makeWorkspace();
    workspace.openRepository("/repo-a");
    workspace.closeRepository("/repo-a");
    expect(workspace.getCurrent()).toBeUndefined();
  });

  it("closing a background session leaves the current one, and its identity, untouched", () => {
    const { workspace } = makeWorkspace();
    workspace.openRepository("/repo-a");
    const current = workspace.openRepository("/repo-b"); // /repo-b is now current
    const seen: (string | undefined)[] = [];
    workspace.onCurrentChanged((session) => seen.push(session?.workingDir));

    workspace.closeRepository("/repo-a");

    // The exact same session object (same repository, branch, staging, ... instances) stays current
    expect(workspace.getCurrent()).toBe(current);
    // No "current changed"/refresh notification fires for a repo that was never the current one
    expect(seen).toEqual([]);
    // Reopening the closed repo builds a fresh session; /repo-b's was never touched
    expect(workspace.openRepository("/repo-b")).toBe(current);
  });

  it("records the repo in history on open", () => {
    const { workspace, history } = makeWorkspace();
    workspace.openRepository("/repo-a");
    expect(history.getRecent().map((e) => e.path)).toEqual(["/repo-a"]);
  });

  it("listOpen reports every open session, oldest first, and drops closed ones", () => {
    const { workspace } = makeWorkspace();
    workspace.openRepository("/repo-a");
    workspace.openRepository("/repo-b");
    expect(workspace.listOpen()).toEqual(["/repo-a", "/repo-b"]);
    workspace.closeRepository("/repo-a");
    expect(workspace.listOpen()).toEqual(["/repo-b"]);
  });

  it("notifies onCurrentChanged listeners", () => {
    const { workspace } = makeWorkspace();
    const seen: (string | undefined)[] = [];
    workspace.onCurrentChanged((session) => seen.push(session?.workingDir));
    workspace.openRepository("/repo-a");
    expect(seen).toEqual(["/repo-a"]);
  });

  it("notifies onSessionClosed for any closed repo, including a backgrounded one that was never current", () => {
    const { workspace } = makeWorkspace();
    workspace.openRepository("/repo-a");
    workspace.openRepository("/repo-b"); // current
    const closed: string[] = [];
    workspace.onSessionClosed((repoId) => closed.push(repoId));
    workspace.closeRepository("/repo-a");
    expect(closed).toEqual(["/repo-a"]);
  });
});
