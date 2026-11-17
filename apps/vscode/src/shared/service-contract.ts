/**
 * The typed contract between the Browse webview and the extension host (plan 03 §5.2, V1-05).
 * The host serves `VsCodeServices` through `serveServices` and the webview calls it through
 * `createRemoteServices<VsCodeServices>`; both sides import only this file, so a method renamed
 * on one side fails the typecheck of the other.
 *
 * Everything here is plain JSON: view models are built by the host from core's domain objects, so the
 * webview never holds git state (principle G3). The one exception is the lane layout: rows carry core's
 * own `GraphRow`, which the webview feeds to core's pure graph functions (highlight, spans), exactly as
 * the desktop's grid does, so both apps draw the same graph.
 */
import type { GraphRow } from "./graph-core.js";

/** Branch-family color keys, same set as core's `BRANCH_FAMILIES` (kept literal: the webview must not import core). */
export type BranchFamilyName =
  "main" | "develop" | "feature" | "release" | "hotfix" | "bugfix" | "chore" | "refactor" | "docs";

export type GridRefKind = "local" | "remote" | "tag" | "stash" | "other";

export interface GridRefModel {
  /** Short name as shown in the badge (`main`, `origin/main`, `v2.4.0`). */
  readonly name: string;
  readonly kind: GridRefKind;
  /** The checked-out branch: drawn with the HEAD badge in front of it. */
  readonly isCurrent: boolean;
  /** Set for local branches whose name matches a convention (`feature/*`): picks the family color. */
  readonly family?: BranchFamilyName;
}

export interface GridRowModel {
  readonly id: string;
  readonly shortId: string;
  readonly subject: string;
  readonly author: string;
  readonly authorEmail: string;
  /** Unix seconds of the author date (0 when unknown). */
  readonly authorUnixTime: number;
  readonly refs: readonly GridRefModel[];
  readonly parentIds: readonly string[];
  /** Lane layout; `undefined` for the reflog, whose entries are not one history (a lone dot is drawn). */
  readonly graph: GraphRow | undefined;
  /** The message after the subject, trimmed to a short preview (the hover card); empty for one-line messages. */
  readonly bodyPreview: string;
  /** The preview stops short of the full message (the hover card ends it with "…"). */
  readonly bodyTruncated: boolean;
  readonly committer: string;
  /** Unix seconds of the commit date (0 when unknown). */
  readonly commitUnixTime: number;
}

/** What the text filter matches (desktop "Filter by"). */
export type TextFilterKind = "message" | "author" | "committer" | "diff";

/** Which branches feed the grid (desktop "Branches"): every ref, the checked-out branch, or `branchFilter`. */
export type BranchScope = "all" | "current" | "filtered";

/** The advanced filter dialog's fields (desktop `RevisionFilterDialog`); dates are `YYYY-MM-DD`. */
export interface AdvancedFilterModel {
  readonly since?: string;
  readonly until?: string;
  readonly author?: string;
  readonly committer?: string;
  readonly message?: string;
  readonly diff?: string;
  /** At most this many commits (0 or absent: no limit). */
  readonly limit?: number;
  readonly hideMerges?: boolean;
}

/** Everything that narrows the grid, as the desktop's `BrowseFilterState`. */
export interface RevisionFilterModel {
  readonly text: string;
  readonly textKind: TextFilterKind;
  /** The toggles inside the filter field (ADR 0019, D12): Match case (Aa), Whole word (ab) and Regex (.*). */
  readonly matchCase: boolean;
  readonly wholeWord: boolean;
  readonly regex: boolean;
  /**
   * The Smart toggle: the field searches by meaning (ranked hits listed above the grid, nothing filtered) instead of
   * narrowing the grid with `git log`.
   */
  readonly smart: boolean;
  readonly scope: BranchScope;
  /** Branch names or revision expressions, space separated (scope `filtered`). */
  readonly branchFilter: string;
  /** Only commits touching this repository-relative path. */
  readonly pathFilter: string;
  readonly reflog: boolean;
  readonly firstParentOnly: boolean;
  readonly advanced: AdvancedFilterModel;
}

/** The desktop's defaults: every branch, nothing filtered. */
export const DEFAULT_REVISION_FILTER: RevisionFilterModel = {
  text: "",
  textKind: "message",
  matchCase: false,
  wholeWord: false,
  regex: false,
  smart: false,
  scope: "all",
  branchFilter: "",
  pathFilter: "",
  reflog: false,
  firstParentOnly: false,
  advanced: {},
};

/** True when any field narrows the list (desktop `isFilterActive`): the empty grid then offers "Clear filter". */
export function isFilterActive(filter: RevisionFilterModel): boolean {
  return (
    filter.scope !== DEFAULT_REVISION_FILTER.scope ||
    // In smart mode the text searches instead of filtering, so it does not narrow the list
    (filter.text.trim().length > 0 && !filter.smart) ||
    filter.pathFilter.trim().length > 0 ||
    filter.firstParentOnly ||
    filter.reflog ||
    Object.values(filter.advanced).some(
      (value) => value !== undefined && value !== "" && value !== 0 && value !== false,
    )
  );
}

export interface RevisionRequest extends RevisionFilterModel {
  /** Rows wanted; the host reads this many from the top of history. */
  readonly maxCount: number;
}

export interface RevisionPageModel {
  readonly rows: readonly GridRowModel[];
  /** `true` when git returned exactly `maxCount` rows, so more history probably exists. */
  readonly hasMore: boolean;
  readonly headId: string | undefined;
  /** Names this page as the `base` of the next request (see `RevisionPageBaseModel`). */
  readonly token?: string;
  /**
   * Leading rows of the request's `base` page that are unchanged: `rows` holds only the rows after them, and
   * the webview keeps its own first `reused` rows (`mergeRevisionPage`). Absent or 0: `rows` is the whole page.
   */
  readonly reused?: number;
}

/**
 * The page the webview already holds, sent with the next request so the host answers with only the rows that
 * changed: "load more" then carries 1000 new rows instead of the whole history read so far, and a refresh that
 * changed nothing carries none.
 */
export interface RevisionPageBaseModel {
  readonly token: string;
  readonly count: number;
}

export type FileChangeKind =
  "added" | "modified" | "deleted" | "renamed" | "copied" | "unmerged" | "untracked";

export interface ChangedFileModel {
  readonly path: string;
  readonly oldPath: string | undefined;
  readonly kind: FileChangeKind;
  /** `undefined` for binary files and untracked files (no numstat). */
  readonly added: number | undefined;
  readonly removed: number | undefined;
  /** Working-tree rows only: the change is already staged. */
  readonly isStaged: boolean;
}

export interface ChangedFilesModel {
  readonly files: readonly ChangedFileModel[];
  readonly totalAdded: number;
  readonly totalRemoved: number;
}

export interface CommitParentModel {
  readonly id: string;
  readonly shortId: string;
}

export interface CommitDetailModel {
  readonly id: string;
  readonly shortId: string;
  readonly authorName: string;
  readonly authorEmail: string;
  readonly authorUnixTime: number;
  readonly committerName: string;
  readonly committerEmail: string;
  readonly committerUnixTime: number;
  readonly parents: readonly CommitParentModel[];
  readonly subject: string;
  /** Message after the subject line, trimmed; empty for one-line messages. */
  readonly body: string;
  /** Every branch and tag that contains the commit ("Contained in"); the pane shows ten and "Show all". */
  readonly containedIn: readonly GridRefModel[];
  /** `git notes` of the commit; empty when it has none. */
  readonly notes: string;
  /** Nearest tag (`git describe`), shown as "Derives from". */
  readonly describe: string | undefined;
  /** Links the user's "Revision links" rules find in the message and branch names (issue trackers, PRs…). */
  readonly links: readonly RevisionLinkModel[];
  /** Index (0-based) of the parent `files` are compared with (a merge commit can be viewed against each). */
  readonly parentIndex: number;
  readonly files: ChangedFilesModel;
}

export interface RevisionLinkModel {
  readonly caption: string;
  readonly url: string;
}

export type RepoStateKind =
  | "clean"
  | "merging"
  | "rebasing"
  | "rebasing-interactive"
  | "bisecting"
  | "cherry-picking"
  | "reverting"
  | "applying-mailbox";

export interface RepoSummaryModel {
  readonly path: string;
  readonly name: string;
}

/** The toolbar's view of the world: repository, branch, counters, and what is running. */
export interface BrowseStateModel {
  readonly gitFound: boolean;
  readonly repos: readonly RepoSummaryModel[];
  readonly activeRepo: string | undefined;
  /** Checked-out branch; `undefined` on a detached HEAD or with no repository. */
  readonly branch: string | undefined;
  readonly isDetached: boolean;
  readonly upstream: string | undefined;
  readonly ahead: number;
  readonly behind: number;
  /** Files with changes (staged, unstaged, untracked): the Commit button's badge. */
  readonly changedCount: number;
  /** Files with unstaged changes (incl. untracked): the "Uncommitted changes" row. */
  readonly unstagedCount: number;
  /** Files with staged changes: the "Staged changes" row. */
  readonly stagedCount: number;
  /** Unmerged files exist (the Resolve… action). */
  readonly hasConflicts: boolean;
  readonly stashCount: number;
  /** A rebase's progress ("step 2 of 5"); `undefined` when no rebase runs or git does not say. */
  readonly rebaseStep: { readonly step: number; readonly total: number } | undefined;
  readonly repoState: RepoStateKind;
  /** Label of the running operation ("Fetch", "Push"…), shown while it runs. */
  readonly busy: string | undefined;
}

export interface BranchOptionModel {
  readonly name: string;
  readonly isCurrent: boolean;
  readonly isRemote: boolean;
  readonly family?: BranchFamilyName;
}

export type FileTarget =
  | {
      readonly kind: "commit";
      readonly commitId: string;
      readonly file: ChangedFileModel;
      /** The parent the diff is against (a merge commit's chosen parent); the first parent when absent. */
      readonly parentId?: string;
    }
  | { readonly kind: "worktree"; readonly file: ChangedFileModel }
  /** A file changed between two commits (two selected rows, Compare). */
  | {
      readonly kind: "range";
      readonly fromId: string;
      readonly toId: string;
      readonly file: ChangedFileModel;
    }
  /** A file of the tree at a commit (the File tree tab): opened read-only, no diff. */
  | { readonly kind: "revision"; readonly commitId: string; readonly path: string };

/** One entry of a commit's tree (the File tree tab), listed one folder at a time. */
export interface TreeEntryModel {
  readonly path: string;
  readonly name: string;
  /** `tree` is a folder, `commit` a submodule. */
  readonly kind: "blob" | "tree" | "commit";
}

/** The desktop's Colors / Appearance settings that change how the grid draws (core settings, same defaults). */
export interface AppearanceModel {
  /** "Draw non relatives gray": lines and dots of other branches. */
  readonly dimGraph: boolean;
  /** "Draw non relatives text gray". */
  readonly dimText: boolean;
  readonly alternateRows: boolean;
  /** "Highlight authored revisions": the configured `user.email`, lower-cased; `undefined` when off or unknown. */
  readonly authorEmail: string | undefined;
  readonly dateFormat: "relative" | "iso" | "locale";
}

export const DEFAULT_APPEARANCE: AppearanceModel = {
  dimGraph: true,
  dimText: true,
  alternateRows: true,
  authorEmail: undefined,
  dateFormat: "relative",
};

/**
 * Hybrid commit search (ADR 0019). These mirror core's `SearchRequest` / `SearchResponse` field for field and
 * are spelled out here because the webview must not import core; the host returns core's own objects, which
 * are structurally these types.
 */
export type SearchSignalName = "exact" | "lexical" | "semantic";
export type SearchScopeName = "current-branch" | "all-branches";

export interface SearchRequestModel {
  /** Words, "phrases", `author:` `committer:` `path:` `since:` `until:` and `-exclusions`. */
  readonly query: string;
  readonly scope: SearchScopeName;
  readonly matchCase: boolean;
  readonly wholeWord: boolean;
  readonly semantic: boolean;
  readonly limit?: number;
}

export interface SearchRangeModel {
  readonly start: number;
  readonly end: number;
}

export interface SearchSignalDetailModel {
  readonly rank: number;
  readonly score: number;
  readonly contribution: number;
}

export interface SearchHitModel {
  readonly objectId: string;
  readonly subject: string;
  readonly author: string | undefined;
  /** Author time, Unix seconds. */
  readonly unixTime: number;
  readonly score: number;
  /** The signals that found the commit, best contributor first (empty for an operators-only query). */
  readonly matchedBy: readonly SearchSignalName[];
  readonly signals: Readonly<Partial<Record<SearchSignalName, SearchSignalDetailModel>>>;
  readonly subjectRanges: readonly SearchRangeModel[];
  readonly snippet: { readonly text: string; readonly ranges: readonly SearchRangeModel[] } | undefined;
}

export type SearchNoticeKindName =
  | "query-truncated"
  | "terms-dropped"
  | "exclusions-only"
  | "invalid-date"
  | "invalid-path"
  | "semantic-unavailable"
  | "window-truncated";

export interface SearchNoticeModel {
  readonly kind: SearchNoticeKindName;
  readonly detail?: string;
}

export interface SearchResponseModel {
  readonly hits: readonly SearchHitModel[];
  readonly poolSize: number;
  readonly status: {
    readonly indexedCommits: number;
    readonly windowLimit: number;
    readonly isWindowTruncated: boolean;
    readonly semanticModelId: string | undefined;
    readonly semanticCoverage: number;
  };
  readonly notices: readonly SearchNoticeModel[];
}

/** What the webview may ask the host to do. Mutating work goes through `runCommand` (principle G4). */
export interface VsCodeServices {
  getState(): Promise<BrowseStateModel>;
  getRevisions(request: RevisionRequest, base?: RevisionPageBaseModel): Promise<RevisionPageModel>;
  /**
   * Hybrid commit search over the active repository: exact id/ref, keywords and (when asked) semantic
   * similarity, fused by rank. Read-only; the request is rebuilt by the host, which does not trust it.
   */
  searchCommits(request: SearchRequestModel): Promise<SearchResponseModel>;
  /**
   * Position (0-based) of commit `id` in the history `request` describes, looking at most `searchLimit` commits
   * deep; `undefined` when it is not there. Lets the grid load exactly enough rows to include HEAD, which with
   * "All branches" often sorts far below the first page (the desktop's HEAD jump).
   */
  locateRevision(request: RevisionRequest, id: string, searchLimit: number): Promise<number | undefined>;
  /** A commit and its changed files against parent `parentIndex` (0-based; the first parent by default). */
  getCommit(id: string, parentIndex?: number): Promise<CommitDetailModel>;
  /** Files changed from commit `fromId` to commit `toId` (two selected rows). */
  getFilesBetween(fromId: string, toId: string): Promise<ChangedFilesModel>;
  /** One folder of the tree at commit `id` (`path` empty for the root). */
  getTree(id: string, path: string): Promise<readonly TreeEntryModel[]>;
  getAppearance(): Promise<AppearanceModel>;
  /** The grid's selection (first = primary), so palette commands and keybindings act on it. */
  setSelection(ids: readonly string[]): Promise<void>;
  getWorkingChanges(): Promise<ChangedFilesModel>;
  getBranches(): Promise<readonly BranchOptionModel[]>;
  selectRepository(path: string): Promise<void>;
  /** Opens VS Code's own diff (or the file) for a changed file: this pane never renders a diff itself. */
  openFile(target: FileTarget): Promise<void>;
  /** Opens an http(s) link from the commit pane in the system browser; anything else is refused. */
  openLink(url: string): Promise<void>;
  /** Runs a `gitext.*` command with optional arguments; any other id is refused. */
  runCommand(commandId: string, ...args: readonly unknown[]): Promise<void>;
}

/** Events the host pushes to every open webview. */
export const HOST_EVENTS = {
  /** Payload: `BrowseStateModel`. */
  stateChanged: "stateChanged",
  /** Payload: `RepoChangedPayload`. History or the working tree changed: refetch what is on screen. */
  repoChanged: "repoChanged",
  /** Payload: `BrowseRequest`. A command asks the grid to move, search or filter. */
  browseRequest: "browseRequest",
} as const;

/** What a `gitext.*` command (palette, keybinding, context menu) asks of the grid. */
export type BrowseRequest =
  /** Select a commit and scroll to it, loading deeper history when it is not loaded yet. */
  | { readonly kind: "reveal"; readonly id: string }
  | { readonly kind: "navigate"; readonly to: "parent" | "child" | "head" }
  /** Open the find bar. */
  | { readonly kind: "find" }
  /** Open Smart Search (hybrid commit search). */
  | { readonly kind: "search" }
  | { readonly kind: "filter"; readonly filter: Partial<RevisionFilterModel> }
  | { readonly kind: "resetFilters" }
  | { readonly kind: "advancedFilter" };

export interface RepoChangedPayload {
  /** `true` when commits, branches or tags may have changed; `false` when only the working tree did. */
  readonly historyChanged: boolean;
}

/** The only command namespace the webview may run (V3-01 step 6). */
export const COMMAND_PREFIX = "gitext.";

export function isAllowedWebviewCommand(commandId: string): boolean {
  return commandId.startsWith(COMMAND_PREFIX);
}

/** A full or abbreviated object id (hex). Anything else (a ref name, an option-like string) is not a commit id. */
export function isObjectIdLike(value: string): boolean {
  return /^[0-9a-f]{7,64}$/i.test(value);
}

/** A web link the host may open for the webview: http or https only (no `file:`, `command:` or `vscode:`). */
export function isWebLink(url: string): boolean {
  return /^https?:\/\/[^\s]+$/i.test(url);
}

/**
 * A repository-relative path that cannot leave the repository: not absolute, no drive letter, no `..` or
 * empty segment. The webview supplies these, and the host never trusts them to be well-formed.
 */
export function isSafeRelativePath(path: string): boolean {
  if (path.length === 0 || path.startsWith("/") || path.startsWith("\\") || /^[A-Za-z]:/.test(path)) {
    return false;
  }
  return path.split(/[\\/]/).every((segment) => segment !== ".." && segment !== "");
}
