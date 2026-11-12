/**
 * The folders git ignores (`dist/`, `build/`, `.next/`, `.venv/`), kept current for a working-tree watcher
 * (docs/plan/04-performance R2-07). A build writes thousands of files there, and each pause in it used to cost a status
 * of the whole tree for an answer that had not changed.
 *
 * The list comes from one `git ls-files --directory` (`load`), which only names folders that EXIST when it runs. So it is
 * read again, debounced:
 *
 * - when the ignore rules change (`rulesChanged`: `.gitignore`, `.git/info/exclude`), and
 * - when a batch of working-tree paths names a top-level folder that did not exist at the last read (`noteBatch`): a build
 *   that creates `dist/` or `target/` after the repository was opened. Each new top-level name asks for one read, once.
 *
 * Until the first read finishes nothing is skipped, exactly as before the list existed. A failed read keeps the last list.
 * Folders deeper than the top level (`packages/core/dist` created after open) are not detected this way: they are skipped
 * after the next rules change, as they always were.
 *
 * Pure of git and of the watcher: `load` and the directory listing are injected, so it is unit-testable.
 */
import { readdir } from "node:fs/promises";

/** After a trigger, the list is read again once this long has passed (a build keeps writing while it starts). */
export const IGNORED_FOLDERS_RELOAD_MS = 2000;

export interface IgnoredFoldersOptions {
  readonly workingDir: string;
  /** Reads the ignored folders from git. Give it the repository's background view so it never competes with the user's reads. */
  readonly load: () => Promise<readonly string[]>;
  /** Quiet period before a read after a trigger (default `IGNORED_FOLDERS_RELOAD_MS`). */
  readonly reloadDelayMs?: number;
  /** Names the entries of a directory (tests). Default: `fs.readdir`. */
  readonly listEntries?: (directory: string) => Promise<readonly string[]>;
}

/**
 * The names of the top-level folders a batch of working-tree paths (relative, `/` or `\`) lies inside. A path of one
 * segment (`README.md`, or the creation of `dist` itself) is not counted, since it could be a file; a deeper path proves its
 * first segment is a folder. `.git` is never a candidate.
 */
export function topLevelFolderNames(paths: readonly string[]): readonly string[] {
  const names = new Set<string>();
  for (const path of paths) {
    const segments = path.replace(/\\/g, "/").replace(/^\.\//, "").split("/");
    const first = segments[0];
    if (segments.length >= 2 && first !== undefined && first.length > 0 && first !== ".git") {
      names.add(first);
    }
  }
  return [...names];
}

export class IgnoredFolders {
  private readonly options: IgnoredFoldersOptions;
  private folders: readonly string[] = [];
  /** The top-level names that existed at the last read; `undefined` until the first one has finished. */
  private known: Set<string> | undefined;
  /** New-looking names that arrived before the first read finished: compared with its listing once it has. */
  private readonly early = new Set<string>();
  private timer: ReturnType<typeof setTimeout> | undefined;
  private isLoading = false;
  private loadAgain = false;
  private stopped = false;

  constructor(options: IgnoredFoldersOptions) {
    this.options = options;
  }

  /** The current list, for the watcher's `ignorePaths`. A new list takes effect on the next event. */
  get paths(): readonly string[] {
    return this.folders;
  }

  /** The first read (nothing is skipped until it has finished). */
  start(): void {
    void this.read();
  }

  /** The ignore rules may have changed: read again after the quiet period. */
  rulesChanged(): void {
    this.schedule();
  }

  /** A batch of working-tree paths arrived: read again when it names a top-level folder that did not exist before. */
  noteBatch(paths: readonly string[]): void {
    let isNewFolder = false;
    for (const name of topLevelFolderNames(paths)) {
      if (this.known === undefined) {
        this.early.add(name);
      } else if (!this.known.has(name)) {
        // Known from now on, so a long build asks for one read, not one per event
        this.known.add(name);
        isNewFolder = true;
      }
    }
    if (isNewFolder) {
      this.schedule();
    }
  }

  stop(): void {
    this.stopped = true;
    clearTimeout(this.timer);
  }

  private schedule(): void {
    if (this.stopped) {
      return;
    }
    clearTimeout(this.timer);
    this.timer = setTimeout(() => void this.read(), this.options.reloadDelayMs ?? IGNORED_FOLDERS_RELOAD_MS);
  }

  /** One read at a time: a trigger that arrives while git runs reads again afterwards, so the last answer is the newest. */
  private async read(): Promise<void> {
    if (this.isLoading) {
      this.loadAgain = true;
      return;
    }
    this.isLoading = true;
    try {
      await this.readOnce();
    } finally {
      this.isLoading = false;
      if (this.loadAgain && !this.stopped) {
        this.loadAgain = false;
        void this.read();
      }
    }
  }

  private async readOnce(): Promise<void> {
    // The listing goes first: a folder created while git runs is then not in it, so its events ask for another read
    // instead of being taken for old
    const names = await this.listTopLevel();
    let folders: readonly string[];
    try {
      folders = await this.options.load();
    } catch {
      // The list is an optimization: without it nothing is skipped, exactly as before. A failed re-read keeps the last list
      return;
    }
    if (this.stopped) {
      return;
    }
    this.folders = folders;
    this.known = new Set(names);
    // What arrived before this first read finished: anything the listing did not have is new
    const unseen = [...this.early].filter((name) => !this.known?.has(name));
    this.early.clear();
    if (unseen.length > 0) {
      for (const name of unseen) {
        this.known.add(name);
      }
      this.schedule();
    }
  }

  private async listTopLevel(): Promise<readonly string[]> {
    try {
      return await (this.options.listEntries ?? ((directory) => readdir(directory)))(this.options.workingDir);
    } catch {
      // Cannot list the folder: every name then counts as new once, which costs one extra read per name, never a missed one
      return [];
    }
  }
}
