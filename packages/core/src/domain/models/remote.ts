/** A configured git remote (Original: `Remote` model backing `git remote -v`). */
export interface Remote {
  readonly name: string;
  readonly fetchUrl: string;
  /** `undefined` when the remote has no distinct push URL (fetch URL is used for both). */
  readonly pushUrl: string | undefined;
}

/** How many commits the current branch is ahead/behind its upstream (Original: `AheadBehind`). */
export interface AheadBehind {
  readonly ahead: number;
  readonly behind: number;
}
