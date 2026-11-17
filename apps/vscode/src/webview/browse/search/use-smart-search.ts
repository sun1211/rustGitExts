/**
 * Smart Search as a mode of the toolbar's filter field (ADR 0019, D12): the field has one set of toggles (Match case,
 * Whole word, Regex, Smart), and with Smart on the same text is searched by meaning and the ranked hits are listed
 * above the grid instead of the grid being narrowed. This hook owns the search (debounce, newest answer wins,
 * keyboard through the hits) so the field in the toolbar and the list over the grid share one state.
 */
import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import type { RevisionFilterModel, SearchHitModel, SearchRequestModel, SearchResponseModel } from "../../../shared/service-contract.js";
import { buildSmartSearchRequest, isSmartSearchActive, moveActiveIndex } from "./search-view-logic.js";

/** Pause after the last keystroke before searching: a word is typed in a burst, one search per word is enough. */
const SEARCH_DEBOUNCE_MS = 180;

export type SearchState =
  | { readonly kind: "idle" }
  | { readonly kind: "searching"; readonly previous: SearchResponseModel | undefined }
  /** `query` is the text the answer belongs to, so the UI (and a test) can tell a fresh answer from one left over from before. */
  | { readonly kind: "done"; readonly response: SearchResponseModel; readonly query: string }
  | { readonly kind: "failed"; readonly message: string };

/** What the field and the result list share. */
export interface SmartSearchController {
  /** Smart mode with text typed: the hits are listed and the grid is not filtered by the text. */
  readonly isActive: boolean;
  readonly state: SearchState;
  /** The hits on screen: the finished answer, or the previous one while a newer search runs. */
  readonly hits: readonly SearchHitModel[];
  readonly activeIndex: number;
  readonly setActiveIndex: (index: number) => void;
  /** Reveals a hit's commit in the grid. */
  readonly reveal: (hit: SearchHitModel | undefined) => void;
  /** The field's key handler: arrows move through the hits, Enter reveals the active one, Escape clears the text. */
  readonly handleKey: (event: KeyboardEvent<HTMLInputElement>) => void;
}

/** The hits while there is no answer: one shared array, so the controller keeps its identity between renders. */
const EMPTY_HITS: readonly SearchHitModel[] = [];

/** The answer on screen: the finished one, or the previous one while a newer search runs (no flicker between keystrokes). */
export function getShownResponse(state: SearchState): SearchResponseModel | undefined {
  // A finished search: its own answer
  if (state.kind === "done") {
    return state.response;
  }
  // A newer search is running: keep showing the last answer until it lands
  if (state.kind === "searching") {
    return state.previous;
  }
  return undefined;
}

export interface UseSmartSearchOptions {
  readonly filter: RevisionFilterModel;
  readonly onFilterChange: (patch: Partial<RevisionFilterModel>) => void;
  /** Asks the host to search; the host rebuilds the request, so nothing here is trusted over there. */
  readonly search: (request: SearchRequestModel) => Promise<SearchResponseModel>;
  /** Reveals a commit in the revision grid. */
  readonly onReveal: (objectId: string) => void;
}

export function useSmartSearch(options: UseSmartSearchOptions): SmartSearchController {
  const { filter, onFilterChange, onReveal } = options;
  const isActive = isSmartSearchActive(filter);
  const [state, setState] = useState<SearchState>({ kind: "idle" });
  const [activeIndex, setActiveIndex] = useState(0);
  // Which search is the newest: an older one that finishes late must not overwrite the answer to a newer one
  const sequenceRef = useRef(0);
  // The latest `search` without making it a dependency of the effect below
  const searchRef = useRef(options.search);
  searchRef.current = options.search;
  // Primitives, so the effect runs when something the search depends on changes, not on every filter object
  const { smart, text, scope, matchCase, wholeWord } = filter;

  useEffect(() => {
    const sequence = sequenceRef.current + 1;
    sequenceRef.current = sequence;
    // Not in smart mode, or nothing typed: nothing to look for, and any answer still on its way is now stale
    if (!isSmartSearchActive({ smart, text })) {
      setState({ kind: "idle" });
      return undefined;
    }
    const request = buildSmartSearchRequest({ text, scope, matchCase, wholeWord });
    const timer = window.setTimeout(() => {
      setState((current) => ({ kind: "searching", previous: getShownResponse(current) }));
      searchRef
        .current(request)
        .then((response) => {
          // A newer search started meanwhile: its answer is the one to show
          if (sequence === sequenceRef.current) {
            setState({ kind: "done", response, query: request.query });
            setActiveIndex(0);
          }
        })
        .catch((thrown: unknown) => {
          if (sequence === sequenceRef.current) {
            setState({ kind: "failed", message: thrown instanceof Error ? thrown.message : String(thrown) });
          }
        });
    }, SEARCH_DEBOUNCE_MS);
    return () => window.clearTimeout(timer);
  }, [smart, text, scope, matchCase, wholeWord]);

  const hits = getShownResponse(state)?.hits ?? EMPTY_HITS;

  const reveal = useCallback(
    (hit: SearchHitModel | undefined) => {
      // Nothing under the cursor (no hits yet): there is nowhere to go
      if (hit !== undefined) {
        onReveal(hit.objectId);
      }
    },
    [onReveal],
  );

  const handleKey = useCallback(
    (event: KeyboardEvent<HTMLInputElement>): void => {
      // A plain filter field is just a text box: the keys are its own
      if (!isActive) {
        return;
      }
      // Arrows and Enter drive the hit list, so the cursor never has to leave the field
      if (event.key === "ArrowDown") {
        event.preventDefault();
        setActiveIndex(moveActiveIndex(activeIndex, 1, hits.length));
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        setActiveIndex(moveActiveIndex(activeIndex, -1, hits.length));
      } else if (event.key === "Enter") {
        event.preventDefault();
        reveal(hits[activeIndex]);
      } else if (event.key === "Escape") {
        // Clearing the text is what closes the list: there is no separate close button to reach for
        event.preventDefault();
        onFilterChange({ text: "" });
      }
    },
    [isActive, activeIndex, hits, reveal, onFilterChange],
  );

  return useMemo<SmartSearchController>(
    () => ({ isActive, state, hits, activeIndex, setActiveIndex, reveal, handleKey }),
    [isActive, state, hits, activeIndex, reveal, handleKey],
  );
}
