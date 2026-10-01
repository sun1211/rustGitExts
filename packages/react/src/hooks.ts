import { useCallback, useEffect, useRef, useState } from "react";
import type { GitRevision, ObjectId } from "@gitext/core/domain";
import type { GitRef } from "@gitext/core/domain";
import type { GitItemStatus } from "@gitext/core/domain";
import type { RepoState } from "@gitext/core/domain";
import type { RevisionFilter, AppSettings } from "@gitext/core/features";
import type { GraphRow } from "@gitext/core/features";
import { useGitExtClient } from "./context.js";

export interface AsyncState<T> {
  readonly data: T | undefined;
  readonly isLoading: boolean;
  readonly error: Error | undefined;
}

/**
 * Runs `load()` on mount and whenever `deps` change, and again every time a `repoChanged` event
 * arrives (architect §7.2-§7.3: stores invalidate on repoChanged). "Latest request wins": a
 * response from a superseded call is dropped (convention §11.3).
 */
export function useRepoQuery<T>(load: () => Promise<T>, deps: readonly unknown[]): AsyncState<T> & { readonly refetch: () => void } {
  const client = useGitExtClient();
  const [state, setState] = useState<AsyncState<T>>({ data: undefined, isLoading: true, error: undefined });
  const requestId = useRef(0);

  const run = useCallback(() => {
    const myRequestId = (requestId.current += 1);
    setState((previous) => ({ ...previous, isLoading: true }));
    load()
      .then((data) => {
        if (requestId.current === myRequestId) {
          setState({ data, isLoading: false, error: undefined });
        }
      })
      .catch((error: unknown) => {
        if (requestId.current === myRequestId) {
          setState({ data: undefined, isLoading: false, error: error instanceof Error ? error : new Error(String(error)) });
        }
      });
    // `deps` is caller-supplied on purpose (each use*Thing hook below picks its own dependency
    // list, e.g. a JSON-stringified filter) — this wrapper intentionally isn't statically analyzable.
  }, deps);

  useEffect(() => {
    run();
  }, [run]);

  useEffect(() => {
    return client.subscribeToEvents((name) => {
      if (name === "repoChanged") {
        run();
      }
    });
  }, [client, run]);

  return { ...state, refetch: run };
}

export interface RevisionsResult {
  readonly revisions: readonly GitRevision[];
  readonly graph: readonly GraphRow[];
  /** The checked-out commit, resolved with the page (set even on a detached HEAD). */
  readonly headId?: ObjectId;
}

/** Streams (currently: fetches in one shot — architect §7.2 streaming lands with a real transport) history for `filter`. */
export function useRevisions(filter: RevisionFilter): AsyncState<RevisionsResult> & { readonly refetch: () => void } {
  const client = useGitExtClient();
  return useRepoQuery(() => client.services.getRevisions(filter), [client, JSON.stringify(filter)]);
}

export function useStatus(): AsyncState<readonly GitItemStatus[]> & { readonly refetch: () => void } {
  const client = useGitExtClient();
  return useRepoQuery(() => client.services.getStatus(), [client]);
}

export function useRefs(): AsyncState<readonly GitRef[]> & { readonly refetch: () => void } {
  const client = useGitExtClient();
  return useRepoQuery(() => client.services.getRefs(), [client]);
}

/** The repo's mid-operation state (clean/merging/rebasing/...) — drives the busy banner + conflict panel. */
export function useRepoState(): AsyncState<RepoState> & { readonly refetch: () => void } {
  const client = useGitExtClient();
  return useRepoQuery(() => client.services.getRepoState(), [client]);
}

export interface UseSettingsResult {
  readonly settings: AppSettings | undefined;
  readonly isLoading: boolean;
  readonly update: (patch: Partial<AppSettings>) => Promise<void>;
}

export function useSettings(): UseSettingsResult {
  const client = useGitExtClient();
  const state = useRepoQuery(() => client.services.getSettings(), [client]);
  const { refetch } = state;
  // Settings saved elsewhere (the settings dialog, another window) arrive as a pushed event.
  useEffect(() => {
    return client.subscribeToEvents((name) => {
      if (name === "settingsChanged") {
        refetch();
      }
    });
  }, [client, refetch]);
  const update = useCallback(
    async (patch: Partial<AppSettings>) => {
      await client.services.updateSettings(patch);
      state.refetch();
    },
    [client, state],
  );
  return { settings: state.data, isLoading: state.isLoading, update };
}

export interface UseOperationResult<Args extends readonly unknown[]> {
  readonly run: (...args: Args) => Promise<void>;
  readonly isRunning: boolean;
  readonly error: Error | undefined;
}

/** Wraps a mutating call (`commit`, `stageFiles`, ...) with loading/error state for a dialog/button. */
export function useOperation<Args extends readonly unknown[]>(operation: (...args: Args) => Promise<unknown>): UseOperationResult<Args> {
  const [isRunning, setIsRunning] = useState(false);
  const [error, setError] = useState<Error | undefined>(undefined);

  const run = useCallback(
    async (...args: Args) => {
      setIsRunning(true);
      setError(undefined);
      try {
        await operation(...args);
      } catch (err) {
        setError(err instanceof Error ? err : new Error(String(err)));
      } finally {
        setIsRunning(false);
      }
    },
    [operation],
  );

  return { run, isRunning, error };
}
