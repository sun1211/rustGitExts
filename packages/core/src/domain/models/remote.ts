/** A configured git remote (Original: `Remote` model backing `git remote -v`). */
export interface Remote {
  readonly name: string;
  readonly fetchUrl: string;
  /** `undefined` when the remote has no distinct push URL (fetch URL is used for both). */
  readonly pushUrl: string | undefined;
  /** The color the user gave this remote's branch labels (`remote.<name>.color`, as `#rrggbb`); `undefined` uses the theme's remote color. */
  readonly color?: string | undefined;
}

/** How many commits the current branch is ahead/behind its upstream (Original: `AheadBehind`). */
export interface AheadBehind {
  readonly ahead: number;
  readonly behind: number;
}

/**
 * A local branch's upstream and how far it has diverged (`git for-each-ref` `%(upstream)` /
 * `%(upstream:track)`). Feeds the left-panel ahead/behind badges and the toolbar Push button.
 */
export interface BranchTracking {
  /** Short local branch name, e.g. `feature/x`. */
  readonly name: string;
  /** Short upstream name (`origin/main`), or `undefined` when the branch tracks nothing. */
  readonly upstream: string | undefined;
  readonly ahead: number;
  readonly behind: number;
  /** The configured upstream no longer exists on the remote. */
  readonly isUpstreamGone: boolean;
}
