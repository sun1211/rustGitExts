// Ported from apps/desktop/src/renderer/browse/revision-grid/markdown-line.tsx (I5 @ 09aeede), unchanged.
/**
 * A tiny, dependency-free markdown renderer for the commit hover card's description: just enough of
 * the common syntax (headings, bold, italic, inline code, `-`/`*`/`+` list items) so a message written
 * with `## Notes` or `**breaking**` shows up styled instead of with its literal `#`/`*` characters — no
 * icons, no full CommonMark, no links/images/tables (rare in commit bodies and not worth the weight).
 */
import type { ReactElement, ReactNode } from "react";

export type InlineSegment =
  | { readonly kind: "text"; readonly text: string }
  | { readonly kind: "bold"; readonly text: string }
  | { readonly kind: "italic"; readonly text: string }
  | { readonly kind: "code"; readonly text: string };

export type BlockLine =
  | { readonly kind: "heading"; readonly level: number; readonly content: string }
  | { readonly kind: "list"; readonly content: string }
  | { readonly kind: "text"; readonly content: string };

// Longest markers first (`**`/`__` before `*`/`_`) so e.g. "**bold**" isn't mistaken for two italics.
const INLINE_PATTERN = /`([^`]+)`|\*\*([^*]+)\*\*|__([^_]+)__|\*([^*]+)\*|_([^_]+)_/g;

/** Splits a line's text into runs of plain/bold/italic/code, in source order. */
export function parseInlineMarkdown(text: string): readonly InlineSegment[] {
  const segments: InlineSegment[] = [];
  let lastIndex = 0;
  for (const match of text.matchAll(INLINE_PATTERN)) {
    const index = match.index ?? 0;
    if (index > lastIndex) {
      segments.push({ kind: "text", text: text.slice(lastIndex, index) });
    }
    segments.push(matchToSegment(match));
    lastIndex = index + match[0].length;
  }
  if (lastIndex < text.length) {
    segments.push({ kind: "text", text: text.slice(lastIndex) });
  }
  return segments;
}

function matchToSegment(match: RegExpMatchArray): InlineSegment {
  const [, code, boldStar, boldUnderscore, italicStar, italicUnderscore] = match;
  if (code !== undefined) {
    return { kind: "code", text: code };
  }
  if (boldStar !== undefined || boldUnderscore !== undefined) {
    return { kind: "bold", text: boldStar ?? boldUnderscore ?? "" };
  }
  return { kind: "italic", text: italicStar ?? italicUnderscore ?? "" };
}

const HEADING_PATTERN = /^(#{1,6})\s+(.*)$/;
const LIST_PATTERN = /^[-*+]\s+(.*)$/;

/** Classifies one description line as a heading, a list item, or plain text. */
export function parseMarkdownBlockLine(line: string): BlockLine {
  const heading = HEADING_PATTERN.exec(line);
  if (heading?.[1] !== undefined && heading[2] !== undefined) {
    return { kind: "heading", level: heading[1].length, content: heading[2] };
  }
  const list = LIST_PATTERN.exec(line);
  if (list?.[1] !== undefined) {
    return { kind: "list", content: list[1] };
  }
  return { kind: "text", content: line };
}

function renderInline(text: string): ReactNode {
  return parseInlineMarkdown(text).map(renderInlineSegment);
}

function renderInlineSegment(segment: InlineSegment, index: number): ReactElement | string {
  switch (segment.kind) {
    case "bold":
      return <strong key={index}>{segment.text}</strong>;
    case "italic":
      return <em key={index}>{segment.text}</em>;
    case "code":
      return (
        <code key={index} className="commit-hover-md-code">
          {segment.text}
        </code>
      );
    case "text":
      return segment.text;
  }
}

/** Renders one description line (heading/list/plain) as a block-level element with its markup applied. */
export function renderMarkdownLine(line: string, key: string): ReactElement {
  const block = parseMarkdownBlockLine(line);
  if (block.kind === "heading") {
    // Only 3 heading sizes are styled; deeper levels (####+) still read fine at the smallest one.
    const level = Math.min(block.level, 3);
    return (
      <div key={key} className={`commit-hover-md-heading commit-hover-md-h${level}`}>
        {renderInline(block.content)}
      </div>
    );
  }
  if (block.kind === "list") {
    return (
      <div key={key} className="commit-hover-md-list-item">
        {"\u2022 "}
        {renderInline(block.content)}
      </div>
    );
  }
  return <div key={key}>{renderInline(block.content)}</div>;
}
