import { describe, expect, it } from "vitest";
import {
  decodeRepoHistory,
  encodeRepoHistory,
  getRecentRepos,
  recordRepoOpened,
  removeRepoFromHistory,
  setRepoFavorite,
} from "../../../src/features/repo-history/history.js";

describe("recordRepoOpened", () => {
  it("adds a new repo to the front", () => {
    const entries = recordRepoOpened([], "/repo-a", 100);
    expect(entries).toEqual([{ path: "/repo-a", isFavorite: false, lastOpenedAt: 100 }]);
  });

  it("moves an existing repo to the front and refreshes its timestamp, keeping favorite status", () => {
    const initial = [
      { path: "/repo-a", isFavorite: true, lastOpenedAt: 1 },
      { path: "/repo-b", isFavorite: false, lastOpenedAt: 2 },
    ];
    const entries = recordRepoOpened(initial, "/repo-a", 200);
    expect(entries[0]).toEqual({ path: "/repo-a", isFavorite: true, lastOpenedAt: 200 });
    expect(entries).toHaveLength(2);
  });
});

describe("setRepoFavorite / removeRepoFromHistory", () => {
  it("toggles favorite without affecting other entries", () => {
    const entries = [{ path: "/a", isFavorite: false, lastOpenedAt: 1 }];
    expect(setRepoFavorite(entries, "/a", true)[0]?.isFavorite).toBe(true);
  });
  it("removes by path", () => {
    const entries = [{ path: "/a", isFavorite: false, lastOpenedAt: 1 }];
    expect(removeRepoFromHistory(entries, "/a")).toEqual([]);
  });
});

describe("getRecentRepos", () => {
  it("sorts favorites first, then by most recently opened, and caps at limit", () => {
    const entries = [
      { path: "/old-fav", isFavorite: true, lastOpenedAt: 1 },
      { path: "/newest", isFavorite: false, lastOpenedAt: 300 },
      { path: "/new-fav", isFavorite: true, lastOpenedAt: 200 },
    ];
    expect(getRecentRepos(entries, 2).map((e) => e.path)).toEqual(["/new-fav", "/old-fav"]);
  });
});

describe("decodeRepoHistory / encodeRepoHistory", () => {
  it("round-trips", () => {
    const entries = [{ path: "/a", isFavorite: true, lastOpenedAt: 5 }];
    expect(decodeRepoHistory(encodeRepoHistory(entries))).toEqual(entries);
  });
  it("returns an empty list for undefined or malformed JSON", () => {
    expect(decodeRepoHistory(undefined)).toEqual([]);
    expect(decodeRepoHistory("not json")).toEqual([]);
    expect(decodeRepoHistory("[1,2,3]")).toEqual([]);
  });
});

describe("repo categories", () => {
  it("sets, renames and clears a category without touching other fields", async () => {
    const { setRepoCategory, renameRepoCategory } = await import("../../../src/features/repo-history/history.js");
    const base = [
      { path: "/a", isFavorite: true, lastOpenedAt: 1 },
      { path: "/b", isFavorite: false, lastOpenedAt: 2 },
    ];
    const withCategory = setRepoCategory(base, "/a", "Work");
    expect(withCategory[0]).toEqual({ path: "/a", isFavorite: true, lastOpenedAt: 1, category: "Work" });
    expect(renameRepoCategory(withCategory, "Work", "Job")[0]?.category).toBe("Job");
    expect(renameRepoCategory(withCategory, "Work", "")[0]).toEqual(base[0]);
    expect(setRepoCategory(withCategory, "/a", undefined)[0]).toEqual(base[0]);
  });
});
