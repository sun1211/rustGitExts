/** Data hooks for the Browse screen: each owns one slice of host data and keeps it fresh. */
import { useCallback, useEffect, useRef, useState } from "react";
import {
  HOST_EVENTS,
  type BrowseStateModel,
  type ChangedFilesModel,
  type CommitDetailModel,
  type GridRowModel,
  type RepoChangedPayload,
  type RevisionPageModel,
} from "../../shared/service-contract.js";
import { useRuntime } from "../runtime.js";
import type { ViewState } from "../view-state.js";

/** Rows read per request; each "load more" asks for this many more from the top of history. */
export const PAGE_SIZE = 500;

export function describeError(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** The toolbar's state; refreshed when the host pushes `stateChanged`. */
export function useBrowseState(): BrowseStateModel | undefined {
  const { services, onEvent } = useRuntime();
  const [state, setState] = useState<BrowseStateModel | undefined>(undefined);
  useEffect(() => {
    let cancelled = false;
    void services.getState().then((loaded) => {
      if (!cancelled) {
        setState(loaded);
      }
    });
    const stop = onEvent(HOST_EVENTS.stateChanged, (payload) => setState(payload as BrowseStateModel));
    return () => {
      cancelled = true;
      stop();
    };
  }, [services, onEvent]);
  return state;
}

/** Bumps a counter whenever the repository changes; `historyOnly` ignores working-tree-only changes. */
export function useRepoChangeCounter(historyOnly: boolean): number {
  const { onEvent } = useRuntime();
  const [counter, setCounter] = useState(0);
  useEffect(
    () =>
      onEvent(HOST_EVENTS.repoChanged, (payload) => {
        const change = payload as RepoChangedPayload;
        if (!historyOnly || change.historyChanged) {
          setCounter((value) => value + 1);
        }
      }),
    [onEvent, historyOnly],
  );
  return counter;
}

export interface RevisionFeed {
  readonly rows: readonly GridRowModel[];
  readonly maxLanes: number;
  readonly headId: string | undefined;
  readonly hasMore: boolean;
  readonly isLoading: boolean;
  readonly error: string | undefined;
  loadMore(): void;
  reload(): void;
}

const EMPTY_PAGE: RevisionPageModel = { rows: [], hasMore: false, maxLanes: 1, headId: undefined };

/**
 * Revisions for the current filter. Newer requests win: a slow answer to an older filter is dropped
 * (the user typed another letter). "Load more" re-asks for a larger page, as the desktop grid does.
 */
export function useRevisionFeed(
  view: ViewState,
  activeRepo: string | undefined,
  changeToken: number,
): RevisionFeed {
  const { services } = useRuntime();
  const [page, setPage] = useState<RevisionPageModel>(EMPTY_PAGE);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | undefined>(undefined);
  const [paging, setPaging] = useState({ key: "", count: PAGE_SIZE });
  const [reloadToken, setReloadToken] = useState(0);
  const requestId = useRef(0);

  // A different query or repository starts again from the first page (derived, so it costs no second request)
  const queryKey = `${activeRepo ?? ""}|${view.filterText}|${view.allBranches}|${view.firstParentOnly}|${view.hideMerges}`;
  const count = paging.key === queryKey ? paging.count : PAGE_SIZE;

  useEffect(() => {
    if (activeRepo === undefined) {
      setPage(EMPTY_PAGE);
      setError(undefined);
      return;
    }
    requestId.current += 1;
    const mine = requestId.current;
    setIsLoading(true);
    // Debounce typing: the host runs git per request
    const delay = view.filterText.length > 0 ? 250 : 0;
    const timer = setTimeout(() => {
      void services
        .getRevisions({
          text: view.filterText,
          allBranches: view.allBranches,
          firstParentOnly: view.firstParentOnly,
          hideMerges: view.hideMerges,
          maxCount: count,
        })
        .then((result) => {
          if (requestId.current === mine) {
            setPage(result);
            setError(undefined);
            setIsLoading(false);
          }
        })
        .catch((failure: unknown) => {
          if (requestId.current === mine) {
            setError(describeError(failure));
            setIsLoading(false);
          }
        });
    }, delay);
    return () => clearTimeout(timer);
    // `changeToken` and `reloadToken` intentionally retrigger the same query
  }, [
    services,
    activeRepo,
    view.filterText,
    view.allBranches,
    view.firstParentOnly,
    view.hideMerges,
    count,
    changeToken,
    reloadToken,
  ]);

  const loadMore = useCallback(() => {
    // Ignore while a page is in flight, or there is nothing more: scroll events fire in bursts
    if (!isLoading && page.hasMore) {
      setPaging({ key: queryKey, count: count + PAGE_SIZE });
    }
  }, [isLoading, page.hasMore, queryKey, count]);
  const reload = useCallback(() => setReloadToken((value) => value + 1), []);

  return {
    rows: page.rows,
    maxLanes: page.maxLanes,
    headId: page.headId,
    hasMore: page.hasMore,
    isLoading,
    error,
    loadMore,
    reload,
  };
}

export type Loadable<T> =
  | { readonly kind: "loading" }
  | { readonly kind: "ready"; readonly value: T }
  | { readonly kind: "error"; readonly message: string };

const LOADING: Loadable<never> = { kind: "loading" };

/** Details of the selected commit, or the working-tree changes for the "uncommitted" row. */
export function useCommitDetails(
  selectedId: string | undefined,
  isWorktree: boolean,
  changeToken: number,
): Loadable<CommitDetailModel> | undefined {
  const { services } = useRuntime();
  const [result, setResult] = useState<Loadable<CommitDetailModel>>(LOADING);
  useEffect(() => {
    if (selectedId === undefined || isWorktree) {
      return;
    }
    let cancelled = false;
    setResult((previous) =>
      previous.kind === "ready" && previous.value.id === selectedId ? previous : LOADING,
    );
    void services
      .getCommit(selectedId)
      .then((value) => {
        if (!cancelled) {
          setResult({ kind: "ready", value });
        }
      })
      .catch((failure: unknown) => {
        if (!cancelled) {
          setResult({ kind: "error", message: describeError(failure) });
        }
      });
    return () => {
      cancelled = true;
    };
  }, [services, selectedId, isWorktree, changeToken]);
  if (selectedId === undefined || isWorktree) {
    return undefined;
  }
  return result;
}

export function useWorkingChanges(
  enabled: boolean,
  changeToken: number,
): Loadable<ChangedFilesModel> | undefined {
  const { services } = useRuntime();
  const [result, setResult] = useState<Loadable<ChangedFilesModel>>(LOADING);
  useEffect(() => {
    if (!enabled) {
      return;
    }
    let cancelled = false;
    void services
      .getWorkingChanges()
      .then((value) => {
        if (!cancelled) {
          setResult({ kind: "ready", value });
        }
      })
      .catch((failure: unknown) => {
        if (!cancelled) {
          setResult({ kind: "error", message: describeError(failure) });
        }
      });
    return () => {
      cancelled = true;
    };
  }, [services, enabled, changeToken]);
  return enabled ? result : undefined;
}
