/**
 * The whole Browse screen, the desktop's main window in a webview: toolbar, repository-state banners, the
 * revision grid, and the lower pane with its Commit and File tree tabs (the desktop's Diff tab is VS Code's
 * own diff editor, opened from the file lists). It owns selection, filter and layout (view state); all data
 * comes from the host through the hooks, and all actions are `gitext.*` commands (G4).
 */
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type ReactElement,
} from "react";
import {
  DEFAULT_REVISION_FILTER,
  isFilterActive,
  type BrowseRequest,
  type BrowseStateModel,
  type ChangedFilesModel,
  type FileTarget,
  type GridRowModel,
  type RevisionFilterModel,
} from "../../shared/service-contract.js";
import { Icon } from "../icons.js";
import { useRuntime } from "../runtime.js";
import {
  MIN_DETAILS_COLUMN_WIDTH,
  MIN_DETAILS_HEIGHT,
  primaryId,
  useViewState,
  type FilesMode,
  type ViewState,
} from "../view-state.js";
import { AdvancedFilterSheet } from "./AdvancedFilterSheet.js";
import { RepoStateBanner } from "./Banners.js";
import { ChangedFiles, type FilesSource } from "./ChangedFiles.js";
import { CommitInfo, UncommittedInfo } from "./CommitInfo.js";
import {
  INDEX_ID,
  navigationTarget,
  selectedCommitIds,
  WORKTREE_ID,
  type GridEntry,
} from "./grid/grid-entries.js";
import {
  useAppearance,
  useBrowseRequests,
  useBrowseState,
  useCommitDetails,
  useFilesBetween,
  useRepoChangeCounter,
  useRevisionFeed,
  useWorkingChanges,
  type Loadable,
  type RevealTarget,
} from "./hooks.js";
import { RevisionGrid } from "./RevisionGrid.js";
import { SearchPanel } from "./search/SearchPanel.js";
import { describeHistoryError } from "./search/search-view-logic.js";
import { useSmartSearch } from "./search/use-smart-search.js";
import { Toolbar } from "./Toolbar.js";

/** A rejected call has already been reported by the host to the user. */
function ignoreFailure(): void {
  return undefined;
}

export interface BrowsePanelProps {
  /** Injected so tests can pin relative dates. */
  readonly now?: () => Date;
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

function renderBanner(
  kind: "warning" | "danger",
  message: string | undefined,
  onDismiss: () => void,
  retry?: () => void,
): ReactElement | undefined {
  if (message === undefined) {
    return undefined;
  }
  return (
    <div className={`banner banner-${kind} vsc-banner`} role="alert" data-testid={`banner-${kind}`}>
      <Icon name="alert" size={15} />
      <div className="banner-text text-sec">{message}</div>
      <div className="banner-actions">
        {renderRetry(retry)}
        <button className="btn btn-icon-sm" title="Dismiss" aria-label="Dismiss" onClick={onDismiss}>
          <Icon name="close" size={12} />
        </button>
      </div>
    </div>
  );
}

function renderRetry(retry: (() => void) | undefined): ReactElement | undefined {
  if (retry === undefined) {
    return undefined;
  }
  return (
    <button className="btn btn-sm" onClick={retry}>
      Retry
    </button>
  );
}

// ---- Lower pane ----

interface DetailsProps {
  readonly view: ViewState;
  readonly entries: readonly GridEntry[];
  readonly rows: readonly GridRowModel[];
  readonly historyToken: number;
  readonly anyToken: number;
  onFilesMode(mode: FilesMode): void;
  onLeftWidth(width: number): void;
  onOpenFile(target: FileTarget): void;
  onSelectCommit(id: string): void;
  onOpenLink(url: string): void;
  onCommand(commandId: string): void;
}

/** What the lower pane shows for the selection. */
type DetailsSubject =
  | { readonly kind: "none" }
  | { readonly kind: "working"; readonly staged: boolean }
  | { readonly kind: "range"; readonly fromId: string; readonly toId: string }
  | { readonly kind: "commit"; readonly id: string };

/** Two selected commits compare (older → newer); one is shown alone; a working row shows its files. */
export function detailsSubject(view: ViewState, entries: readonly GridEntry[]): DetailsSubject {
  const primary = primaryId(view);
  if (primary === WORKTREE_ID || primary === INDEX_ID) {
    return { kind: "working", staged: primary === INDEX_ID };
  }
  const commits = selectedCommitIds(view.selectedIds);
  if (commits.length === 2) {
    const ids = entries.map((entry) => (entry.kind === "commit" ? entry.row.id : ""));
    const [first, second] = commits as [string, string];
    // The grid lists newer commits first: the lower one is the older side of the range
    return ids.indexOf(first) < ids.indexOf(second)
      ? { kind: "range", fromId: second, toId: first }
      : { kind: "range", fromId: first, toId: second };
  }
  if (primary === undefined) {
    return { kind: "none" };
  }
  return { kind: "commit", id: primary };
}

function onlySide(files: ChangedFilesModel, staged: boolean): ChangedFilesModel {
  const side = files.files.filter((file) => file.isStaged === staged);
  return {
    files: side,
    totalAdded: side.reduce((sum, file) => sum + (file.added ?? 0), 0),
    totalRemoved: side.reduce((sum, file) => sum + (file.removed ?? 0), 0),
  };
}

function workingKind(staged: boolean): "worktree" | "index" {
  return staged ? "index" : "worktree";
}

function WorkingDetails(props: DetailsProps & { readonly staged: boolean }): ReactElement {
  const changes = useWorkingChanges(true, props.anyToken);
  if (changes === undefined || changes.kind === "loading") {
    return renderLoadingDetails();
  }
  if (changes.kind === "error") {
    return renderDetailsError(changes.message);
  }
  const files = onlySide(changes.value, props.staged);
  return (
    <>
      <UncommittedInfo
        kind={workingKind(props.staged)}
        fileCount={files.files.length}
        onCommand={props.onCommand}
      />
      <ChangedFiles
        files={files}
        mode={props.view.filesMode}
        source={{ kind: "worktree", staged: props.staged }}
        onModeChange={props.onFilesMode}
        onOpenFile={props.onOpenFile}
      />
    </>
  );
}

function RangeDetails(
  props: DetailsProps & { readonly fromId: string; readonly toId: string },
): ReactElement {
  const files = useFilesBetween({ fromId: props.fromId, toId: props.toId }, props.historyToken);
  if (files === undefined || files.kind === "loading") {
    return renderLoadingDetails();
  }
  if (files.kind === "error") {
    return renderDetailsError(files.message);
  }
  return (
    <>
      <div className="vsc-details-left" data-testid="range-info">
        <div className="card" style={{ padding: "10px 12px" }}>
          <div className="text-body-md">Comparing two commits</div>
          <div className="text-sec" style={{ marginTop: "6px" }}>
            Changes from <span className="chip-hash">{props.fromId.slice(0, 7)}</span> to{" "}
            <span className="chip-hash">{props.toId.slice(0, 7)}</span>. Click a file to see its diff.
          </div>
        </div>
      </div>
      <ChangedFiles
        files={files.value}
        mode={props.view.filesMode}
        source={{ kind: "range", fromId: props.fromId, toId: props.toId }}
        onModeChange={props.onFilesMode}
        onOpenFile={props.onOpenFile}
      />
    </>
  );
}

function CommitDetails(props: DetailsProps & { readonly id: string }): ReactElement {
  // A merge commit can be viewed against each parent; another commit starts from the first parent again
  const [parent, setParent] = useState({ id: props.id, index: 0 });
  const parentIndex = parent.id === props.id ? parent.index : 0;
  const commit = useCommitDetails(props.id, parentIndex, props.historyToken);
  if (commit === undefined || commit.kind === "loading") {
    return renderLoadingDetails();
  }
  if (commit.kind === "error") {
    return renderDetailsError(commit.message);
  }
  const value = commit.value;
  const parents = value.parents.map((entry) => entry.id);
  const source: FilesSource =
    value.parentIndex > 0
      ? { kind: "commit", commitId: value.id, parentId: parents[value.parentIndex] }
      : { kind: "commit", commitId: value.id };
  // Children come from the loaded rows: commits that list this one as a parent
  const children = props.rows.filter((row) => row.parentIds.includes(value.id)).map((row) => row.id);
  return (
    <>
      <CommitInfo
        commit={value}
        children={children}
        onSelectCommit={props.onSelectCommit}
        onOpenLink={props.onOpenLink}
      />
      <ChangedFiles
        files={value.files}
        mode={props.view.filesMode}
        source={source}
        parents={parents}
        parentIndex={value.parentIndex}
        onParentChange={(index) => setParent({ id: props.id, index })}
        onModeChange={props.onFilesMode}
        onOpenFile={props.onOpenFile}
      />
    </>
  );
}

function renderCommitTab(props: DetailsProps, subject: DetailsSubject): ReactElement {
  switch (subject.kind) {
    case "none":
      return (
        <div className="vsc-center">
          <span className="text-sec">Select a commit.</span>
        </div>
      );
    case "working":
      return <WorkingDetails {...props} staged={subject.staged} />;
    case "range":
      return <RangeDetails {...props} fromId={subject.fromId} toId={subject.toId} />;
    case "commit":
      return <CommitDetails key={subject.id} {...props} id={subject.id} />;
  }
}

function Details(props: DetailsProps): ReactElement {
  const subject = detailsSubject(props.view, props.entries);
  const body = renderCommitTab(props, subject);
  return <DetailsBody {...props}>{body}</DetailsBody>;
}

/**
 * The commit tab's two columns (message left, changed files right) come from different components, so the
 * vertical splitter is overlaid on their shared edge instead of sitting between them; the left column's
 * width reaches them through a CSS variable.
 */
function DetailsBody(props: DetailsProps & { readonly children: ReactElement }): ReactElement {
  const bodyRef = useRef<HTMLDivElement>(null);
  const [isDragging, setIsDragging] = useState(false);
  const { onLeftWidth } = props;
  useEffect(() => {
    if (!isDragging) {
      return;
    }
    const onMove = (event: MouseEvent): void => {
      const body = bodyRef.current;
      if (body === null) {
        return;
      }
      const rect = body.getBoundingClientRect();
      // Keep a minimum for the files column too, so the splitter can never be dragged out of reach
      const max = Math.max(MIN_DETAILS_COLUMN_WIDTH, rect.width - MIN_DETAILS_COLUMN_WIDTH);
      onLeftWidth(Math.max(MIN_DETAILS_COLUMN_WIDTH, Math.min(Math.round(event.clientX - rect.left), max)));
    };
    const onUp = (): void => setIsDragging(false);
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    return () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
  }, [isDragging, onLeftWidth]);
  return (
    <div
      className="vsc-details-body"
      ref={bodyRef}
      style={{ "--vsc-left-width": `${props.view.detailsLeftWidth}px` } as CSSProperties}
    >
      {props.children}
      {renderColumnSplitter(isDragging, () => setIsDragging(true), props.view.detailsLeftWidth)}
    </div>
  );
}

function columnSplitterClass(isDragging: boolean): string {
  return isDragging ? "vsc-vsplitter vsc-splitter-active" : "vsc-vsplitter";
}

function renderColumnSplitter(
  isDragging: boolean,
  onDown: () => void,
  left: number,
): ReactElement | undefined {
  return (
    <div
      className={columnSplitterClass(isDragging)}
      style={{ left: `${left - 3}px` }}
      onMouseDown={onDown}
      role="separator"
      aria-orientation="vertical"
      data-testid="details-column-splitter"
    />
  );
}

function splitterClass(isDragging: boolean): string {
  return isDragging ? "vsc-splitter vsc-splitter-active" : "vsc-splitter";
}

function renderDetails(
  isDragging: boolean,
  details: DetailsProps,
  onSplitterDown: () => void,
  onClose: () => void,
): ReactElement | undefined {
  if (!details.view.detailsOpen) {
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
          height: `${details.view.detailsHeight}px`,
          flex: "none",
          display: "flex",
          flexDirection: "column",
          minHeight: 0,
        }}
        data-testid="details-panel"
      >
        <div className="vsc-details-header">
          <div className="tabbar vsc-tabbar" role="tablist" aria-label="Details">
            <button
              className="tabbar-item tabbar-item-on"
              role="tab"
              aria-selected={true}
              data-testid="tab-commit"
            >
              Commit
            </button>
          </div>
          <div style={{ flex: 1 }} />
          <button className="btn btn-icon-sm" title="Close panel" aria-label="Close panel" onClick={onClose}>
            <Icon name="close" size={13} />
          </button>
        </div>
        <Details {...details} />
      </div>
    </>
  );
}

function renderReopenDetails(isOpen: boolean, reopen: () => void): ReactElement | undefined {
  if (isOpen) {
    return undefined;
  }
  return (
    <button className="btn btn-flat btn-sm vsc-reopen-details" onClick={reopen} data-testid="reopen-details">
      Show details
    </button>
  );
}

function renderAdvancedFilter(
  isOpen: boolean,
  filter: RevisionFilterModel,
  onApply: (filter: RevisionFilterModel) => void,
  onClose: () => void,
): ReactElement | undefined {
  if (!isOpen) {
    return undefined;
  }
  return <AdvancedFilterSheet filter={filter} onApply={onApply} onClose={onClose} />;
}

// ---- The screen ----

function getHeadKey(
  isSettled: boolean,
  repo: string | undefined,
  branch: string | undefined,
  headId: string | undefined,
): string | undefined {
  if (!isSettled || headId === undefined) {
    return undefined;
  }
  return `${repo ?? ""}\u0000${branch ?? ""}\u0000${headId}`;
}

function isWorkingRow(id: string): boolean {
  return id === WORKTREE_ID || id === INDEX_ID;
}

/** The commit rows as grid entries (navigation looks only at commits). */
function commitEntries(rows: readonly GridRowModel[]): readonly GridEntry[] {
  return rows.map((row) => ({ kind: "commit", row }));
}

function renderMain(props: {
  readonly state: BrowseStateModel;
  readonly runCommand: (commandId: string, ...args: readonly unknown[]) => void;
}): ReactElement | undefined {
  const { state, runCommand } = props;
  if (!state.gitFound) {
    return renderMessageScreen(
      "git was not found",
      "Install git 2.43 or newer, or set the path in settings.",
      <button className="btn btn-sm" onClick={() => runCommand("gitext.openSettings")}>
        Open settings
      </button>,
    );
  }
  if (state.activeRepo === undefined) {
    return renderMessageScreen(
      "No git repository",
      "Open a folder that contains a git repository, or pick one.",
      <button className="btn btn-primary btn-sm" onClick={() => runCommand("gitext.openRepository")}>
        Open Repository…
      </button>,
    );
  }
  return undefined;
}

export function BrowsePanel(props: BrowsePanelProps): ReactElement {
  const { services } = useRuntime();
  const state = useBrowseState();
  const [view, updateView] = useViewState();
  const historyToken = useRepoChangeCounter(true);
  const anyToken = useRepoChangeCounter(false);
  const appearance = useAppearance(historyToken);
  const [reveal, setReveal] = useState<RevealTarget | undefined>(undefined);
  // One counter for every reveal; the ones the panel made on its own (the HEAD jump) are remembered so a miss is silent
  const revealNonce = useRef(0);
  /** Automatic reveals (the HEAD jump) by nonce, with the count of user picks when each was requested. */
  const automaticReveals = useRef(new Map<number, number>());
  /** Rows the user picked in the grid so far: an automatic jump arriving after a pick must not replace it. */
  const userPicks = useRef(0);
  const feed = useRevisionFeed(view.filter, state?.activeRepo, historyToken, reveal);
  const [isDragging, setIsDragging] = useState(false);
  const [isAdvancedOpen, setIsAdvancedOpen] = useState(false);
  const [findRequest, setFindRequest] = useState(0);
  const [notice, setNotice] = useState<string | undefined>(undefined);
  const rootRef = useRef<HTMLDivElement>(null);
  // The history token at the time Refresh was pressed; HEAD is revealed once a newer one has been read
  const refreshFromToken = useRef<number | undefined>(undefined);
  const historyTokenRef = useRef(historyToken);
  historyTokenRef.current = historyToken;
  const getNow = props.now;
  // Also re-read on every history change (Refresh bumps the token): a refresh that returns the same rows must
  // still move "11 minutes ago" forward, and `feed.rows` alone would not change then
  const now = useMemo(() => (getNow === undefined ? new Date() : getNow()), [getNow, feed.rows, historyToken]);
  const entries = useMemo(() => commitEntries(feed.rows), [feed.rows]);

  const runCommand = useCallback(
    (commandId: string, ...args: readonly unknown[]) => {
      // The host already tells the user about a failed command (error message, output channel): nothing to add here
      // An explicit Refresh returns to HEAD even when HEAD itself did not move (desktop `refreshAndFocusHead`)
      if (commandId === "gitext.refresh") {
        refreshFromToken.current = historyTokenRef.current;
      }
      void services.runCommand(commandId, ...args).catch(ignoreFailure);
    },
    [services],
  );
  // The selection as last set, known at once (a state update only lands with the next render): the default
  // selection below must never replace a row the user clicked in the same moment the first page arrived
  const selectionRef = useRef(view.selectedIds);
  const selectRows = useCallback(
    (ids: readonly string[]) => {
      selectionRef.current = ids;
      updateView({ selectedIds: ids });
      // The host keeps the selection for palette commands and keybindings (cherry-pick, revert…)
      void services.setSelection(selectedCommitIds(ids)).catch(ignoreFailure);
    },
    [services, updateView],
  );
  // The user picked rows in the grid: the first click on a commit also opens the details pane when it is closed.
  // Automatic selections (HEAD jump, default selection) go through `selectRows` and never open it.
  const pickRows = useCallback(
    (ids: readonly string[]) => {
      selectionRef.current = ids;
      userPicks.current += 1;
      updateView({ selectedIds: ids, ...(ids.length > 0 ? { detailsOpen: true } : {}) });
      void services.setSelection(selectedCommitIds(ids)).catch(ignoreFailure);
    },
    [services, updateView],
  );
  const changeFilter = useCallback(
    (patch: Partial<RevisionFilterModel>) => updateView({ filter: { ...view.filter, ...patch } }),
    [updateView, view.filter],
  );
  const openFile = useCallback(
    (target: FileTarget) => void services.openFile(target).catch(ignoreFailure),
    [services],
  );
  const openLink = useCallback((url: string) => void services.openLink(url).catch(ignoreFailure), [services]);
  // A commit picked by link (parent, child) or command: selected at once when loaded, else loaded first
  const revealCommit = useCallback((id: string) => {
    revealNonce.current += 1;
    setReveal({ id, nonce: revealNonce.current });
  }, []);

  // Smart Search is a mode of the toolbar's filter field, not a second search box: the field's text, toggles and keys
  // drive it, and its hits are listed above the grid
  const smartSearch = useSmartSearch({
    filter: view.filter,
    onFilterChange: changeFilter,
    search: (request) => services.searchCommits(request),
    onReveal: revealCommit,
  });
  // `gitext.searchCommits` and the Find bar's button: switch the field to smart mode and put the cursor in it
  const openSmartSearch = (): void => {
    changeFilter({ smart: true });
    const field = rootRef.current?.querySelector<HTMLInputElement>("[data-testid=toolbar-search]");
    field?.focus();
    field?.select();
  };

  // Double-click: a working row opens the commit flow; a commit opens its details (and the pane, if closed)
  const activateRow = (id: string): void => {
    if (isWorkingRow(id)) {
      runCommand("gitext.commit");
      return;
    }
    updateView({ detailsOpen: true });
  };

  // What `gitext.*` commands ask of the grid (Go to commit…, Find, Filter for branch…)
  useBrowseRequests((request: BrowseRequest) => {
    switch (request.kind) {
      case "reveal":
        revealCommit(request.id);
        return;
      case "navigate": {
        const target = navigationTarget(entries, primaryId(view), request.to, feed.headId);
        if (target === undefined) {
          setNotice(
            request.to === "child" ? "No child of this commit is in the list." : "There is no such commit.",
          );
          return;
        }
        revealCommit(target);
        return;
      }
      case "find":
        setFindRequest((value) => value + 1);
        return;
      case "search":
        openSmartSearch();
        return;
      case "filter":
        changeFilter(request.filter);
        return;
      case "resetFilters":
        updateView({ filter: DEFAULT_REVISION_FILTER });
        return;
      case "advancedFilter":
        setIsAdvancedOpen(true);
        return;
    }
  });

  // A requested commit is selected once it is loaded, or reported when the filter leaves it out
  const handledReveal = useRef(0);
  useEffect(() => {
    const status = feed.reveal;
    if (status.kind === "none" || status.kind === "pending" || status.nonce === handledReveal.current) {
      return;
    }
    handledReveal.current = status.nonce;
    const picksAtRequest = automaticReveals.current.get(status.nonce);
    if (status.kind === "loaded") {
      // The user picked a row since the HEAD jump was asked for (the page was still settling): theirs wins
      if (picksAtRequest !== undefined && picksAtRequest !== userPicks.current) {
        return;
      }
      selectRows([status.id]);
      return;
    }
    // The automatic HEAD jump stays quiet when HEAD is filtered out; only a requested commit is reported
    if (picksAtRequest !== undefined) {
      return;
    }
    setNotice("That revision is not in the list with the current filter.");
  }, [feed.reveal, selectRows]);

  // Jump to the checked-out commit (desktop `browse-window.tsx` HEAD jump): when the repository opens, when HEAD
  // changes (checkout, switch, reset, commit, from here or a terminal) and on an explicit Refresh. The key is
  // branch *and* commit: switching `main` -> `develop` on the same commit must still jump. It is only compared
  // once the branch (state) and the commit (page) have both settled, so a half-updated pair never jumps to a
  // stale row.
  const isHeadSettled =
    state?.activeRepo !== undefined && feed.isLoaded && !feed.isLoading && !feed.isHeadPending;
  const headKey = getHeadKey(isHeadSettled, state?.activeRepo, state?.branch, feed.headId);
  const lastHeadKey = useRef<string | undefined>(undefined);
  useEffect(() => {
    const headId = feed.headId;
    if (headKey === undefined || headId === undefined || view.filter.reflog) {
      return;
    }
    // HEAD's own lookup (the feed's HEAD jump) already widened the page as far as it goes: a HEAD that is
    // still not loaded is out of reach or filtered out, so there is nothing to jump to
    if (!feed.rows.some((row) => row.id === headId)) {
      return;
    }
    const isRefresh = refreshFromToken.current !== undefined && historyToken > refreshFromToken.current;
    if (headKey === lastHeadKey.current && !isRefresh) {
      return;
    }
    lastHeadKey.current = headKey;
    refreshFromToken.current = undefined;
    // Loads deeper history when HEAD is beyond the first page, then selects it and the grid scrolls to it
    revealNonce.current += 1;
    automaticReveals.current.set(revealNonce.current, userPicks.current);
    setReveal({ id: headId, nonce: revealNonce.current });
  }, [headKey, feed.headId, feed.rows, historyToken, view.filter.reflog]);

  // Default selection, as the desktop opens: the checked-out commit's row (the grid scrolls to it), else the
  // newest commit when HEAD is filtered out or out of reach, else a working-tree row of an empty history
  const unstagedCount = state?.unstagedCount ?? 0;
  const stagedCount = state?.stagedCount ?? 0;
  const primary = primaryId(view);
  useEffect(() => {
    // HEAD is still being loaded by the HEAD jump: selecting the newest commit meanwhile would read its
    // details only to drop them a moment later
    if (primary !== undefined || state?.activeRepo === undefined || feed.isHeadPending || feed.isLoading) {
      return;
    }
    // A row was picked after this render (the user clicked while the first page was landing): keep it
    if (selectionRef.current.length > 0) {
      return;
    }
    // Nothing has been read yet: choosing now would pick a working row before HEAD's row exists
    if (!feed.isLoaded) {
      return;
    }
    const headRow = feed.rows.find((row) => row.id === feed.headId);
    const working = unstagedCount > 0 ? WORKTREE_ID : stagedCount > 0 ? INDEX_ID : undefined;
    const fallback = headRow?.id ?? feed.rows[0]?.id ?? working;
    if (fallback !== undefined) {
      selectRows([fallback]);
    }
  }, [
    primary,
    state?.activeRepo,
    unstagedCount,
    stagedCount,
    feed.headId,
    feed.rows,
    feed.isHeadPending,
    feed.isLoading,
    feed.isLoaded,
    selectRows,
  ]);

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
  const screen = renderMain({ state, runCommand });
  if (screen !== undefined) {
    return <div className="vsc-root gx">{screen}</div>;
  }

  return (
    <div className="vsc-root gx" ref={rootRef}>
      <Toolbar
        state={state}
        filter={view.filter}
        onFilterChange={changeFilter}
        onCommand={runCommand}
        onSelectRepository={(path) => void services.selectRepository(path)}
        loadBranches={() => services.getBranches()}
        onAdvancedFilter={() => setIsAdvancedOpen(true)}
        onFilterKeyDown={smartSearch.handleKey}
      />
      <RepoStateBanner state={state} onCommand={runCommand} />
      {renderBanner("danger", describeHistoryError(feed.error, view.filter), feed.reload, feed.reload)}
      {renderBanner("warning", notice, () => setNotice(undefined))}
      <SearchPanel search={smartSearch} />
      <div className="vsc-grid-area vsc-grid-area-fill">
        <RevisionGrid
          rows={feed.rows}
          headId={feed.headId}
          currentBranch={state.branch}
          unstagedCount={unstagedCount}
          stagedCount={stagedCount}
          showWorkingRows={!view.filter.reflog}
          selectedIds={view.selectedIds}
          appearance={appearance}
          hasMore={feed.hasMore}
          isLoading={feed.isLoading}
          now={now}
          isFilterActive={isFilterActive(view.filter)}
          filterText={view.filter.text}
          findRequest={findRequest}
          onSmartSearch={openSmartSearch}
          graphWidth={view.graphWidth}
          columns={view.columns}
          onGraphWidthChange={(graphWidth) => updateView({ graphWidth })}
          onColumnsChange={(columns) => updateView({ columns })}
          onSelectionChange={pickRows}
          onLoadMore={feed.loadMore}
          onActivate={activateRow}
          onResetFilters={() => updateView({ filter: DEFAULT_REVISION_FILTER })}
        />
        {renderReopenDetails(view.detailsOpen, () => updateView({ detailsOpen: true }))}
      </div>
      {renderDetails(
        isDragging,
        {
          view,
          entries,
          rows: feed.rows,
          historyToken,
          anyToken,
          onFilesMode: (mode) => updateView({ filesMode: mode }),
          onLeftWidth: (detailsLeftWidth) => updateView({ detailsLeftWidth }),
          onOpenFile: openFile,
          onSelectCommit: revealCommit,
          onOpenLink: openLink,
          onCommand: runCommand,
        },
        () => setIsDragging(true),
        () => updateView({ detailsOpen: false }),
      )}
      {renderAdvancedFilter(
        isAdvancedOpen,
        view.filter,
        (filter) => updateView({ filter }),
        () => setIsAdvancedOpen(false),
      )}
    </div>
  );
}

export type { Loadable };
