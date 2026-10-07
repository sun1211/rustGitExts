/** Ref badges of a grid row: HEAD, local, remote, tag, and the branch-family colors (design "Ref badges"). */
import type { ReactElement } from "react";
import type { GridRefModel } from "../../shared/service-contract.js";
import { Icon } from "../icons.js";

/** CSS class of a badge: the checked-out branch is plain local (HEAD badge precedes it); other locals use their family color. */
export function refBadgeClass(ref: GridRefModel): string {
  switch (ref.kind) {
    case "remote":
      return "ref-badge ref-remote";
    case "tag":
      return "ref-badge ref-tag";
    case "local":
      return localBadgeClass(ref);
    default:
      return "ref-badge ref-local";
  }
}

function localBadgeClass(ref: GridRefModel): string {
  if (ref.isCurrent || ref.family === undefined) {
    return "ref-badge ref-local";
  }
  return `ref-badge ref-family-${ref.family}`;
}

function renderHeadBadge(ref: GridRefModel): ReactElement | undefined {
  if (!ref.isCurrent) {
    return undefined;
  }
  return (
    <span className="ref-badge ref-head" key={`head-${ref.name}`}>
      <Icon name="headArrow" size={13} />
      HEAD
    </span>
  );
}

function renderBadge(ref: GridRefModel): ReactElement {
  const key = `${ref.kind}-${ref.name}`;
  return (
    <span key={key} style={{ display: "inline-flex", gap: "6px", flex: "none" }}>
      {renderHeadBadge(ref)}
      <span className={refBadgeClass(ref)} title={ref.name}>
        {ref.name}
      </span>
    </span>
  );
}

export function RefBadges(props: { readonly refs: readonly GridRefModel[] }): ReactElement {
  return <>{props.refs.map(renderBadge)}</>;
}

/** Smaller badge for "Contained in" (design: height 16px). */
export function renderContainedBadge(ref: GridRefModel): ReactElement {
  return (
    <span key={`${ref.kind}-${ref.name}`} className={refBadgeClass(ref)} style={{ height: "16px" }}>
      {ref.name}
    </span>
  );
}
