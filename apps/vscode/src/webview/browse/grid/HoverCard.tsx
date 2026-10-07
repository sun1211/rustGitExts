/**
 * The commit hover card (desktop `commit-hover-card.tsx`): title, author and date, up to five description
 * lines with their light markdown, and the short id with the refs, shown while the pointer rests on a row.
 * Fixed-positioned below the row (above it when there is no room) so the scrolling grid never clips it.
 */
import { useLayoutEffect, useRef, useState, type ReactElement } from "react";
import { formatDetailDate } from "../../../shared/date-format.js";
import type { GridRowModel } from "../../../shared/service-contract.js";
import { renderMarkdownLine } from "./markdown-line.js";

/** Past this many description lines the rest is summarized with an ellipsis, not shown in full. */
const MAX_DESCRIPTION_LINES = 5;
const GAP = 4;
const MARGIN = 8;

export interface HoverCardProps {
  readonly row: GridRowModel;
  /** The hovered row's rectangle at hover time. */
  readonly anchor: { readonly left: number; readonly top: number; readonly bottom: number };
}

/** Below the anchor when it fits, otherwise above; never past the viewport's edges. */
export function placeCard(
  anchor: { readonly left: number; readonly top: number; readonly bottom: number },
  size: { readonly width: number; readonly height: number },
  viewport: { readonly width: number; readonly height: number },
): { readonly left: number; readonly top: number } {
  const below = anchor.bottom + GAP;
  const top =
    below + size.height <= viewport.height - MARGIN
      ? below
      : Math.max(MARGIN, anchor.top - GAP - size.height);
  const left = Math.max(MARGIN, Math.min(anchor.left, viewport.width - size.width - MARGIN));
  return { left, top };
}

/** The description's lines (blank lead dropped), capped, with "…" on the last shown line when cut. */
export function descriptionLines(row: GridRowModel): readonly string[] {
  const lines = row.bodyPreview.split("\n");
  const trimmed = lines.length > 0 && lines[0]?.trim().length === 0 ? lines.slice(1) : lines;
  if (trimmed.length === 0 || (trimmed.length === 1 && trimmed[0]?.trim() === "")) {
    return [];
  }
  const truncated = trimmed.length > MAX_DESCRIPTION_LINES || row.bodyTruncated;
  const shown = trimmed.slice(0, MAX_DESCRIPTION_LINES);
  if (!truncated) {
    return shown;
  }
  return [...shown.slice(0, -1), `${shown[shown.length - 1] ?? ""}…`];
}

function renderDescription(row: GridRowModel): ReactElement | undefined {
  const lines = descriptionLines(row);
  if (lines.length === 0) {
    return undefined;
  }
  return (
    <div className="commit-hover-description">
      {lines.map((line, index) => renderMarkdownLine(line, `desc-${index}`))}
    </div>
  );
}

function renderDate(row: GridRowModel): ReactElement | undefined {
  if (row.authorUnixTime === 0) {
    return undefined;
  }
  return <span className="commit-hover-date"> · {formatDetailDate(row.authorUnixTime)}</span>;
}

function refsSuffix(row: GridRowModel): string | undefined {
  const names = row.refs
    .filter((ref) => ref.kind === "local" || ref.kind === "remote" || ref.kind === "tag")
    .map((ref) => ref.name);
  if (names.length === 0) {
    return undefined;
  }
  return ` · ${names.join(", ")}`;
}

export function HoverCard(props: HoverCardProps): ReactElement {
  const box = useRef<HTMLDivElement>(null);
  const [position, setPosition] = useState({ left: -9999, top: -9999 });
  useLayoutEffect(() => {
    const element = box.current;
    if (element === null) {
      return;
    }
    const size = element.getBoundingClientRect();
    setPosition(
      placeCard(
        props.anchor,
        { width: size.width, height: size.height },
        { width: window.innerWidth, height: window.innerHeight },
      ),
    );
  }, [props.row.id, props.anchor]);
  return (
    <div
      ref={box}
      className="commit-hover-card"
      role="tooltip"
      data-testid="hover-card"
      style={{ left: `${position.left}px`, top: `${position.top}px` }}
    >
      <div className="commit-hover-title">{props.row.subject}</div>
      <div className="commit-hover-author">
        {props.row.author}
        {renderDate(props.row)}
      </div>
      {renderDescription(props.row)}
      <div className="commit-hover-summary">
        <span className="commit-hover-id">{props.row.shortId}</span>
        {refsSuffix(props.row)}
      </div>
    </div>
  );
}
