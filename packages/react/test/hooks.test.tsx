import { describe, expect, it, vi } from "vitest";
import { renderHook, waitFor } from "@testing-library/react";
import { createElement, useRef, type ReactNode } from "react";
import { GitExtProvider, type GitExtClient, type GitExtServices } from "../src/context.js";
import type { GitRevision, ObjectId } from "@gitext/core/domain";
import type { GraphRow } from "@gitext/core/features";
import { useRevisions, mergeRevisionPage, repoStateDependencies, shouldReloadFor, useOperation, useRepoQuery, useRepoState, useSettings, useStatus, type QueryDependency } from "../src/hooks.js";

function makeClient(services: Partial<GitExtServices>, currentRepoId?: () => string | undefined): { client: GitExtClient; emit: (name: string, payload?: unknown) => void } {
  const listeners = new Set<(name: string, payload: unknown) => void>();
  const client: GitExtClient = {
    services: services as GitExtServices,
    subscribeToEvents: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    ...(currentRepoId === undefined ? {} : { currentRepoId }),
  };
  return { client, emit: (name, payload) => listeners.forEach((l) => l(name, payload)) };
}

function wrapper(client: GitExtClient) {
  return function Wrapper({ children }: { readonly children: ReactNode }) {
    return createElement(GitExtProvider, { client }, children);
  };
}

describe("useStatus", () => {
  it("loads status on mount", async () => {
    const getStatus = vi.fn().mockResolvedValue([{ name: "a.txt" }]);
    const { client } = makeClient({ getStatus });
    const { result } = renderHook(() => useStatus(), { wrapper: wrapper(client) });

    expect(result.current.isLoading).toBe(true);
    await waitFor(() => expect(result.current.isLoading).toBe(false));
    expect(result.current.data).toEqual([{ name: "a.txt" }]);
    expect(getStatus).toHaveBeenCalledTimes(1);
  });

  it("refetches when a repoChanged event arrives", async () => {
    const getStatus = vi.fn().mockResolvedValue([]);
    const { client, emit } = makeClient({ getStatus });
    const { result } = renderHook(() => useStatus(), { wrapper: wrapper(client) });
    await waitFor(() => expect(result.current.isLoading).toBe(false));

    emit("repoChanged", { repoId: "/repo" });
    await waitFor(() => expect(getStatus).toHaveBeenCalledTimes(2));
  });

  it("surfaces a rejected load as an error", async () => {
    const getStatus = vi.fn().mockRejectedValue(new Error("boom"));
    const { client } = makeClient({ getStatus });
    const { result } = renderHook(() => useStatus(), { wrapper: wrapper(client) });
    await waitFor(() => expect(result.current.error?.message).toBe("boom"));
  });
});

describe("repoChanged for a repository the client is not reading", () => {
  async function mountStatus(currentRepoId: (() => string | undefined) | undefined): Promise<{ getStatus: ReturnType<typeof vi.fn>; emit: (name: string, payload?: unknown) => void }> {
    const getStatus = vi.fn().mockResolvedValue([]);
    const { client, emit } = makeClient({ getStatus }, currentRepoId);
    const { result } = renderHook(() => useStatus(), { wrapper: wrapper(client) });
    await waitFor(() => expect(result.current.isLoading).toBe(false));
    expect(getStatus).toHaveBeenCalledTimes(1);
    return { getStatus, emit };
  }

  it("ignores an event whose repoId is another repository", async () => {
    const { getStatus, emit } = await mountStatus(() => "/work/a");
    emit("repoChanged", { repoId: "/work/b", reason: "worktree" });
    emit("repoChanged", { repoId: "/work/b", reason: "manual" });
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(getStatus).toHaveBeenCalledTimes(1);
  });

  it("reloads on an event for the current repository, however its path is spelled", async () => {
    const { getStatus, emit } = await mountStatus(() => "/work/a");
    emit("repoChanged", { repoId: "/work/a", reason: "manual" });
    await waitFor(() => expect(getStatus).toHaveBeenCalledTimes(2));
    emit("repoChanged", { repoId: "/work/a/", reason: "manual" });
    await waitFor(() => expect(getStatus).toHaveBeenCalledTimes(3));
  });

  it("reloads on an event without a repoId", async () => {
    const { getStatus, emit } = await mountStatus(() => "/work/a");
    emit("repoChanged", { reason: "manual" });
    await waitFor(() => expect(getStatus).toHaveBeenCalledTimes(2));
  });

  it("reloads when the client does not know its repository (the Dashboard)", async () => {
    const { getStatus, emit } = await mountStatus(() => undefined);
    emit("repoChanged", { repoId: "/work/b", reason: "manual" });
    await waitFor(() => expect(getStatus).toHaveBeenCalledTimes(2));
  });

  it("reloads on every event for a client without currentRepoId (the VS Code webview, tests)", async () => {
    const { getStatus, emit } = await mountStatus(undefined);
    emit("repoChanged", { repoId: "/work/b", reason: "manual" });
    await waitFor(() => expect(getStatus).toHaveBeenCalledTimes(2));
  });

  it("also guards the settings hook's reload on a repository event", async () => {
    const getSettings = vi.fn().mockResolvedValue({ values: {} });
    const { client, emit } = makeClient({ getSettings }, () => "/work/a");
    const { result } = renderHook(() => useSettings(), { wrapper: wrapper(client) });
    await waitFor(() => expect(result.current.isLoading).toBe(false));
    emit("repoChanged", { repoId: "/work/b", reason: "manual" });
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(getSettings).toHaveBeenCalledTimes(1);
    // A settings change is not about any repository: it still reloads
    emit("settingsChanged", {});
    await waitFor(() => expect(getSettings).toHaveBeenCalledTimes(2));
  });
});

describe("shouldReloadFor: reason × dependsOn", () => {
  const ALL_REASONS = ["watcher", "worktree", "config", "operation", "focus", "manual"] as const;
  const table: readonly { readonly dependsOn: readonly QueryDependency[]; readonly reloadsOn: readonly string[] }[] = [
    // Explicit requests (operation, focus, manual) reload whatever is listed
    { dependsOn: [], reloadsOn: ["operation", "focus", "manual"] },
    { dependsOn: ["history"], reloadsOn: ["watcher", "operation", "focus", "manual"] },
    { dependsOn: ["worktree"], reloadsOn: ["worktree", "operation", "focus", "manual"] },
    { dependsOn: ["config"], reloadsOn: ["config", "operation", "focus", "manual"] },
    { dependsOn: ["history", "config"], reloadsOn: ["watcher", "config", "operation", "focus", "manual"] },
    { dependsOn: ["history", "worktree", "config"], reloadsOn: ALL_REASONS },
  ];

  for (const row of table) {
    it(`dependsOn [${row.dependsOn.join(", ")}] reloads on: ${row.reloadsOn.join(", ")}`, () => {
      for (const reason of ALL_REASONS) {
        expect(shouldReloadFor({ reason }, row.dependsOn), `reason ${reason}`).toBe(row.reloadsOn.includes(reason));
      }
    });
  }

  it("reloads for a payload with no known reason (it cannot be shown to be irrelevant)", () => {
    expect(shouldReloadFor({}, [])).toBe(true);
    expect(shouldReloadFor({ reason: "somethingNew" }, [])).toBe(true);
    expect(shouldReloadFor(undefined, [])).toBe(true);
  });
});

describe("useRepoQuery dependsOn", () => {
  async function mount(options: Parameters<typeof useRepoQuery>[2]): Promise<{ load: ReturnType<typeof vi.fn>; emit: (name: string, payload?: unknown) => void }> {
    const load = vi.fn().mockResolvedValue("answer");
    const { client, emit } = makeClient({});
    const { result } = renderHook(() => useRepoQuery(load, [client], options), { wrapper: wrapper(client) });
    await waitFor(() => expect(result.current.isLoading).toBe(false));
    expect(load).toHaveBeenCalledTimes(1);
    return { load, emit };
  }

  it("skips a worktree event when the query depends on history only, and reloads on a watcher event", async () => {
    const { load, emit } = await mount({ dependsOn: ["history"] });
    emit("repoChanged", { reason: "worktree" });
    emit("repoChanged", { reason: "config" });
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(load).toHaveBeenCalledTimes(1);
    emit("repoChanged", { reason: "watcher" });
    await waitFor(() => expect(load).toHaveBeenCalledTimes(2));
  });

  it("always reloads on an explicit request, even for a query that lists nothing", async () => {
    const { load, emit } = await mount({ dependsOn: [] });
    emit("repoChanged", { reason: "manual" });
    await waitFor(() => expect(load).toHaveBeenCalledTimes(2));
  });

  it("keeps ignoreWorktreeChanges as an alias: history and config reload, worktree does not", async () => {
    const { load, emit } = await mount({ ignoreWorktreeChanges: true });
    emit("repoChanged", { reason: "worktree" });
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(load).toHaveBeenCalledTimes(1);
    emit("repoChanged", { reason: "config" });
    await waitFor(() => expect(load).toHaveBeenCalledTimes(2));
  });

  it("calls a dependsOn function when each event arrives, so it can look at the query's latest state", async () => {
    let clean = true;
    const { load, emit } = await mount({ dependsOn: () => (clean ? ["history"] : ["history", "worktree", "config"]) });
    emit("repoChanged", { reason: "worktree" });
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(load).toHaveBeenCalledTimes(1);
    clean = false;
    emit("repoChanged", { reason: "worktree" });
    await waitFor(() => expect(load).toHaveBeenCalledTimes(2));
  });
});

describe("useRepoState: saves only matter while an operation is in progress", () => {
  it("repoStateDependencies is history-only for a clean repository and everything otherwise", () => {
    expect(repoStateDependencies({ kind: "clean" })).toEqual(["history"]);
    expect(repoStateDependencies(undefined)).toEqual(["history", "worktree", "config"]);
    expect(repoStateDependencies({ kind: "merging", hasConflicts: true } as never)).toEqual(["history", "worktree", "config"]);
  });

  it("skips a worktree event while clean, and reloads on one once a merge is in progress", async () => {
    let answer: unknown = { kind: "clean" };
    const getRepoState = vi.fn(async () => answer);
    const { client, emit } = makeClient({ getRepoState: getRepoState as never });
    const { result } = renderHook(() => useRepoState(), { wrapper: wrapper(client) });
    await waitFor(() => expect(result.current.data?.kind).toBe("clean"));
    emit("repoChanged", { reason: "worktree" });
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(getRepoState).toHaveBeenCalledTimes(1);

    // A marker file appears (MERGE_HEAD): the watcher reports it as history, so the state is re-read
    answer = { kind: "merging", hasConflicts: true };
    emit("repoChanged", { reason: "watcher" });
    await waitFor(() => expect(result.current.data?.kind).toBe("merging"));
    expect(getRepoState).toHaveBeenCalledTimes(2);

    // Now every save reloads it: the conflict flag follows the index
    answer = { kind: "merging", hasConflicts: false };
    emit("repoChanged", { reason: "worktree" });
    await waitFor(() => expect(getRepoState).toHaveBeenCalledTimes(3));
  });
});

describe("useOperation", () => {
  it("tracks isRunning and forwards args to the wrapped operation", async () => {
    const commit = vi.fn().mockResolvedValue(undefined);
    const { result } = renderHook(() => useOperation(commit));

    expect(result.current.isRunning).toBe(false);
    await result.current.run("message");
    expect(commit).toHaveBeenCalledWith("message");
    expect(result.current.isRunning).toBe(false);
    expect(result.current.error).toBeUndefined();
  });

  it("captures a thrown error instead of throwing", async () => {
    const commit = vi.fn().mockRejectedValue(new Error("nope"));
    const { result } = renderHook(() => useOperation(commit));
    await result.current.run();
    await waitFor(() => expect(result.current.error?.message).toBe("nope"));
  });
});

describe("useStatus repoChanged coalescing", () => {
  const settle = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

  it("reloads at once for an explicit event, even right after a watcher burst started", async () => {
    const getStatus = vi.fn().mockResolvedValue([]);
    const { client, emit } = makeClient({ getStatus });
    const { result } = renderHook(() => useStatus(), { wrapper: wrapper(client) });
    await waitFor(() => expect(result.current.isLoading).toBe(false));

    emit("repoChanged", { reason: "watcher" });
    await waitFor(() => expect(getStatus).toHaveBeenCalledTimes(2));
    // Inside the watcher window: a Refresh must not wait for it
    emit("repoChanged", { reason: "manual" });
    await waitFor(() => expect(getStatus).toHaveBeenCalledTimes(3));
  });

  it("merges a burst of watcher events into one leading and one trailing reload", async () => {
    const getStatus = vi.fn().mockResolvedValue([]);
    const { client, emit } = makeClient({ getStatus });
    const { result } = renderHook(() => useStatus(), { wrapper: wrapper(client) });
    await waitFor(() => expect(result.current.isLoading).toBe(false));

    for (let index = 0; index < 5; index += 1) {
      emit("repoChanged", { reason: "watcher" });
    }
    await settle(400);
    // Mount + the first event + one trailing reload for the other four
    expect(getStatus).toHaveBeenCalledTimes(3);
  });

  it("does not reload after a lone watcher event once its window has passed", async () => {
    const getStatus = vi.fn().mockResolvedValue([]);
    const { client, emit } = makeClient({ getStatus });
    const { result } = renderHook(() => useStatus(), { wrapper: wrapper(client) });
    await waitFor(() => expect(result.current.isLoading).toBe(false));

    emit("repoChanged", { reason: "watcher" });
    await settle(400);
    expect(getStatus).toHaveBeenCalledTimes(2);
  });
});

describe("mergeRevisionPage (incremental useRevisions pages)", () => {
  const revisions = [{ objectId: "a" }, { objectId: "b" }, { objectId: "c" }] as unknown as readonly GitRevision[];
  const graph = [{ objectId: "a" }, { objectId: "b" }, { objectId: "c" }] as unknown as readonly GraphRow[];
  const base = { revisions, graph, headId: "a" as ObjectId };

  it("keeps the base's first `reused` rows and appends the rows sent", () => {
    const merged = mergeRevisionPage(base, { revisions: [{ objectId: "d" }] as unknown as readonly GitRevision[], graph: [{ objectId: "d" }] as unknown as readonly GraphRow[], headId: "a" as ObjectId, reused: 2 });
    expect(merged.revisions.map((revision) => revision.objectId)).toEqual(["a", "b", "d"]);
    expect(merged.graph.map((row) => row.objectId)).toEqual(["a", "b", "d"]);
    expect(merged.revisions[0]).toBe(revisions[0]);
  });

  it("returns the base itself when nothing changed", () => {
    expect(mergeRevisionPage(base, { revisions: [], graph: [], headId: "a" as ObjectId, reused: 3 })).toBe(base);
  });

  it("takes a full page as it is", () => {
    const page = { revisions: revisions.slice(0, 1), graph: graph.slice(0, 1) };
    expect(mergeRevisionPage(base, page)).toEqual(page);
  });
});

describe("useRepoQuery keeps the previous answer when a reload returns equal data", () => {
  it("returns one data reference across two loads of equal data, so a memoized child renders once", async () => {
    const getStatus = vi.fn(async () => [{ name: "a.txt" }, { name: "b.txt" }]);
    const { client, emit } = makeClient({ getStatus: getStatus as never });
    let childRenders = 0;
    const { result } = renderHook(
      () => {
        const query = useStatus();
        // What a `useMemo`/`memo` downstream of the answer does: it re-runs only when the reference changes
        const memoKey = useRef<unknown>(undefined);
        if (memoKey.current !== query.data) {
          memoKey.current = query.data;
          childRenders += 1;
        }
        return query;
      },
      { wrapper: wrapper(client) },
    );
    await waitFor(() => expect(result.current.data).toBeDefined());
    const first = result.current.data;
    emit("repoChanged", { reason: "manual" });
    await waitFor(() => expect(getStatus).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(result.current.isLoading).toBe(false));
    expect(result.current.data).toBe(first);
    expect(childRenders).toBe(1);
  });

  it("takes the new answer when the data differs", async () => {
    let answer = [{ name: "a.txt" }];
    const getStatus = vi.fn(async () => answer);
    const { client, emit } = makeClient({ getStatus: getStatus as never });
    const { result } = renderHook(() => useStatus(), { wrapper: wrapper(client) });
    await waitFor(() => expect(result.current.data).toEqual([{ name: "a.txt" }]));
    const first = result.current.data;
    answer = [{ name: "a.txt" }, { name: "b.txt" }];
    emit("repoChanged", { reason: "manual" });
    await waitFor(() => expect(result.current.data).toHaveLength(2));
    expect(result.current.data).not.toBe(first);
  });

  it("compareAnswers: false keeps today's behavior (a new object per load)", async () => {
    const load = vi.fn(async () => ({ same: true }));
    const { client, emit } = makeClient({});
    const { result } = renderHook(() => useRepoQuery(load, [client], { compareAnswers: false }), { wrapper: wrapper(client) });
    await waitFor(() => expect(result.current.data).toBeDefined());
    const first = result.current.data;
    emit("repoChanged", { reason: "manual" });
    await waitFor(() => expect(load).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(result.current.isLoading).toBe(false));
    expect(result.current.data).not.toBe(first);
  });
});

describe("manualReload: the caller decides when to reload", () => {
  it("never calls load on an event, and reports the reason of every event its dependencies accept", async () => {
    const load = vi.fn().mockResolvedValue("answer");
    const seen: (string | undefined)[] = [];
    const { client, emit } = makeClient({});
    const { result } = renderHook(() => useRepoQuery(load, [client], { dependsOn: ["history"], manualReload: true, onRepoChanged: (reason) => seen.push(reason) }), { wrapper: wrapper(client) });
    await waitFor(() => expect(result.current.isLoading).toBe(false));
    emit("repoChanged", { reason: "watcher" });
    emit("repoChanged", { reason: "operation" });
    // `dependsOn` still filters: a save and a config change are not reported
    emit("repoChanged", { reason: "worktree" });
    emit("repoChanged", { reason: "config" });
    await new Promise((resolve) => setTimeout(resolve, 60));
    expect(load).toHaveBeenCalledTimes(1);
    expect(seen).toEqual(["watcher", "operation"]);
    // The caller reloads when it wants to
    result.current.refetch();
    await waitFor(() => expect(load).toHaveBeenCalledTimes(2));
  });

  it("still ignores another repository's events", async () => {
    const load = vi.fn().mockResolvedValue("answer");
    const seen: unknown[] = [];
    const { client, emit } = makeClient({}, () => "/work/a");
    const { result } = renderHook(() => useRepoQuery(load, [client], { manualReload: true, onRepoChanged: (reason) => seen.push(reason) }), { wrapper: wrapper(client) });
    await waitFor(() => expect(result.current.isLoading).toBe(false));
    emit("repoChanged", { repoId: "/work/b", reason: "watcher" });
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(seen).toEqual([]);
  });

  it("useRevisions with onRepoChanged hands the event over instead of reloading", async () => {
    const getRevisions = vi.fn(async () => ({ revisions: [], graph: [], token: "t1" }));
    const seen: unknown[] = [];
    const { client, emit } = makeClient({ getRevisions: getRevisions as never });
    const { result } = renderHook(() => useRevisions({ maxCount: 10 } as never, { onRepoChanged: (reason) => seen.push(reason) }), { wrapper: wrapper(client) });
    await waitFor(() => expect(result.current.isLoading).toBe(false));
    emit("repoChanged", { reason: "watcher" });
    await new Promise((resolve) => setTimeout(resolve, 60));
    expect(getRevisions).toHaveBeenCalledTimes(1);
    expect(seen).toEqual(["watcher"]);
  });

  it("useRevisions without onRepoChanged reloads itself on a watcher event, as before", async () => {
    const getRevisions = vi.fn(async () => ({ revisions: [], graph: [], token: "t1" }));
    const { client, emit } = makeClient({ getRevisions: getRevisions as never });
    const { result } = renderHook(() => useRevisions({ maxCount: 10 } as never), { wrapper: wrapper(client) });
    await waitFor(() => expect(result.current.isLoading).toBe(false));
    emit("repoChanged", { reason: "watcher" });
    await waitFor(() => expect(getRevisions).toHaveBeenCalledTimes(2));
  });
});
