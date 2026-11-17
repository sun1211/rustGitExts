/** Data hooks for the Browse screen: each owns one slice of host data and keeps it fresh. */
import { useCallback, useEffect, useRef, useState } from "react";
import {
  DEFAULT_APPEARANCE,
  HOST_EVENTS,
  type AppearanceModel,
  type BrowseRequest,
  type BrowseStateModel,
  type ChangedFilesModel,
  type CommitDetailModel,
  type GridRowModel,
  type RepoChangedPayload,
  type RevisionFilterModel,
  type RevisionPageBaseModel,
  type RevisionPageModel,
  type RevisionRequest,
} from "../../shared/service-contract.js";
import { useRuntime } from "../runtime.js";

/** Rows read per request; each "load more" asks for this many more from the top of history (the desktop's page). */
export const PAGE_SIZE = 1000;
/** How many extra pages the HEAD jump may load to reach a checked-out commit deep in history (as the desktop). */
export const MAX_HEAD_JUMP_PAGES = 5;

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
  readonly headId: string | undefined;
  readonly hasMore: boolean;
  readonly isLoading: boolean;
  /** A page of the current filter has arrived (an empty history counts): until then nothing is known. */
  readonly isLoaded: boolean;
  /**
   * HEAD is known but not among the loaded rows yet and is being located (the HEAD jump). Until it lands the
   * graph cannot tell the active branch from the others, and the default selection waits for it.
   */
  readonly isHeadPending: boolean;
  /** Where the requested commit (`reveal`) stands: loading it, loaded (select it now), or out of reach. */
  readonly reveal: RevealStatus;
  readonly error: string | undefined;
  loadMore(): void;
  reload(): void;
}

/** A commit a command asked the grid to show (Go to commit…, parent, merge base…); `nonce` tells repeats apart. */
export interface RevealTarget {
  readonly id: string;
  readonly nonce: number;
}

export type RevealStatus =
  | { readonly kind: "none" }
  | { readonly kind: "pending"; readonly nonce: number }
  | { readonly kind: "loaded"; readonly id: string; readonly nonce: number }
  | { readonly kind: "missing"; readonly id: string; readonly nonce: number };

const EMPTY_PAGE: RevisionPageModel = { rows: [], hasMore: false, headId: undefined };

/** One run of a jump (HEAD or a requested commit): where it was found (the page count that includes it), or not. */
interface Lookup {
  readonly key: string;
  readonly status: "running" | "found" | "missing";
  readonly target?: number;
}

/** Not run yet, still asking the host, or found but the widened page has not arrived. */
function isLookupPending(lookup: Lookup | undefined, page: RevisionPageModel): boolean {
  if (lookup === undefined || lookup.status === "running") {
    return true;
  }
  return lookup.status === "found" && page.rows.length < (lookup.target ?? 0);
}

/** HEAD is known, not among `page`'s rows, and more history exists below them. */
export function isHeadMissing(page: RevisionPageModel): boolean {
  return page.headId !== undefined && page.hasMore && !page.rows.some((row) => row.id === page.headId);
}

/** The page count that includes row `index` (0-based), rounded up to whole pages so "load more" keeps its steps. */
export function countToInclude(index: number, current: number): number {
  return Math.max(current, (Math.floor(index / PAGE_SIZE) + 1) * PAGE_SIZE);
}

/** The page held as the base of the next request: the host then sends only the rows that changed. */
export function pageBaseOf(page: RevisionPageModel): RevisionPageBaseModel | undefined {
  if (page.token === undefined) {
    return undefined;
  }
  return { token: page.token, count: page.rows.length };
}

/**
 * The full page from the host's reply to a request based on `base`: the first `reused` rows of `base` (the very
 * same objects) followed by the rows sent. When nothing changed the row list itself is kept, so everything
 * memoized on it (the graph model, the visible rows) stays as it is.
 */
export function mergeRevisionPage(base: RevisionPageModel, reply: RevisionPageModel): RevisionPageModel {
  const { reused = 0, ...page } = reply;
  if (reused === 0) {
    return page;
  }
  if (reused === base.rows.length && page.rows.length === 0) {
    return { ...page, rows: base.rows };
  }
  return { ...page, rows: base.rows.slice(0, reused).concat(page.rows) };
}

/**
 * The filter as far as the history is concerned. In smart mode, or with nothing typed, the field's text and the
 * toggles that qualify it change nothing git is asked, so they must not change the request either: a keystroke in
 * smart mode would otherwise read the whole history again for an answer that cannot differ.
 */
export function toHistoryFilter(filter: RevisionFilterModel): RevisionFilterModel {
  // Nothing narrows the grid by text: drop the text and every toggle that only qualifies it
  if (filter.smart || filter.text.trim().length === 0) {
    return { ...filter, text: "", matchCase: false, wholeWord: false, regex: false, smart: false };
  }
  return filter;
}

/** The request for the current filter (the host maps it exactly as the desktop's `toRevisionFilter`). */
export function toRequest(filter: RevisionFilterModel, maxCount: number): RevisionRequest {
  return { ...filter, maxCount };
}

/** Everything that changes the history's identity: another value starts again from the first page. */
function filterKey(activeRepo: string | undefined, filter: RevisionFilterModel): string {
  return `${activeRepo ?? ""}|${JSON.stringify(filter)}`;
}

/**
 * Revisions for the current filter. Newer requests win: a slow answer to an older filter is dropped
 * (the user typed another letter). "Load more" re-asks for a larger page, as the desktop grid does.
 */
export function useRevisionFeed(
  fieldFilter: RevisionFilterModel,
  activeRepo: string | undefined,
  changeToken: number,
  revealTarget?: RevealTarget,
): RevisionFeed {
  const { services } = useRuntime();
  const [loaded, setLoaded] = useState<{ readonly key: string; readonly page: RevisionPageModel }>({
    key: "",
    page: EMPTY_PAGE,
  });
  // Each jump runs once per (query, commit) pair, never in a loop
  const [headLookup, setHeadLookup] = useState<Lookup | undefined>(undefined);
  const [revealLookup, setRevealLookup] = useState<Lookup | undefined>(undefined);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | undefined>(undefined);
  const [paging, setPaging] = useState({ key: "", count: PAGE_SIZE });
  const [reloadToken, setReloadToken] = useState(0);
  const requestId = useRef(0);

  // What git is asked for, not what the field shows (see `toHistoryFilter`)
  const filter = toHistoryFilter(fieldFilter);
  // A different query or repository starts again from the first page (derived, so it costs no second request)
  const queryKey = filterKey(activeRepo, filter);
  const count = paging.key === queryKey ? paging.count : PAGE_SIZE;
  const request = toRequest(filter, count);
  // A page of an older query is never mixed with the current one
  const page = loaded.key === queryKey ? loaded.page : EMPTY_PAGE;

  useEffect(() => {
    if (activeRepo === undefined) {
      setLoaded({ key: "", page: EMPTY_PAGE });
      setError(undefined);
      return;
    }
    requestId.current += 1;
    const mine = requestId.current;
    // The page held now is what the reply's reused rows are counted from (an older request's late reply never
    // lands, so it is still the held page when this reply arrives)
    const basePage = loaded.page;
    setIsLoading(true);
    // Debounce typing: the host runs git per request
    const delay =
      filter.text.length > 0 || filter.branchFilter.length > 0 || filter.pathFilter.length > 0 ? 250 : 0;
    const timer = setTimeout(() => {
      void services
        .getRevisions(request, pageBaseOf(basePage))
        .then((result) => {
          if (requestId.current === mine) {
            setLoaded({ key: queryKey, page: mergeRevisionPage(basePage, result) });
            setError(undefined);
            setIsLoading(false);
          }
        })
        .catch((failure: unknown) => {
          if (requestId.current === mine) {
            // The list of the failed filter is not shown under the message: it would read as its result
            setLoaded({ key: queryKey, page: EMPTY_PAGE });
            setError(describeError(failure));
            setIsLoading(false);
          }
        });
    }, delay);
    return () => clearTimeout(timer);
    // `changeToken` and `reloadToken` intentionally retrigger the same query; `request` is derived from the key
  }, [services, activeRepo, queryKey, count, changeToken, reloadToken]);

  /** Runs one jump: ask the host where `id` sits (ids only, cheap) and load exactly that many rows in one read. */
  const locate = (id: string, key: string, setLookup: (lookup: Lookup) => void): void => {
    setLookup({ key, status: "running" });
    const searchLimit = count + MAX_HEAD_JUMP_PAGES * PAGE_SIZE;
    void services
      .locateRevision(request, id, searchLimit)
      .then((index) => {
        // Not within reach (filtered out, or too deep): keep what is loaded
        if (index === undefined || index === null) {
          setLookup({ key, status: "missing" });
          return;
        }
        const target = countToInclude(index, count);
        setLookup({ key, status: "found", target });
        setPaging({ key: queryKey, count: target });
      })
      .catch(() => setLookup({ key, status: "missing" }));
  };

  // The HEAD jump (desktop `browse-window.tsx`): HEAD sorts below the loaded rows (common with "All branches",
  // where newer branch tips come first). Without HEAD among the rows nothing can be told apart as "the active
  // branch", so the graph would stay fully colored.
  const headKey = `${queryKey}|${page.headId ?? ""}`;
  const isHeadSearchable = !filter.reflog && isHeadMissing(page);
  const head = headLookup?.key === headKey ? headLookup : undefined;
  const shouldLocateHead = !isLoading && isHeadSearchable && head === undefined;
  useEffect(() => {
    if (shouldLocateHead && page.headId !== undefined) {
      locate(page.headId, headKey, setHeadLookup);
    }
  }, [shouldLocateHead, headKey]);

  // A commit a command asked for (Go to commit…, a parent link): the same jump, once per request
  const revealKey = revealTarget === undefined ? "" : `${queryKey}|${revealTarget.id}|${revealTarget.nonce}`;
  const isRevealLoaded = revealTarget !== undefined && page.rows.some((row) => row.id === revealTarget.id);
  const revealRun = revealLookup?.key === revealKey ? revealLookup : undefined;
  const shouldLocateReveal =
    revealTarget !== undefined &&
    !isLoading &&
    !isRevealLoaded &&
    page.hasMore &&
    revealRun === undefined &&
    loaded.key === queryKey;
  useEffect(() => {
    if (shouldLocateReveal && revealTarget !== undefined) {
      locate(revealTarget.id, revealKey, setRevealLookup);
    }
  }, [shouldLocateReveal, revealKey]);

  const loadMore = useCallback(() => {
    // Ignore while a page is in flight, or there is nothing more: scroll events fire in bursts
    if (!isLoading && page.hasMore) {
      setPaging({ key: queryKey, count: count + PAGE_SIZE });
    }
  }, [isLoading, page.hasMore, queryKey, count]);
  const reload = useCallback(() => setReloadToken((value) => value + 1), []);

  return {
    rows: page.rows,
    headId: page.headId,
    hasMore: page.hasMore,
    isLoading,
    isLoaded: loaded.key === queryKey,
    isHeadPending: isHeadSearchable && isLookupPending(head, page),
    reveal: revealStatus(revealTarget, isRevealLoaded, revealRun, page, isLoading || loaded.key !== queryKey),
    error,
    loadMore,
    reload,
  };
}

function revealStatus(
  target: RevealTarget | undefined,
  isLoaded: boolean,
  run: Lookup | undefined,
  page: RevisionPageModel,
  isLoading: boolean,
): RevealStatus {
  if (target === undefined) {
    return { kind: "none" };
  }
  if (isLoaded) {
    return { kind: "loaded", id: target.id, nonce: target.nonce };
  }
  // Still reading, or located and the widened page is on its way
  if (isLoading || (page.hasMore && isLookupPending(run, page))) {
    return { kind: "pending", nonce: target.nonce };
  }
  return { kind: "missing", id: target.id, nonce: target.nonce };
}

export type Loadable<T> =
  | { readonly kind: "loading" }
  | { readonly kind: "ready"; readonly value: T }
  | { readonly kind: "error"; readonly message: string };

const LOADING: Loadable<never> = { kind: "loading" };

/** Runs `load` whenever `key` (or the change token) changes; `undefined` key = nothing to load. */
function useLoadable<T>(
  key: string | undefined,
  changeToken: number,
  load: () => Promise<T>,
): Loadable<T> | undefined {
  const [result, setResult] = useState<{ readonly key: string; readonly value: Loadable<T> }>({
    key: "",
    value: LOADING,
  });
  useEffect(() => {
    if (key === undefined) {
      return;
    }
    let cancelled = false;
    // Keep showing the same item while it refreshes; anything else starts from "loading"
    setResult((previous) => (previous.key === key ? previous : { key, value: LOADING }));
    void load()
      .then((value) => {
        if (!cancelled) {
          setResult({ key, value: { kind: "ready", value } });
        }
      })
      .catch((failure: unknown) => {
        if (!cancelled) {
          setResult({ key, value: { kind: "error", message: describeError(failure) } });
        }
      });
    return () => {
      cancelled = true;
    };
    // `load` is a fresh closure every render; `key` names what it loads
  }, [key, changeToken]);
  if (key === undefined) {
    return undefined;
  }
  return result.key === key ? result.value : LOADING;
}

/** Details of the selected commit (its files against parent `parentIndex`, 0 = first parent). */
export function useCommitDetails(
  selectedId: string | undefined,
  parentIndex: number,
  changeToken: number,
): Loadable<CommitDetailModel> | undefined {
  const { services } = useRuntime();
  const key = selectedId === undefined ? undefined : `${selectedId}|${parentIndex}`;
  return useLoadable(key, changeToken, () => services.getCommit(selectedId ?? "", parentIndex));
}

/** Files changed between two selected commits (older → newer). */
export function useFilesBetween(
  range: { readonly fromId: string; readonly toId: string } | undefined,
  changeToken: number,
): Loadable<ChangedFilesModel> | undefined {
  const { services } = useRuntime();
  const key = range === undefined ? undefined : `${range.fromId}..${range.toId}`;
  return useLoadable(key, changeToken, () =>
    services.getFilesBetween(range?.fromId ?? "", range?.toId ?? ""),
  );
}

/** The desktop's grid colors and date format; the defaults until the host answers. */
export function useAppearance(changeToken: number): AppearanceModel {
  const { services } = useRuntime();
  const [appearance, setAppearance] = useState<AppearanceModel>(DEFAULT_APPEARANCE);
  useEffect(() => {
    let cancelled = false;
    void services
      .getAppearance()
      .then((value) => {
        if (!cancelled) {
          setAppearance(value);
        }
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [services, changeToken]);
  return appearance;
}

/** Calls `handler` for every request a `gitext.*` command sends the grid (Go to commit…, Find, filters). */
export function useBrowseRequests(handler: (request: BrowseRequest) => void): void {
  const { onEvent } = useRuntime();
  const latest = useRef(handler);
  latest.current = handler;
  useEffect(
    () => onEvent(HOST_EVENTS.browseRequest, (payload) => latest.current(payload as BrowseRequest)),
    [onEvent],
  );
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
