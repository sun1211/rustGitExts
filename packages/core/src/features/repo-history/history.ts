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
  return typeof candidate["path"] === "string" && typeof candidate["isFavorite"] === "boolean" && typeof candidate["lastOpenedAt"] === "number";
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
