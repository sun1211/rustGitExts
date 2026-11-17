/**
 * The hits of Smart Search (ADR 0019), listed above the revision grid while the toolbar's filter field is in smart
 * mode. It has no input of its own: the text, the toggles and the keyboard all belong to the field in the toolbar
 * (see `use-smart-search.ts`), so there is one place to search from. Picking a hit reveals that commit in the grid.
 */
import type { ReactElement } from "react";
import type { SearchHitModel, SearchNoticeModel, SearchResponseModel, SearchSignalName } from "../../../shared/service-contract.js";
import { describeNotice, describeStatus, formatHitDate, getShortId, getSignalLabel, getSignalTitle, splitHighlight } from "./search-view-logic.js";
import { getShownResponse, type SearchState, type SmartSearchController } from "./use-smart-search.js";

export interface SearchPanelProps {
  readonly search: SmartSearchController;
}

export function SearchPanel(props: SearchPanelProps): ReactElement | undefined {
  const { search } = props;
  // Not in smart mode, or nothing typed yet: no panel at all, so the grid keeps all of its room
  if (!search.isActive) {
    return undefined;
  }
  return (
    <div className="vsc-search-panel" role="search" data-testid="search-panel">
      {renderStatus(search.state)}
      {renderNotices(getShownResponse(search.state)?.notices)}
      {renderResults(search.state, search.hits, search.activeIndex, search.setActiveIndex, search.reveal)}
    </div>
  );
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

function renderResults(state: SearchState, hits: readonly SearchHitModel[], activeIndex: number, setActiveIndex: (index: number) => void, reveal: (hit: SearchHitModel | undefined) => void): ReactElement | undefined {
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
      {hits.map((hit, index) => renderHit(hit, index === activeIndex, () => setActiveIndex(index), () => reveal(hit)))}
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
