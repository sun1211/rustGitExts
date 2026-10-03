/**
 * The whole Browse screen (design "Screen — VS Code extension"): toolbar, revision grid, and the bottom
 * split of COMMIT DETAILS (message left, changed files right). It owns selection and view state; all
 * data comes from the host through the hooks, and all actions are `gitext.*` commands.
 */
import { useCallback, useEffect, useMemo, useRef, useState, type ReactElement } from "react";
import type { ChangedFilesModel, FileTarget } from "../../shared/service-contract.js";
import { Icon } from "../icons.js";
import { useRuntime } from "../runtime.js";
import { MIN_DETAILS_HEIGHT, useViewState } from "../view-state.js";
import { ChangedFiles } from "./ChangedFiles.js";
import { CommitInfo, UncommittedInfo } from "./CommitInfo.js";
import {
  useBrowseState,
  useCommitDetails,
  useRepoChangeCounter,
  useRevisionFeed,
  useWorkingChanges,
  type Loadable,
} from "./hooks.js";
import { RevisionGrid, WORKTREE_ID } from "./RevisionGrid.js";
import { Toolbar } from "./Toolbar.js";

/** A rejected call has already been reported by the host to the user. */
function ignoreFailure(): void {
  return undefined;
}

export interface BrowsePanelProps {
  /** Injected so tests can pin relative dates. */
  readonly now?: () => Date;
}

function renderStateBanner(
  kind: "info" | "warning" | "danger",
  icon: "alert" | "check",
  children: ReactElement,
): ReactElement {
  return (
    <div className={`banner banner-${kind} vsc-banner`} role="alert">
      <Icon name={icon} size={15} />
      {children}
    </div>
  );
}

const OPERATION_LABELS: Readonly<Record<string, string>> = {
  merging: "Merge in progress",
  rebasing: "Rebase in progress",
  "rebasing-interactive": "Interactive rebase in progress",
  bisecting: "Bisect in progress",
  "cherry-picking": "Cherry-pick in progress",
  reverting: "Revert in progress",
  "applying-mailbox": "Patch application in progress",
};

/** The in-progress strip (design "Banner — operation strip"): what is running and how to continue or abort. */
function OperationBanner(props: {
  readonly repoState: string;
  onCommand(commandId: string): void;
}): ReactElement | undefined {
  const label = OPERATION_LABELS[props.repoState];
  if (label === undefined) {
    return undefined;
  }
  return renderStateBanner(
    "warning",
    "alert",
    <>
      <div className="banner-text text-sec">
        {label}. Resolve any conflicts, then continue — or abort to go back.
      </div>
      <div className="banner-actions">
        <button className="btn btn-sm" onClick={() => props.onCommand("gitext.continueOperation")}>
          Continue
        </button>
        <button className="btn btn-sm" onClick={() => props.onCommand("gitext.abortOperation")}>
          Abort
        </button>
      </div>
    </>,
  );
}

function renderMessageScreen(title: string, detail: string, action: ReactElement | undefined): ReactElement {
  return (
    <div className="vsc-center">
      <div className="empty-state">
        <Icon name="folder" size={34} />
        <span className="text-body-md">{title}</span>
        <span className="text-sec">{detail}</span>
        {action}
      </div>
    </div>
  );
}

function renderLoadingDetails(): ReactElement {
  return (
    <div className="vsc-center" data-testid="details-loading">
      <span className="spinner" />
    </div>
  );
}

function renderDetailsError(message: string): ReactElement {
  return (
    <div className="vsc-center">
      <div className="banner banner-danger" role="alert">
        <Icon name="alert" size={15} />
        <div className="banner-text text-sec">{message}</div>
      </div>
    </div>
  );
}

interface DetailsProps {
  readonly selectedId: string | undefined;
  readonly filesMode: "list" | "tree";
  readonly historyToken: number;
  readonly anyToken: number;
  onFilesMode(mode: "list" | "tree"): void;
  onOpenFile(target: FileTarget): void;
  onSelectParent(id: string): void;
  onCommand(commandId: string): void;
}

function renderWorktreeDetails(
  props: DetailsProps,
  changes: Loadable<ChangedFilesModel> | undefined,
): ReactElement {
  if (changes === undefined || changes.kind === "loading") {
    return renderLoadingDetails();
  }
  if (changes.kind === "error") {
    return renderDetailsError(changes.message);
  }
  return (
    <>
      <UncommittedInfo
        fileCount={changes.value.files.length}
        onCommit={() => props.onCommand("gitext.commit")}
      />
      <ChangedFiles
        files={changes.value}
        mode={props.filesMode}
        commitId={undefined}
        onModeChange={props.onFilesMode}
        onOpenFile={props.onOpenFile}
      />
    </>
  );
}

/** Bottom split: left message/metadata, right changed files, both always visible. */
function Details(props: DetailsProps): ReactElement {
  const isWorktree = props.selectedId === WORKTREE_ID;
  const commit = useCommitDetails(props.selectedId, isWorktree, props.historyToken);
  const worktree = useWorkingChanges(isWorktree, props.anyToken);
  if (isWorktree) {
    return renderWorktreeDetails(props, worktree);
  }
  if (commit === undefined || commit.kind === "loading") {
    return renderLoadingDetails();
  }
  if (commit.kind === "error") {
    return renderDetailsError(commit.message);
  }
  return (
    <>
      <CommitInfo commit={commit.value} onSelectParent={props.onSelectParent} />
      <ChangedFiles
        files={commit.value.files}
        mode={props.filesMode}
        commitId={commit.value.id}
        onModeChange={props.onFilesMode}
        onOpenFile={props.onOpenFile}
      />
    </>
  );
}

function splitterClass(isDragging: boolean): string {
  return isDragging ? "vsc-splitter vsc-splitter-active" : "vsc-splitter";
}

function renderFeedError(message: string | undefined, retry: () => void): ReactElement | undefined {
  if (message === undefined) {
    return undefined;
  }
  return renderStateBanner(
    "danger",
    "alert",
    <>
      <div className="banner-text text-sec">Could not read history: {message}</div>
      <div className="banner-actions">
        <button className="btn btn-sm" onClick={retry}>
          Retry
        </button>
      </div>
    </>,
  );
}

export function BrowsePanel(props: BrowsePanelProps): ReactElement {
  const { services } = useRuntime();
  const state = useBrowseState();
  const [view, updateView] = useViewState();
  const historyToken = useRepoChangeCounter(true);
  const anyToken = useRepoChangeCounter(false);
  const feed = useRevisionFeed(view, state?.activeRepo, historyToken);
  const [isDragging, setIsDragging] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const getNow = props.now;
  const now = useMemo(() => (getNow === undefined ? new Date() : getNow()), [getNow, feed.rows]);

  const runCommand = useCallback(
    (commandId: string, ...args: readonly unknown[]) => {
      // The host already tells the user about a failed command (error message, output channel): nothing to add here
      void services.runCommand(commandId, ...args).catch(ignoreFailure);
    },
    [services],
  );
  const selectRow = useCallback(
    (id: string) => updateView({ selectedId: id, detailsOpen: true }),
    [updateView],
  );
  const openFile = useCallback(
    (target: FileTarget) => void services.openFile(target).catch(ignoreFailure),
    [services],
  );

  // Default selection: the working-tree row when there are changes, else the checked-out commit, else the first row
  const changedCount = state?.changedCount ?? 0;
  useEffect(() => {
    if (view.selectedId !== undefined || state?.activeRepo === undefined) {
      return;
    }
    const fallback = changedCount > 0 ? WORKTREE_ID : (feed.headId ?? feed.rows[0]?.id);
    if (fallback !== undefined) {
      updateView({ selectedId: fallback });
    }
  }, [view.selectedId, state?.activeRepo, changedCount, feed.headId, feed.rows, updateView]);

  // Dragging the splitter resizes the details panel (bottom edge anchored)
  useEffect(() => {
    if (!isDragging) {
      return;
    }
    const onMove = (event: MouseEvent): void => {
      const root = rootRef.current;
      if (root === null) {
        return;
      }
      const rect = root.getBoundingClientRect();
      const height = Math.round(rect.bottom - event.clientY);
      updateView({ detailsHeight: Math.max(MIN_DETAILS_HEIGHT, Math.min(height, rect.height - 200)) });
    };
    const onUp = (): void => setIsDragging(false);
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    return () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
  }, [isDragging, updateView]);

  if (state === undefined) {
    return (
      <div className="vsc-root gx">
        <div className="vsc-center">
          <span className="spinner" />
        </div>
      </div>
    );
  }
  if (!state.gitFound) {
    return (
      <div className="vsc-root gx">
        {renderMessageScreen(
          "git was not found",
          "Install git 2.43 or newer, or set the path in settings.",
          <button className="btn btn-sm" onClick={() => runCommand("gitext.openSettings")}>
            Open settings
          </button>,
        )}
      </div>
    );
  }
  if (state.activeRepo === undefined) {
    return (
      <div className="vsc-root gx">
        {renderMessageScreen(
          "No git repository",
          "Open a folder that contains a git repository, or pick one.",
          <button className="btn btn-primary btn-sm" onClick={() => runCommand("gitext.openRepository")}>
            Open Repository…
          </button>,
        )}
      </div>
    );
  }

  const onCommand = runCommand;
  return (
    <div className="vsc-root gx" ref={rootRef}>
      <Toolbar
        state={state}
        view={view}
        onViewChange={updateView}
        onCommand={onCommand}
        onSelectRepository={(path) => void services.selectRepository(path)}
        loadBranches={() => services.getBranches()}
      />
      <OperationBanner repoState={state.repoState} onCommand={onCommand} />
      {renderFeedError(feed.error, feed.reload)}
      <div className="vsc-grid-area vsc-grid-area-fill">
        <RevisionGrid
          rows={feed.rows}
          maxLanes={feed.maxLanes}
          changedCount={changedCount}
          selectedId={view.selectedId}
          headId={feed.headId}
          hasMore={feed.hasMore}
          isLoading={feed.isLoading}
          now={now}
          onSelect={selectRow}
          onLoadMore={feed.loadMore}
          onOpenUncommitted={() => onCommand("gitext.commit")}
        />
      </div>
      {renderDetails(
        view.detailsOpen,
        view.detailsHeight,
        isDragging,
        {
          selectedId: view.selectedId,
          filesMode: view.filesMode,
          historyToken,
          anyToken,
          onFilesMode: (mode) => updateView({ filesMode: mode }),
          onOpenFile: openFile,
          onSelectParent: selectRow,
          onCommand,
        },
        () => setIsDragging(true),
        () => updateView({ detailsOpen: false }),
      )}
    </div>
  );
}

function renderDetails(
  isOpen: boolean,
  height: number,
  isDragging: boolean,
  details: DetailsProps,
  onSplitterDown: () => void,
  onClose: () => void,
): ReactElement | undefined {
  if (!isOpen) {
    return undefined;
  }
  return (
    <>
      <div
        className={splitterClass(isDragging)}
        onMouseDown={onSplitterDown}
        role="separator"
        aria-orientation="horizontal"
      />
      <div
        style={{
          height: `${height}px`,
          flex: "none",
          display: "flex",
          flexDirection: "column",
          minHeight: 0,
        }}
        data-testid="details-panel"
      >
        <div className="vsc-details-header">
          <span className="text-header">COMMIT DETAILS</span>
          <div style={{ flex: 1 }} />
          <button className="btn btn-icon-sm" title="Close panel" onClick={onClose}>
            <Icon name="close" size={13} />
          </button>
        </div>
        <div className="vsc-details-body">
          <Details {...details} />
        </div>
      </div>
    </>
  );
}
