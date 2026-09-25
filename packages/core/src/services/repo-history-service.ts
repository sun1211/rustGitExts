/** Recent/favorite repositories, persisted through `KeyValueStore` (architect §4.6, `features/repo-history`). */
import type { Clock, KeyValueStore } from "../interfaces/platform.js";
import {
  decodeRepoHistory,
  encodeRepoHistory,
  getRecentRepos,
  recordRepoOpened,
  removeRepoFromHistory,
  setRepoCategory,
  renameRepoCategory,
  setRepoFavorite,
  type RepoHistoryEntry,
} from "../features/repo-history/index.js";

const STORAGE_KEY = "gitext.repoHistory";

export class RepoHistoryService {
  private readonly store: KeyValueStore;
  private readonly clock: Clock;
  private entries: readonly RepoHistoryEntry[];

  constructor(store: KeyValueStore, clock: Clock) {
    this.store = store;
    this.clock = clock;
    this.entries = decodeRepoHistory(store.get(STORAGE_KEY));
  }

  private persist(): void {
    this.store.set(STORAGE_KEY, encodeRepoHistory(this.entries));
  }

  recordOpened(path: string): void {
    this.entries = recordRepoOpened(this.entries, path, this.clock.now());
    this.persist();
  }

  remove(path: string): void {
    this.entries = removeRepoFromHistory(this.entries, path);
    this.persist();
  }

  setFavorite(path: string, isFavorite: boolean): void {
    this.entries = setRepoFavorite(this.entries, path, isFavorite);
    this.persist();
  }

  setCategory(path: string, category: string | undefined): void {
    this.entries = setRepoCategory(this.entries, path, category);
    this.persist();
  }

  renameCategory(from: string, to: string): void {
    this.entries = renameRepoCategory(this.entries, from, to);
    this.persist();
  }

  /** Forgets the history entries for which `predicate` holds (a category, or "everything not pinned"). */
  removeWhere(predicate: (entry: RepoHistoryEntry) => boolean): void {
    this.entries = this.entries.filter((entry) => !predicate(entry));
    this.persist();
  }

  getAll(): readonly RepoHistoryEntry[] {
    return getRecentRepos(this.entries, Number.MAX_SAFE_INTEGER);
  }

  getRecent(limit = 20): readonly RepoHistoryEntry[] {
    return getRecentRepos(this.entries, limit);
  }
}
