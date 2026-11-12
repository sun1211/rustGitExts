import { useCallback, useEffect, useRef, useState } from "react";
import type { GitRevision, ObjectId } from "@gitext/core/domain";
import type { GitRef } from "@gitext/core/domain";
import type { GitItemStatus } from "@gitext/core/domain";
import type { RepoState } from "@gitext/core/domain";
import type { RevisionFilter, AppSettings } from "@gitext/core/features";
import type { GraphRow } from "@gitext/core/features";
import { dependencyOf, isSameData, isSameRepoId, toRepoChangedReason, type RepoChangedReason } from "@gitext/core/features";
import { useGitExtClient, type GitExtClient } from "./context.js";

export interface AsyncState<T> {
  readonly data: T | undefined;
  readonly isLoading: boolean;
  readonly error: Error | undefined;
}

/** After a reload starts, further events within this window share one trailing reload. */
const REPO_CHANGED_COALESCE_MS = 250;

/** What a query's answer can depend on (see core's `dependencyOf`): the part of a repository a change touched. */
export type QueryDependency = "history" | "worktree" | "config";

const ALL_DEPENDENCIES: readonly QueryDependency[] = ["history", "worktree", "config"];
/** What `ignoreWorktreeChanges` has always meant: everything but working-tree files and the index. */
const WITHOUT_WORKTREE: readonly QueryDependency[] = ["history", "config"];

/**
 * Runs `load()` on mount and whenever `deps` change, and again every time a `repoChanged` event
 * arrives (architect §7.2-§7.3: stores invalidate on repoChanged). "Latest request wins": a
 * response from a superseded call is dropped (convention §11.3).
 */
export interface RepoQueryOptions {
  /**
   * Which kinds of change reload this query. Default: all of them. An answer that cannot change on a save
   * (the commit list, refs, remotes) names what it does depend on, and the rest skip it:
   *
   * - `history`: commits, refs, the stash, repository-state markers (reason `watcher`);
   * - `worktree`: working-tree files and the index (reason `worktree`);
   * - `config`: `.git/config`, `.gitmodules`, linked worktrees (reason `config`).
   *
   * An explicit request (`operation`, `focus`, `manual`: Refresh, a finished operation) always reloads,
   * whatever is listed. A function is called when each event arrives, so a query can depend on its own
   * last answer (the repository state reloads on every save only while a merge or rebase is in progress).
   */
  readonly dependsOn?: readonly QueryDependency[] | (() => readonly QueryDependency[]);
  /**
   * Skip the reload when only working-tree files or the index changed (`repoChanged` with reason
   * `worktree`). An alias for `dependsOn: ["history", "config"]`; `dependsOn` wins when both are given.
   */
  readonly ignoreWorktreeChanges?: boolean;
  /**
   * Keep the previous answer (the very same object) when a reload returns equal data (default `true`). Everything
   * memoized on it downstream then does nothing: refs → the sidebar tree and every ref label, the overview → the
   * remote colors of every grid row. The comparison costs O(size of the answer) (about 4 ms for 7,000 refs); a query
   * that already returns the same object when nothing changed (`useRevisions`) turns it off.
   */
  readonly compareAnswers?: boolean;
  /**
   * Events never call `load`: the query tells `onRepoChanged` (every event its dependencies accept, with its reason)
   * and the caller reloads with `refetch`, whenever and however it chooses. For a query whose reload should depend on
   * state the hook cannot see: the revision list reads only as many rows as the viewport needs after a change.
   * Without it, behavior is as it always was.
   */
  readonly manualReload?: boolean;
  readonly onRepoChanged?: ((reason: RepoChangedReason | undefined) => void) | undefined;
}

/**
 * Whether a `repoChanged` payload should reload a query that depends on `dependsOn`. A payload without a
 * known reason, and every explicit reason, reloads.
 */
export function shouldReloadFor(payload: unknown, dependsOn: readonly QueryDependency[]): boolean {
  const reason = toRepoChangedReason(typeof payload === "object" && payload !== null ? (payload as { readonly reason?: unknown }).reason : undefined);
  if (reason === undefined) {
    return true;
  }
  const dependency = dependencyOf(reason);
  return dependency === "explicit" || dependsOn.includes(dependency);
}

function resolveDependencies(options: RepoQueryOptions): readonly QueryDependency[] {
  const declared = options.dependsOn;
  if (declared !== undefined) {
    return typeof declared === "function" ? declared() : declared;
  }
  return options.ignoreWorktreeChanges === true ? WITHOUT_WORKTREE : ALL_DEPENDENCIES;
}

export function useRepoQuery<T>(load: () => Promise<T>, deps: readonly unknown[], options: RepoQueryOptions = {}): AsyncState<T> & { readonly refetch: () => void } {
  const client = useGitExtClient();
  const [state, setState] = useState<AsyncState<T>>({ data: undefined, isLoading: true, error: undefined });
  const requestId = useRef(0);
  const compareAnswers = options.compareAnswers !== false;
  // Read when an event arrives, so a `dependsOn` function sees the query's latest answer
  const optionsRef = useRef(options);
  optionsRef.current = options;

  const run = useCallback(() => {
    const myRequestId = (requestId.current += 1);
    setState((previous) => ({ ...previous, isLoading: true }));
    load()
      .then((data) => {
        if (requestId.current === myRequestId) {
          // An equal answer keeps the previous object: nothing downstream re-renders for a reload that found nothing new
          setState((previous) => (compareAnswers && previous.data !== undefined && isSameData(previous.data, data) ? { data: previous.data, isLoading: false, error: undefined } : { data, isLoading: false, error: undefined }));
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
      // A background repository tab's watcher fires too: its change is not about the repository this reads
      if (isForAnotherRepository(client, payload)) {
        return;
      }
      if (!shouldReloadFor(payload, resolveDependencies(optionsRef.current))) {
        return;
      }
      if (optionsRef.current.manualReload === true) {
        // The caller decides what to reload and when; this only reports that something relevant happened
        optionsRef.current.onRepoChanged?.(toRepoChangedReason(typeof payload === "object" && payload !== null ? (payload as { readonly reason?: unknown }).reason : undefined));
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
  }, [client, run]);

  return { ...state, refetch: run };
}

/**
 * True when `payload` names a repository and the client says it is reading a different one. Either side
 * unknown (no `repoId` in the event, no `currentRepoId` on the client, or the Dashboard) means "reload",
 * which is what every client did before this check existed.
 */
function isForAnotherRepository(client: GitExtClient, payload: unknown): boolean {
  const eventRepoId = typeof payload === "object" && payload !== null ? (payload as { readonly repoId?: unknown }).repoId : undefined;
  if (typeof eventRepoId !== "string") {
    return false;
  }
  const current = client.currentRepoId?.();
  return current !== undefined && !isSameRepoId(current, eventRepoId);
}

/** A `repoChanged` payload raised by the file watcher (as opposed to an explicit refresh or operation). */
function isWatcherEvent(payload: unknown): boolean {
  return typeof payload === "object" && payload !== null && (payload as { readonly reason?: unknown }).reason === "watcher";
}

export interface RevisionsResult {
  readonly revisions: readonly GitRevision[];
  readonly graph: readonly GraphRow[];
  /** The checked-out commit, resolved with the page (set even on a detached HEAD). */
  readonly headId?: ObjectId;
}

/** Streams (currently: fetches in one shot — architect §7.2 streaming lands with a real transport) history for `filter`. */
export interface UseRevisionsOptions {
  /**
   * Called instead of reloading when a history change arrives; the caller then reloads with `refetch` (the same rows)
   * or with a different filter (fewer rows). Without it the list reloads itself, as it always did.
   */
  readonly onRepoChanged?: ((reason: RepoChangedReason | undefined) => void) | undefined;
}

export function useRevisions(filter: RevisionFilter, options: UseRevisionsOptions = {}): AsyncState<RevisionsResult> & { readonly refetch: () => void } {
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
  // The commit list depends on commits and refs alone: a working-tree save or a config edit must not re-read it
  // `mergeRevisionPage` already returns the same object when nothing changed, so no equality scan of up to 50k rows
  return useRepoQuery(load, [client, JSON.stringify(filter)], {
    dependsOn: ["history"],
    compareAnswers: false,
    manualReload: options.onRepoChanged !== undefined,
    onRepoChanged: options.onRepoChanged,
  });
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
  // Branches, tags and remote-tracking refs are refs: a working-tree save or a config edit cannot change them
  return useRepoQuery(() => client.services.getRefs(), [client], { dependsOn: ["history"] });
}

/**
 * What the repository state (clean / merging / rebasing / …) depends on, given its last answer.
 *
 * Its probes (`MERGE_HEAD` and the other markers, `bisect log`, `am --show-current-patch`) can only change when a
 * marker file appears or goes in the git dir, and the git-dir watcher reports those as `watcher` (history). So on a
 * clean repository a saved file cannot change the answer, and it skips saves. While an operation is in progress its
 * `hasConflicts` follows the index, so it then reloads on every save, as before. With no answer yet it reloads on everything.
 */
export function repoStateDependencies(state: RepoState | undefined): readonly QueryDependency[] {
  return state?.kind === "clean" ? ["history"] : ALL_DEPENDENCIES;
}

/** The repo's mid-operation state (clean/merging/rebasing/...) — drives the busy banner + conflict panel. */
export function useRepoState(): AsyncState<RepoState> & { readonly refetch: () => void } {
  const client = useGitExtClient();
  // The function is called when an event arrives, so it reads the latest answer through a ref
  const latest = useRef<RepoState | undefined>(undefined);
  const query = useRepoQuery(() => client.services.getRepoState(), [client], { dependsOn: () => repoStateDependencies(latest.current) });
  latest.current = query.data;
  return query;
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
