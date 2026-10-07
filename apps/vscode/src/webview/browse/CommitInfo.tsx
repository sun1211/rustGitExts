/**
 * The commit pane (desktop `commit-info.tsx`, mac skin): avatar, author and date (and the committer when it
 * differs), the hash with its parent and child chips (clicking one selects that commit in the grid), the
 * message card, the notes, the branches / remotes / tags containing the commit (ten each, then "Show all"),
 * "Derives from" and the user's revision links. Right-click: VS Code's menu with Copy commit info, Copy hash
 * and Add notes… (`webviewSection: commitInfo`).
 */
import { useState, type ReactElement } from "react";
import { formatDetailDate } from "../../shared/date-format.js";
import { authorInitials, avatarColor } from "../../shared/initials.js";
import type { CommitDetailModel, GridRefModel, RevisionLinkModel } from "../../shared/service-contract.js";
import { renderContainedBadge } from "./RefBadges.js";

/** Pills shown per row before "Show all" (desktop `MAX_LISTED`). */
export const MAX_LISTED = 10;
const CHIP_LENGTH = 7;

export interface CommitInfoProps {
  readonly commit: CommitDetailModel;
  /** Loaded children of the commit (commits listing it as a parent), from the grid. */
  readonly children: readonly string[];
  /** Selects (and reveals) a commit in the grid. */
  onSelectCommit(id: string): void;
  onOpenLink(url: string): void;
}

/** The committer is spelled out only when it differs from the author (person or time), as the desktop. */
export function committerDiffers(commit: CommitDetailModel): boolean {
  return commit.committerName !== commit.authorName || commit.committerUnixTime !== commit.authorUnixTime;
}

function renderChips(
  label: string,
  ids: readonly string[],
  select: (id: string) => void,
): ReactElement | undefined {
  if (ids.length === 0) {
    return undefined;
  }
  return (
    <span className="text-cap" data-testid={`commit-info-${label.toLowerCase()}`}>
      {label}{" "}
      {ids.map((id) => (
        <button
          key={id}
          className="chip-hash vsc-clickable vsc-chip-link"
          title={`Select ${id}`}
          onClick={() => select(id)}
        >
          {id.slice(0, CHIP_LENGTH)}
        </button>
      ))}
    </span>
  );
}

function renderCommitter(commit: CommitDetailModel): ReactElement | undefined {
  if (!committerDiffers(commit)) {
    return undefined;
  }
  return (
    <span className="text-cap" data-testid="commit-info-committer">
      · committed by {commit.committerName} {formatDetailDate(commit.committerUnixTime)}
    </span>
  );
}

function renderBody(body: string): ReactElement | undefined {
  if (body.length === 0) {
    return undefined;
  }
  return <span className="cim-body">{`\n${body}`}</span>;
}

function renderNotes(notes: string): ReactElement | undefined {
  if (notes.length === 0) {
    return undefined;
  }
  return (
    <div className="card vsc-notes" data-testid="commit-info-notes">
      <span className="text-cap">Notes</span>
      <pre className="vsc-pre">{notes}</pre>
    </div>
  );
}

function renderShowAll(total: number, isShowingAll: boolean, expand: () => void): ReactElement | undefined {
  if (isShowingAll || total <= MAX_LISTED) {
    return undefined;
  }
  return (
    <button className="btn btn-flat btn-sm vsc-show-all" onClick={expand}>
      Show all ({total})
    </button>
  );
}

function renderPillRow(
  label: string,
  refs: readonly GridRefModel[],
  isShowingAll: boolean,
  expand: () => void,
  testId: string,
): ReactElement | undefined {
  if (refs.length === 0) {
    return undefined;
  }
  const shown = isShowingAll ? refs : refs.slice(0, MAX_LISTED);
  return (
    <div className="vsc-pill-row" data-testid={testId}>
      <span className="text-cap">{label}</span>
      {shown.map(renderContainedBadge)}
      {renderShowAll(refs.length, isShowingAll, expand)}
    </div>
  );
}

function renderDescribe(describe: string | undefined): ReactElement | undefined {
  if (describe === undefined || describe.length === 0) {
    return undefined;
  }
  return (
    <div className="vsc-pill-row">
      <span className="text-cap">Derives from</span>
      <code className="chip-hash">{describe}</code>
    </div>
  );
}

function renderLinks(
  links: readonly RevisionLinkModel[],
  open: (url: string) => void,
): ReactElement | undefined {
  if (links.length === 0) {
    return undefined;
  }
  return (
    <div className="vsc-pill-row" data-testid="commit-info-links">
      <span className="text-cap">Links</span>
      {links.map((link) => (
        <a
          key={link.url}
          href={link.url}
          className="vsc-link"
          title={link.url}
          onClick={(event) => {
            // The system browser opens it; the webview itself never navigates away
            event.preventDefault();
            open(link.url);
          }}
        >
          {link.caption}
        </a>
      ))}
    </div>
  );
}

/** "authored" when a different committer follows, "committed" when author and committer are the same. */
function getAuthorVerb(commit: CommitDetailModel): string {
  return committerDiffers(commit) ? "authored" : "committed";
}

export function CommitInfo(props: CommitInfoProps): ReactElement {
  const { commit } = props;
  const [showAllBranches, setShowAllBranches] = useState(false);
  const [showAllTags, setShowAllTags] = useState(false);
  const locals = commit.containedIn.filter((ref) => ref.kind === "local");
  const remotes = commit.containedIn.filter((ref) => ref.kind === "remote");
  const tags = commit.containedIn.filter((ref) => ref.kind === "tag");
  return (
    <div
      className="vsc-details-left"
      data-testid="commit-info"
      data-vscode-context={JSON.stringify({
        webviewSection: "commitInfo",
        id: commit.id,
        preventDefaultContextMenuItems: true,
      })}
    >
      <div style={{ display: "flex", gap: "12px", alignItems: "flex-start" }}>
        <span className="avatar avatar-lg" style={{ background: avatarColor(commit.authorName) }}>
          {authorInitials(commit.authorName)}
        </span>
        <div style={{ flex: 1, minWidth: 0 }}>
          <div className="vsc-info-line">
            <a
              className="text-body-md vsc-link"
              href={`mailto:${commit.authorEmail}`}
              title={commit.authorEmail}
            >
              {commit.authorName}
            </a>
            <span className="text-cap">
              {getAuthorVerb(commit)} {formatDetailDate(commit.authorUnixTime)}
            </span>
            {renderCommitter(commit)}
          </div>
          <div className="vsc-info-line" style={{ marginTop: "6px" }}>
            <span className="text-cap">
              Hash{" "}
              <span className="chip-hash" title={commit.id} data-testid="commit-info-hash">
                {commit.shortId}
              </span>
            </span>
            {renderChips(
              "Parents",
              commit.parents.map((parent) => parent.id),
              props.onSelectCommit,
            )}
            {renderChips("Children", props.children, props.onSelectCommit)}
          </div>
        </div>
      </div>
      <pre className="card vsc-message" data-testid="commit-info-message">
        <span className="text-body-md">{commit.subject}</span>
        {renderBody(commit.body)}
      </pre>
      {renderNotes(commit.notes)}
      <div className="vsc-contained" data-testid="commit-info-refs">
        {renderPillRow(
          "Contained in",
          locals,
          showAllBranches,
          () => setShowAllBranches(true),
          "commit-info-branches",
        )}
        {renderPillRow(
          "Remotes",
          remotes,
          showAllBranches,
          () => setShowAllBranches(true),
          "commit-info-remote-branches",
        )}
        {renderPillRow("Tags", tags, showAllTags, () => setShowAllTags(true), "commit-info-tags")}
        {renderDescribe(commit.describe)}
        {renderLinks(commit.links, props.onOpenLink)}
      </div>
    </div>
  );
}

/** Left half for a working-tree row: what is pending and how to commit it (or stash, or reset). */
export function UncommittedInfo(props: {
  readonly kind: "worktree" | "index";
  readonly fileCount: number;
  onCommand(commandId: string): void;
}): ReactElement {
  const isIndex = props.kind === "index";
  const copy = getUncommittedCopy(props.kind, props.fileCount);
  return (
    <div className="vsc-details-left" data-testid="commit-info">
      <div className="card" style={{ padding: "10px 12px" }}>
        <div className="text-body-md" style={{ color: "var(--accent)", fontStyle: "italic" }}>
          {copy.title}
        </div>
        <div className="text-sec" style={{ marginTop: "4px" }}>
          {copy.summary}
        </div>
      </div>
      <div style={{ marginTop: "12px", display: "flex", gap: "8px", flexWrap: "wrap" }}>
        <button className="btn btn-primary btn-sm" onClick={() => props.onCommand("gitext.commit")}>
          Commit…
        </button>
        <button className="btn btn-sm" onClick={() => props.onCommand(copy.stashCommand)}>
          {copy.stashLabel}
        </button>
        {renderResetButton(isIndex, props.onCommand)}
      </div>
    </div>
  );
}

/** The texts of a working-tree row's pane: the unstaged work, or what is staged in the index. */
function getUncommittedCopy(
  kind: "worktree" | "index",
  fileCount: number,
): {
  readonly title: string;
  readonly summary: string;
  readonly stashCommand: string;
  readonly stashLabel: string;
} {
  const what = fileCount === 1 ? "1 file has" : `${fileCount} files have`;
  if (kind === "index") {
    return {
      title: "Staged changes",
      summary: `${what} staged changes, ready to commit.`,
      stashCommand: "gitext.stashStaged",
      stashLabel: "Stash staged",
    };
  }
  return {
    title: "Uncommitted changes",
    summary: `${what} changes in the working tree. Select the files to include, write a message and commit.`,
    stashCommand: "gitext.stash",
    stashLabel: "Stash",
  };
}

function renderResetButton(
  isIndex: boolean,
  onCommand: (commandId: string) => void,
): ReactElement | undefined {
  if (isIndex) {
    return undefined;
  }
  return (
    <button className="btn btn-sm" onClick={() => onCommand("gitext.resetChanges")}>
      Reset changes…
    </button>
  );
}
