/**
 * The message half of the bottom split (design left half): avatar, author, date, hash, parents, the
 * message card and "Contained in" badges. Identical markup to the desktop Commit tab.
 */
import type { ReactElement } from "react";
import { formatDetailDate } from "../../shared/date-format.js";
import { authorInitials, avatarColorSlot } from "../../shared/initials.js";
import type { CommitDetailModel, CommitParentModel } from "../../shared/service-contract.js";
import { renderContainedBadge } from "./RefBadges.js";

export interface CommitInfoProps {
  readonly commit: CommitDetailModel;
  onSelectParent(id: string): void;
}

function renderParent(props: CommitInfoProps, parent: CommitParentModel): ReactElement {
  return (
    <button
      key={parent.id}
      className="chip-hash vsc-clickable"
      title="Select parent commit"
      style={{ border: "none" }}
      onClick={() => props.onSelectParent(parent.id)}
    >
      {parent.shortId}
    </button>
  );
}

function renderParents(props: CommitInfoProps): ReactElement | undefined {
  if (props.commit.parents.length === 0) {
    return undefined;
  }
  return (
    <span className="text-cap">
      Parents {props.commit.parents.map((parent) => renderParent(props, parent))}
    </span>
  );
}

function renderBody(body: string): ReactElement | undefined {
  if (body.length === 0) {
    return undefined;
  }
  return (
    <div className="text-sec" style={{ marginTop: "4px", whiteSpace: "pre-wrap" }}>
      {body}
    </div>
  );
}

function renderContainedIn(commit: CommitDetailModel): ReactElement | undefined {
  if (commit.containedIn.length === 0) {
    return undefined;
  }
  return (
    <div style={{ marginTop: "10px", display: "flex", gap: "6px", alignItems: "center", flexWrap: "wrap" }}>
      <span className="text-cap">Contained in</span>
      {commit.containedIn.map(renderContainedBadge)}
    </div>
  );
}

export function CommitInfo(props: CommitInfoProps): ReactElement {
  const { commit } = props;
  const slot = avatarColorSlot(commit.authorEmail);
  return (
    <div className="vsc-details-left" data-testid="commit-info">
      <div style={{ display: "flex", gap: "12px", alignItems: "flex-start" }}>
        <span className="avatar avatar-lg" style={{ background: `var(--lane-${slot})` }}>
          {authorInitials(commit.authorName)}
        </span>
        <div style={{ flex: 1 }}>
          <div style={{ display: "flex", alignItems: "baseline", gap: "10px", flexWrap: "wrap" }}>
            <a
              className="text-body-md vsc-link"
              href={`mailto:${commit.authorEmail}`}
              title={commit.authorEmail}
            >
              {commit.authorName}
            </a>
            <span className="text-cap">committed {formatDetailDate(commit.committerUnixTime)}</span>
          </div>
          <div style={{ display: "flex", gap: "14px", marginTop: "6px", flexWrap: "wrap" }}>
            <span className="text-cap">
              Hash <span className="chip-hash">{commit.shortId}</span>
            </span>
            {renderParents(props)}
          </div>
        </div>
      </div>
      <div className="card" style={{ marginTop: "12px", padding: "10px 12px" }}>
        <div className="text-body-md">{commit.subject}</div>
        {renderBody(commit.body)}
      </div>
      {renderContainedIn(commit)}
    </div>
  );
}

/** Left half for the "Uncommitted changes" row: what is pending and how to commit it. */
export function UncommittedInfo(props: { readonly fileCount: number; onCommit(): void }): ReactElement {
  const summary = props.fileCount === 1 ? "1 file has changes" : `${props.fileCount} files have changes`;
  return (
    <div className="vsc-details-left" data-testid="commit-info">
      <div className="card" style={{ padding: "10px 12px" }}>
        <div className="text-body-md" style={{ color: "var(--accent)", fontStyle: "italic" }}>
          Uncommitted changes
        </div>
        <div className="text-sec" style={{ marginTop: "4px" }}>
          {summary} in the working tree. Select the files to include, write a message and commit.
        </div>
      </div>
      <div style={{ marginTop: "12px" }}>
        <button className="btn btn-primary btn-sm" onClick={props.onCommit}>
          Commit…
        </button>
      </div>
    </div>
  );
}
