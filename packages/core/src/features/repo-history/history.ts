/**
 * Recent/favorite repositories (architect §4.3 `features/repo-history`). Original:
 * `UserRepositoryHistory/*`, `RepositoryXmlSerialiser`. Pure data + functions here; persistence
 * through `KeyValueStore` is the caller's job (a service), per convention §5.1 ("features never
 * call interfaces"). The original's XML import is future work.
 */

export interface RepoHistoryEntry {
  readonly path: string;
  readonly isFavorite: boolean;
  readonly lastOpenedAt: number;
  /** A user-defined dashboard group ("Work", "OSS"…); absent = ungrouped. */
  readonly category?: string;
}

export function decodeRepoHistory(json: string | undefined): readonly RepoHistoryEntry[] {
  if (json === undefined) {
    return [];
  }
  try {
    const parsed: unknown = JSON.parse(json);
    if (!Array.isArray(parsed)) {
      return [];
    }
    return parsed.filter(isRepoHistoryEntry);
  } catch {
    // Malformed storage (a hand-edited file, a future format) — start fresh rather than crash.
    return [];
  }
}

function isRepoHistoryEntry(value: unknown): value is RepoHistoryEntry {
  if (typeof value !== "object" || value === null) {
    return false;
  }
  const candidate = value as Record<string, unknown>;
  const hasValidCategory = candidate["category"] === undefined || typeof candidate["category"] === "string";
  return typeof candidate["path"] === "string" && typeof candidate["isFavorite"] === "boolean" && typeof candidate["lastOpenedAt"] === "number" && hasValidCategory;
}

export function encodeRepoHistory(entries: readonly RepoHistoryEntry[]): string {
  return JSON.stringify(entries);
}

/** Adds `path` to the front (most recent), or moves it there and refreshes its timestamp if already present. */
export function recordRepoOpened(entries: readonly RepoHistoryEntry[], path: string, now: number): readonly RepoHistoryEntry[] {
  const existing = entries.find((e) => e.path === path);
  const entry: RepoHistoryEntry = { path, isFavorite: existing?.isFavorite ?? false, lastOpenedAt: now };
  return [entry, ...entries.filter((e) => e.path !== path)];
}

export function removeRepoFromHistory(entries: readonly RepoHistoryEntry[], path: string): readonly RepoHistoryEntry[] {
  return entries.filter((e) => e.path !== path);
}

/** Copy of `entry` with no category (the field must be absent, not `undefined`, under exactOptionalPropertyTypes). */
function withoutCategory(entry: RepoHistoryEntry): RepoHistoryEntry {
  return { path: entry.path, isFavorite: entry.isFavorite, lastOpenedAt: entry.lastOpenedAt };
}

/** Puts `path` in `category` (or, with `undefined`, back to ungrouped). */
export function setRepoCategory(entries: readonly RepoHistoryEntry[], path: string, category: string | undefined): readonly RepoHistoryEntry[] {
  return entries.map((entry) => {
    if (entry.path !== path) {
      return entry;
    }
    const rest = withoutCategory(entry);
    return category === undefined || category.length === 0 ? rest : { ...rest, category };
  });
}

/** Renames a category; entries in it move to `to`. Renaming to an empty name ungroups them. */
export function renameRepoCategory(entries: readonly RepoHistoryEntry[], from: string, to: string): readonly RepoHistoryEntry[] {
  return entries.map((entry) => {
    if (entry.category !== from) {
      return entry;
    }
    const rest = withoutCategory(entry);
    return to.length === 0 ? rest : { ...rest, category: to };
  });
}

export function setRepoFavorite(entries: readonly RepoHistoryEntry[], path: string, isFavorite: boolean): readonly RepoHistoryEntry[] {
  return entries.map((e) => (e.path === path ? { ...e, isFavorite } : e));
}

/** Favorites first (most recently opened first within each group), then recents, capped at `limit`. */
export function getRecentRepos(entries: readonly RepoHistoryEntry[], limit: number): readonly RepoHistoryEntry[] {
  const sorted = [...entries].sort((a, b) => {
    if (a.isFavorite !== b.isFavorite) {
      return a.isFavorite ? -1 : 1;
    }
    return b.lastOpenedAt - a.lastOpenedAt;
  });
  return sorted.slice(0, limit);
}
