/**
 * Smart Search: hybrid commit search over the active repository (keyword + semantic + exact id/ref), shown
 * above the revision grid. An additional surface: the Find bar and the toolbar filter keep working as before.
 * Picking a result reveals that commit in the grid.
 */
import { useEffect, useRef, useState, type KeyboardEvent, type ReactElement } from "react";
import type { SearchHitModel, SearchNoticeModel, SearchRequestModel, SearchResponseModel, SearchScopeName, SearchSignalName } from "../../../shared/service-contract.js";
import { Icon } from "../../icons.js";
import { describeNotice, describeStatus, formatHitDate, getShortId, getSignalLabel, getSignalTitle, moveActiveIndex, splitHighlight } from "./search-view-logic.js";

/** Pause after the last keystroke before searching: a word is typed in a burst, one search per word is enough. */
const SEARCH_DEBOUNCE_MS = 180;

export interface SearchPanelProps {
  /** Asks the host to search; the host rebuilds the request, so nothing here is trusted over there. */
  readonly search: (request: SearchRequestModel) => Promise<SearchResponseModel>;
  /** Reveals a commit in the revision grid. */
  readonly onReveal: (objectId: string) => void;
  readonly onClose: () => void;
}

type SearchState =
  | { readonly kind: "idle" }
  | { readonly kind: "searching"; readonly previous: SearchResponseModel | undefined }
  /** `query` is the text the answer belongs to, so the UI (and a test) can tell a fresh answer from one left over from before. */
  | { readonly kind: "done"; readonly response: SearchResponseModel; readonly query: string }
  | { readonly kind: "failed"; readonly message: string };

export function SearchPanel(props: SearchPanelProps): ReactElement {
  const [query, setQuery] = useState("");
  const [matchCase, setMatchCase] = useState(false);
  const [wholeWord, setWholeWord] = useState(false);
  const [semantic, setSemantic] = useState(false);
  const [scope, setScope] = useState<SearchScopeName>("current-branch");
  const [state, setState] = useState<SearchState>({ kind: "idle" });
  const [activeIndex, setActiveIndex] = useState(0);
  // Which search is the newest: an older one that finishes late must not overwrite the answer to a newer one
  const sequenceRef = useRef(0);
  // The latest `search` prop without making it a dependency of the effect below
  const searchRef = useRef(props.search);
  searchRef.current = props.search;

  useEffect(() => {
    const sequence = sequenceRef.current + 1;
    sequenceRef.current = sequence;
    // Nothing typed: nothing to look for, and any answer still on its way is now stale
    if (query.trim().length === 0) {
      setState({ kind: "idle" });
      return;
    }
    const timer = window.setTimeout(() => {
      setState((current) => ({ kind: "searching", previous: getShownResponse(current) }));
      searchRef
        .current({ query, scope, matchCase, wholeWord, semantic })
        .then((response) => {
          if (sequence === sequenceRef.current) {
            setState({ kind: "done", response, query });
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
  }, [query, scope, matchCase, wholeWord, semantic]);

  const hits = getShownResponse(state)?.hits ?? [];

  function handleKeyDown(event: KeyboardEvent<HTMLInputElement>): void {
    if (event.key === "Escape") {
      event.preventDefault();
      props.onClose();
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      setActiveIndex(moveActiveIndex(activeIndex, 1, hits.length));
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setActiveIndex(moveActiveIndex(activeIndex, -1, hits.length));
    } else if (event.key === "Enter") {
      event.preventDefault();
      revealHit(hits[activeIndex]);
    }
  }

  function revealHit(hit: SearchHitModel | undefined): void {
    if (hit !== undefined) {
      props.onReveal(hit.objectId);
    }
  }

  return (
    <div className="vsc-search-panel" role="search" data-testid="search-panel">
      <div className="vsc-search-bar">
        <div className="field field-search vsc-search-field">
          <Icon name="search" size={14} />
          <input
            value={query}
            autoFocus
            spellCheck={false}
            placeholder='Search commits: words, "a phrase", author:name, path:src/, -exclude'
            aria-label="Search commits"
            data-testid="search-input"
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={handleKeyDown}
          />
        </div>
        {renderToggle("search-match-case", "Aa", "Match case", matchCase, setMatchCase)}
        {renderToggle("search-whole-word", "ab", "Whole word", wholeWord, setWholeWord)}
        {renderToggle("search-semantic", "Semantic", "Also find commits by meaning, not only by shared words", semantic, setSemantic)}
        {renderToggle("search-scope", "All branches", "Search every branch, tag and remote instead of the current branch", scope === "all-branches", (isOn) => setScope(getScope(isOn)))}
        <button className="btn btn-icon-sm" title="Close (Esc)" aria-label="Close search" data-testid="search-close" onClick={props.onClose}>
          <Icon name="close" size={12} />
        </button>
      </div>
      {renderStatus(state)}
      {renderNotices(getShownResponse(state)?.notices)}
      {renderResults(state, hits, activeIndex, setActiveIndex, revealHit)}
    </div>
  );
}

/** The answer on screen: the finished one, or the previous one while a newer search runs (no flicker between keystrokes). */
function getShownResponse(state: SearchState): SearchResponseModel | undefined {
  if (state.kind === "done") {
    return state.response;
  }
  if (state.kind === "searching") {
    return state.previous;
  }
  return undefined;
}

function getScope(isAllBranches: boolean): SearchScopeName {
  if (isAllBranches) {
    return "all-branches";
  }
  return "current-branch";
}

function renderToggle(testId: string, label: string, title: string, isOn: boolean, onChange: (isOn: boolean) => void): ReactElement {
  return (
    <button className={getToggleClassName(isOn)} aria-pressed={isOn} title={title} data-testid={testId} onClick={() => onChange(!isOn)}>
      {label}
    </button>
  );
}

function getToggleClassName(isOn: boolean): string {
  if (isOn) {
    return "btn vsc-search-toggle vsc-search-toggle-on";
  }
  return "btn vsc-search-toggle";
}

function renderStatus(state: SearchState): ReactElement | undefined {
  if (state.kind === "failed") {
    return (
      <div className="vsc-search-status vsc-search-status-error" role="alert" data-testid="search-status">
        Search failed: {state.message}
      </div>
    );
  }
  const response = getShownResponse(state);
  if (response === undefined) {
    return undefined;
  }
  return (
    <div className="vsc-search-status" data-testid="search-status" data-query={getAnsweredQuery(state)} aria-live="polite">
      {getStatusText(state, response)}
    </div>
  );
}

/** The query the status line answers; absent while a newer search runs, because what is shown is then the previous answer. */
function getAnsweredQuery(state: SearchState): string | undefined {
  if (state.kind === "done") {
    return state.query;
  }
  return undefined;
}

function getStatusText(state: SearchState, response: SearchResponseModel): string {
  if (state.kind === "searching") {
    return "Searching…";
  }
  return describeStatus(response);
}

function renderNotices(notices: readonly SearchNoticeModel[] | undefined): ReactElement | undefined {
  if (notices === undefined || notices.length === 0) {
    return undefined;
  }
  return (
    <ul className="vsc-search-notices" data-testid="search-notices">
      {notices.map((notice) => (
        <li key={getNoticeKey(notice)}>{describeNotice(notice)}</li>
      ))}
    </ul>
  );
}

/** A stable React key for a notice: its kind plus the value it is about (two bad dates are two notices). */
function getNoticeKey(notice: SearchNoticeModel): string {
  if (notice.detail === undefined) {
    return notice.kind;
  }
  return `${notice.kind}:${notice.detail}`;
}

function renderResults(state: SearchState, hits: readonly SearchHitModel[], activeIndex: number, setActiveIndex: (index: number) => void, revealHit: (hit: SearchHitModel | undefined) => void): ReactElement | undefined {
  // Idle or failed: no list at all, so the panel stays a single line
  if (state.kind === "idle" || state.kind === "failed") {
    return undefined;
  }
  if (hits.length === 0 && state.kind === "done") {
    return (
      <div className="vsc-search-empty" data-testid="search-empty">
        No commits match.
      </div>
    );
  }
  return (
    <div className="vsc-search-results" role="listbox" aria-label="Search results" data-testid="search-results">
      {hits.map((hit, index) => renderHit(hit, index === activeIndex, () => setActiveIndex(index), () => revealHit(hit)))}
    </div>
  );
}

function renderHit(hit: SearchHitModel, isActive: boolean, onHover: () => void, onPick: () => void): ReactElement {
  return (
    <div
      key={hit.objectId}
      role="option"
      aria-selected={isActive}
      className={getHitClassName(isActive)}
      data-testid="search-hit"
      data-object-id={hit.objectId}
      onMouseEnter={onHover}
      onClick={onPick}
    >
      <div className="vsc-search-hit-subject">{renderHighlighted(hit.subject, hit.subjectRanges)}</div>
      {renderSnippet(hit)}
      <div className="vsc-search-hit-meta">
        <span>{hit.author}</span>
        <span>{formatHitDate(hit.unixTime)}</span>
        <span className="vsc-search-hit-id">{getShortId(hit.objectId)}</span>
        <span className="vsc-search-hit-signals">{hit.matchedBy.map((signal) => renderSignalBadge(hit, signal))}</span>
      </div>
    </div>
  );
}

function getHitClassName(isActive: boolean): string {
  if (isActive) {
    return "vsc-search-hit vsc-search-hit-active";
  }
  return "vsc-search-hit";
}

function renderSnippet(hit: SearchHitModel): ReactElement | undefined {
  if (hit.snippet === undefined) {
    return undefined;
  }
  return <div className="vsc-search-hit-snippet">{renderHighlighted(hit.snippet.text, hit.snippet.ranges)}</div>;
}

/** Text with its matches wrapped in `<mark>`: built from ranges as React nodes, never as HTML, so commit text cannot inject markup. */
function renderHighlighted(text: string, ranges: readonly { readonly start: number; readonly end: number }[]): readonly ReactElement[] {
  return splitHighlight(text, ranges).map((segment, index) => renderSegment(segment.text, segment.isMatch, index));
}

function renderSegment(text: string, isMatch: boolean, index: number): ReactElement {
  if (isMatch) {
    return <mark key={index}>{text}</mark>;
  }
  return <span key={index}>{text}</span>;
}

function renderSignalBadge(hit: SearchHitModel, signal: SearchSignalName): ReactElement {
  return (
    <span key={signal} className={`vsc-search-badge vsc-search-badge-${signal}`} title={getSignalTitle(signal, hit.signals[signal])} data-testid={`search-badge-${signal}`}>
      {getSignalLabel(signal)}
    </span>
  );
}
