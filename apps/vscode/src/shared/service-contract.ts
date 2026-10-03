/**
 * The typed contract between the Browse webview and the extension host (plan 03 §5.2, V1-05).
 * The host serves `VsCodeServices` through `serveServices` and the webview calls it through
 * `createRemoteServices<VsCodeServices>`; both sides import only this file, so a method renamed
 * on one side fails the typecheck of the other.
 *
 * Everything here is plain JSON: view models are built by the host from core's domain objects,
 * so the webview never needs `@gitext/core` and never holds git state (principle G3).
 */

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

/** One revision's lane layout; same fields as core's `GraphRow` minus the object id. */
export interface GraphRowModel {
  readonly lane: number;
  readonly parentLanes: readonly number[];
  readonly laneCount: number;
  readonly isBranchTip: boolean;
  readonly passThroughLanes: readonly number[];
  readonly nodeColor: number;
  readonly parentColors: readonly number[];
  readonly passThroughColors: readonly number[];
  readonly joinLanes: readonly number[];
  readonly joinColors: readonly number[];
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
  readonly parentCount: number;
  readonly graph: GraphRowModel;
}

export interface RevisionRequest {
  /** Free text matched against message, author and hash (the toolbar filter field). */
  readonly text: string;
  readonly allBranches: boolean;
  readonly firstParentOnly: boolean;
  readonly hideMerges: boolean;
  /** Rows wanted; the host reads this many from the top of history. */
  readonly maxCount: number;
}

export interface RevisionPageModel {
  readonly rows: readonly GridRowModel[];
  /** `true` when git returned exactly `maxCount` rows, so more history probably exists. */
  readonly hasMore: boolean;
  /** Highest lane count over `rows`: sizes the graph column. */
  readonly maxLanes: number;
  readonly headId: string | undefined;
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
  readonly committerUnixTime: number;
  readonly parents: readonly CommitParentModel[];
  readonly subject: string;
  /** Message after the subject line, trimmed; empty for one-line messages. */
  readonly body: string;
  /** Branches and tags that contain the commit ("Contained in"). */
  readonly containedIn: readonly GridRefModel[];
  readonly files: ChangedFilesModel;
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
  | { readonly kind: "commit"; readonly commitId: string; readonly file: ChangedFileModel }
  | { readonly kind: "worktree"; readonly file: ChangedFileModel };

/** What the webview may ask the host to do. Mutating work goes through `runCommand` (principle G4). */
export interface VsCodeServices {
  getState(): Promise<BrowseStateModel>;
  getRevisions(request: RevisionRequest): Promise<RevisionPageModel>;
  getCommit(id: string): Promise<CommitDetailModel>;
  getWorkingChanges(): Promise<ChangedFilesModel>;
  getBranches(): Promise<readonly BranchOptionModel[]>;
  selectRepository(path: string): Promise<void>;
  /** Opens VS Code's own diff (or the file) for a changed file: this pane never renders a diff itself. */
  openFile(target: FileTarget): Promise<void>;
  /** Runs a `gitext.*` command with optional arguments; any other id is refused. */
  runCommand(commandId: string, ...args: readonly unknown[]): Promise<void>;
}

/** Events the host pushes to every open webview. */
export const HOST_EVENTS = {
  /** Payload: `BrowseStateModel`. */
  stateChanged: "stateChanged",
  /** Payload: `RepoChangedPayload`. History or the working tree changed: refetch what is on screen. */
  repoChanged: "repoChanged",
} as const;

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
