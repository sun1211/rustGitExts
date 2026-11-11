/**
 * Find in list (desktop `renderFindBar`): Ctrl/Cmd+F opens it over the grid; Enter selects the next commit whose
 * subject or author contains the text (or whose id starts with it), Shift+Enter the previous one, Escape closes.
 */
import type { ReactElement } from "react";
import { Icon } from "../../icons.js";

export interface FindBarProps {
  readonly text: string;
  /** No commit matches the text (shown as an error tint). */
  readonly isMissing: boolean;
  onTextChange(text: string): void;
  onFind(direction: 1 | -1): void;
  /** Opens Smart Search (hybrid commit search) instead: keywords, meaning, author, path. */
  onSmartSearch(): void;
  onClose(): void;
}

function fieldClass(isMissing: boolean): string {
  return isMissing ? "field field-search field-error vsc-find-field" : "field field-search vsc-find-field";
}

/** Shift+Enter searches backwards, Enter forwards. */
function directionOf(isShift: boolean): 1 | -1 {
  return isShift ? -1 : 1;
}

export function FindBar(props: FindBarProps): ReactElement {
  return (
    <div className="vsc-find-bar" role="search" data-testid="find-bar">
      <div className={fieldClass(props.isMissing)}>
        <Icon name="search" size={14} />
        <input
          value={props.text}
          autoFocus
          placeholder="Find in list (Enter: next, Shift+Enter: previous)"
          aria-label="Find in list"
          data-testid="find-input"
          onChange={(event) => props.onTextChange(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Escape") {
              event.preventDefault();
              props.onClose();
            } else if (event.key === "Enter") {
              event.preventDefault();
              props.onFind(directionOf(event.shiftKey));
            }
          }}
        />
      </div>
      <button
        className="btn btn-icon-sm"
        title="Previous match"
        aria-label="Previous match"
        onClick={() => props.onFind(-1)}
      >
        ↑
      </button>
      <button
        className="btn btn-icon-sm"
        title="Next match"
        aria-label="Next match"
        onClick={() => props.onFind(1)}
      >
        ↓
      </button>
      <button className="btn" title="Smart search: keywords, meaning, author, path" data-testid="find-smart-search" onClick={props.onSmartSearch}>
        Smart search
      </button>
      <button className="btn btn-icon-sm" title="Close find" aria-label="Close find" onClick={props.onClose}>
        <Icon name="close" size={12} />
      </button>
    </div>
  );
}
