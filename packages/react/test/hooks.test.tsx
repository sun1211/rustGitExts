import { describe, expect, it, vi } from "vitest";
import { renderHook, waitFor } from "@testing-library/react";
import { createElement, type ReactNode } from "react";
import { GitExtProvider, type GitExtClient, type GitExtServices } from "../src/context.js";
import { useOperation, useStatus } from "../src/hooks.js";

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
