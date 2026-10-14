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

/** After a reload starts, further events within this window share one trailing reload. */
const REPO_CHANGED_COALESCE_MS = 250;

/**
 * Runs `load()` on mount and whenever `deps` change, and again every time a `repoChanged` event
 * arrives (architect §7.2-§7.3: stores invalidate on repoChanged). "Latest request wins": a
 * response from a superseded call is dropped (convention §11.3).
 */
export interface RepoQueryOptions {
  /**
   * Skip the reload when only working-tree files or the index changed (`repoChanged` with reason
   * `worktree`): for data that depends on commits and refs alone, like the revision list, where a
   * reload on every editor save re-read the whole history for nothing.
   */
  readonly ignoreWorktreeChanges?: boolean;
}

export function useRepoQuery<T>(load: () => Promise<T>, deps: readonly unknown[], options: RepoQueryOptions = {}): AsyncState<T> & { readonly refetch: () => void } {
  const client = useGitExtClient();
  const [state, setState] = useState<AsyncState<T>>({ data: undefined, isLoading: true, error: undefined });
  const requestId = useRef(0);
  const ignoreWorktreeChanges = options.ignoreWorktreeChanges === true;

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
    let timer: ReturnType<typeof setTimeout> | undefined;
    let pending = false;
    const off = client.subscribeToEvents((name, payload) => {
      if (name !== "repoChanged") {
        return;
      }
      if (ignoreWorktreeChanges && isWorktreeOnly(payload)) {
        return;
      }
      // An explicit request (Refresh, a finished operation, window focus) reloads at once and also covers any
      // watcher reload still waiting: it must never be held back by an earlier burst
      if (!isWatcherEvent(payload)) {
        pending = false;
        run();
        return;
      }
      // The file watcher raises bursts (one per file an operation wrote, often after the operation's own event).
      // The first reloads at once; the rest arriving within the window make a single trailing reload
      if (timer === undefined) {
        run();
        timer = setTimeout(() => {
          timer = undefined;
          if (pending) {
            pending = false;
            run();
          }
        }, REPO_CHANGED_COALESCE_MS);
      } else {
        pending = true;
      }
    });
    return () => {
      clearTimeout(timer);
      off();
    };
  }, [client, run, ignoreWorktreeChanges]);

  return { ...state, refetch: run };
}

/** A `repoChanged` payload raised by the file watcher (as opposed to an explicit refresh or operation). */
function isWatcherEvent(payload: unknown): boolean {
  return typeof payload === "object" && payload !== null && (payload as { readonly reason?: unknown }).reason === "watcher";
}

/** A `repoChanged` payload that says only working-tree files or the index changed. */
function isWorktreeOnly(payload: unknown): boolean {
  return typeof payload === "object" && payload !== null && (payload as { readonly reason?: unknown }).reason === "worktree";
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
  // The last page received, as the base of the next request: "load more" and refreshes then carry only
  // the rows that changed instead of the whole loaded history again (core `IncrementalPageOptions`)
  const held = useRef<HeldPage | undefined>(undefined);
  const load = async (): Promise<RevisionsResult> => {
    // Captured now: the reply's `reused` rows are counted from this very page, whatever arrives meanwhile
    const base = held.current;
    const page = await client.services.getRevisions(filter, { base: base === undefined ? undefined : { token: base.token, count: base.result.revisions.length } });
    const result = mergeRevisionPage(base?.result, page);
    // A page without a token (superseded by a newer request) cannot serve as a base
    if (page.token !== undefined) {
      held.current = { token: page.token, result };
    }
    return result;
  };
  // History only changes with commits/refs: a working-tree save must not re-read it
  return useRepoQuery(load, [client, JSON.stringify(filter)], { ignoreWorktreeChanges: true });
}

interface HeldPage {
  readonly token: string;
  readonly result: RevisionsResult;
}

/**
 * The full page from an incremental reply: the base's first `reused` rows (kept as the very same
 * objects) followed by the rows sent. Nothing changed at all → the base itself, so everything
 * memoized on the page (grid rows, graph spans) stays as it is.
 */
export function mergeRevisionPage(
  base: RevisionsResult | undefined,
  page: RevisionsResult & { readonly reused?: number },
): RevisionsResult {
  const reused = page.reused ?? 0;
  if (base === undefined || reused === 0) {
    return withHead(page.revisions, page.graph, page.headId);
  }
  if (reused === base.revisions.length && page.revisions.length === 0 && base.headId === page.headId) {
    return base;
  }
  const revisions = base.revisions.slice(0, reused).concat(page.revisions);
  const graph = base.graph.slice(0, reused).concat(page.graph);
  return withHead(revisions, graph, page.headId);
}

function withHead(revisions: readonly GitRevision[], graph: readonly GraphRow[], headId: ObjectId | undefined): RevisionsResult {
  if (headId === undefined) {
    return { revisions, graph };
  }
  return { revisions, graph, headId };
}

export function useStatus(): AsyncState<readonly GitItemStatus[]> & { readonly refetch: () => void } {
  const client = useGitExtClient();
  return useRepoQuery(() => client.services.getStatus(), [client]);
}

export function useRefs(): AsyncState<readonly GitRef[]> & { readonly refetch: () => void } {
  const client = useGitExtClient();
  return useRepoQuery(() => client.services.getRefs(), [client], { ignoreWorktreeChanges: true });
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
