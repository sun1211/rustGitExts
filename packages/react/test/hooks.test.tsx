import { describe, expect, it, vi } from "vitest";
import { renderHook, waitFor } from "@testing-library/react";
import { createElement, type ReactNode } from "react";
import { GitExtProvider, type GitExtClient, type GitExtServices } from "../src/context.js";
import type { GitRevision, ObjectId } from "@gitext/core/domain";
import type { GraphRow } from "@gitext/core/features";
import { mergeRevisionPage, useOperation, useStatus } from "../src/hooks.js";

function makeClient(services: Partial<GitExtServices>): { client: GitExtClient; emit: (name: string, payload?: unknown) => void } {
  const listeners = new Set<(name: string, payload: unknown) => void>();
  const client: GitExtClient = {
    services: services as GitExtServices,
    subscribeToEvents: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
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
