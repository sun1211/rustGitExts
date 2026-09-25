/**
 * Everything a menu needs to know to decide what is enabled, checked, hidden or listed: a small,
 * serializable snapshot of the app state. The renderer derives it and publishes it to the main
 * process (native macOS menu); the Windows/Linux menu strip derives it locally. Pure.
 */
import type { PlatformName } from "../../domain/platform.js";
import type { RepoState } from "../../domain/models/repo-state.js";

export type BranchesMode = "all" | "current" | "filtered";
export type InfoPosition = "below" | "left" | "right";

export interface MenuRecentEntry {
  readonly path: string;
  /** Display label, e.g. `my-repo  —  /Users/me/code`. */
  readonly label: string;
}

export interface MenuContext {
  readonly platform: PlatformName;
  readonly hasRepo: boolean;
  /** `undefined` while no repository is open. */
  readonly repoStateKind: RepoState["kind"] | undefined;
  readonly hasConflicts: boolean;
  readonly isDetached: boolean;
  readonly selectedCount: number;
  readonly hasFileSelected: boolean;
  readonly filterBranches: BranchesMode;
  readonly showReflog: boolean;
  readonly firstParentOnly: boolean;
  readonly showLeftPanel: boolean;
  readonly showLowerPane: boolean;
  readonly infoPosition: InfoPosition;
  readonly columns: { readonly graph: boolean; readonly author: boolean; readonly date: boolean; readonly id: boolean; readonly avatar: boolean };
  readonly recent: readonly MenuRecentEntry[];
  readonly favorites: readonly MenuRecentEntry[];
  readonly canCheckForUpdates: boolean;
  /** Development build: shows the Reload / Developer Tools items. */
  readonly isDev: boolean;
  readonly isFullScreen: boolean;
}

/** The context of a freshly started app with no repository open. */
export function emptyMenuContext(platform: PlatformName): MenuContext {
  return {
    platform,
    hasRepo: false,
    repoStateKind: undefined,
    hasConflicts: false,
    isDetached: false,
    selectedCount: 0,
    hasFileSelected: false,
    filterBranches: "all",
    showReflog: false,
    firstParentOnly: false,
    showLeftPanel: true,
    showLowerPane: true,
    infoPosition: "below",
    columns: { graph: true, author: true, date: true, id: true, avatar: false },
    recent: [],
    favorites: [],
    canCheckForUpdates: false,
    isDev: false,
    isFullScreen: false,
  };
}

export interface RecentSource {
  readonly path: string;
  readonly isFavorite: boolean;
}

const MAX_RECENT = 15;

function lastSegment(path: string): string {
  const trimmed = path.replace(/[\\/]+$/, "");
  const index = Math.max(trimmed.lastIndexOf("/"), trimmed.lastIndexOf("\\"));
  return index < 0 ? trimmed : trimmed.slice(index + 1);
}

/** `my-repo  —  /Users/me/code`: the name first so a long list scans well. */
export function recentLabel(path: string): string {
  const name = lastSegment(path);
  const parent = path.slice(0, Math.max(0, path.length - name.length - 1));
  return `${name}  —  ${parent}`;
}

export function toMenuRecents(entries: readonly RecentSource[]): { readonly recent: readonly MenuRecentEntry[]; readonly favorites: readonly MenuRecentEntry[] } {
  const asEntry = (entry: RecentSource): MenuRecentEntry => ({ path: entry.path, label: recentLabel(entry.path) });
  return {
    recent: entries.slice(0, MAX_RECENT).map(asEntry),
    favorites: entries.filter((entry) => entry.isFavorite).map(asEntry),
  };
}

export interface MenuContextInput {
  readonly platform: PlatformName;
  readonly repoState: RepoState | undefined;
  readonly hasRepo: boolean;
  readonly isDetached: boolean;
  readonly selectedCount: number;
  readonly hasFileSelected: boolean;
  readonly filter: { readonly branches: BranchesMode; readonly showReflog: boolean; readonly firstParentOnly: boolean };
  readonly layout: {
    readonly showLeftPanel: boolean;
    readonly showSplitView: boolean;
    readonly commitInfoPosition: InfoPosition;
    readonly columns: { readonly graph: boolean; readonly author: boolean; readonly date: boolean; readonly id: boolean; readonly avatar: boolean };
  };
  readonly recents: readonly RecentSource[];
  readonly canCheckForUpdates: boolean;
  readonly isDev: boolean;
  readonly isFullScreen: boolean;
}

function stateHasConflicts(state: RepoState | undefined): boolean {
  if (state === undefined || state.kind === "clean" || state.kind === "bisecting") {
    return false;
  }
  return state.hasConflicts;
}

/** Builds the snapshot from the renderer's state. */
export function deriveMenuContext(input: MenuContextInput): MenuContext {
  const { recent, favorites } = toMenuRecents(input.recents);
  return {
    platform: input.platform,
    hasRepo: input.hasRepo,
    repoStateKind: input.hasRepo ? (input.repoState?.kind ?? "clean") : undefined,
    hasConflicts: stateHasConflicts(input.repoState),
    isDetached: input.isDetached,
    selectedCount: input.selectedCount,
    hasFileSelected: input.hasFileSelected,
    filterBranches: input.filter.branches,
    showReflog: input.filter.showReflog,
    firstParentOnly: input.filter.firstParentOnly,
    showLeftPanel: input.layout.showLeftPanel,
    showLowerPane: input.layout.showSplitView,
    infoPosition: input.layout.commitInfoPosition,
    columns: input.layout.columns,
    recent,
    favorites,
    canCheckForUpdates: input.canCheckForUpdates,
    isDev: input.isDev,
    isFullScreen: input.isFullScreen,
  };
}

/** Structural equality for change detection before publishing a snapshot. */
export function menuContextEquals(a: MenuContext, b: MenuContext): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}
