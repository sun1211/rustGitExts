// V3-04 acceptance: each filter produces the same `RevisionFilter` as the desktop's `toRevisionFilter` for the
// same inputs (apps/desktop/src/renderer/browse/browse-window.tsx), and unsafe input never reaches git.
import { describe, expect, it } from "vitest";
import {
  InvalidFilterError,
  historyLimit,
  parseBranchFilter,
  toLocateFilter,
  toRevisionFilter,
} from "../../src/host/services/revision-request.js";
import {
  DEFAULT_REVISION_FILTER,
  isFilterActive,
  type RevisionRequest,
} from "../../src/shared/service-contract.js";

const request = (patch: Partial<RevisionRequest> = {}): RevisionRequest => ({
  ...DEFAULT_REVISION_FILTER,
  maxCount: 1000,
  ...patch,
});

describe("toRevisionFilter (desktop table)", () => {
  it.each([
    [
      "the defaults: every branch",
      {},
      { allBranches: true, firstParentOnly: false, maxCount: 1000, previewBodies: true },
    ],
    ["current branch only", { scope: "current" }, { allBranches: false }],
    [
      "filtered branches",
      { scope: "filtered", branchFilter: " main  feature/x " },
      { allBranches: false, revisions: ["main", "feature/x"] },
    ],
    ["reflog wins over the scope", { reflog: true }, { allBranches: false, revisions: ["--walk-reflogs"] }],
    ["first parent", { firstParentOnly: true }, { firstParentOnly: true }],
    ["path filter", { pathFilter: " src/app.ts " }, { paths: ["src/app.ts"] }],
    ["message text", { text: "fix" }, { messagePattern: "fix" }],
    ["author text", { text: "Kim", textKind: "author" }, { author: "Kim" }],
    ["committer text", { text: "Kim", textKind: "committer" }, { committer: "Kim" }],
    ["diff text", { text: "logout", textKind: "diff" }, { diffContainsPattern: "logout" }],
    [
      "advanced author wins over the text",
      { text: "x", textKind: "author", advanced: { author: "Silva" } },
      { author: "Silva" },
    ],
    ["hide merges", { advanced: { hideMerges: true } }, { showMerges: false }],
    ["limit caps the page", { advanced: { limit: 50 } }, { maxCount: 50 }],
  ] as const)("%s", (_name, patch, expected) => {
    expect(toRevisionFilter(request(patch as Partial<RevisionRequest>))).toMatchObject(expected);
  });

  it("turns dates into the start of that day", () => {
    const filter = toRevisionFilter(request({ advanced: { since: "2026-01-04", until: "2026-02-01" } }));
    expect(filter.since?.getDate()).toBe(4);
    expect(filter.until?.getMonth()).toBe(1);
  });

  it("refuses an option-like branch, a path outside the repository and a malformed date", () => {
    expect(() => parseBranchFilter("main --output=/tmp/x")).toThrow(InvalidFilterError);
    expect(() => toRevisionFilter(request({ pathFilter: "../x" }))).toThrow(InvalidFilterError);
    expect(() => toRevisionFilter(request({ pathFilter: "/etc/passwd" }))).toThrow(InvalidFilterError);
    expect(() => toRevisionFilter(request({ advanced: { since: "monday" } }))).toThrow(/date like/);
  });

  it("names HEAD for rev-list when the history has no starting revision", () => {
    expect(toLocateFilter(request({ scope: "current" })).revisions).toEqual(["HEAD"]);
    expect(toLocateFilter(request()).revisions).toBeUndefined();
    expect(toLocateFilter(request({ scope: "filtered", branchFilter: "dev" })).revisions).toEqual(["dev"]);
  });

  it("knows the history limit and when a filter is active", () => {
    expect(historyLimit(request({ advanced: { limit: 7 } }))).toBe(7);
    expect(historyLimit(request())).toBeUndefined();
    expect(isFilterActive(DEFAULT_REVISION_FILTER)).toBe(false);
    expect(isFilterActive({ ...DEFAULT_REVISION_FILTER, scope: "current" })).toBe(true);
    expect(isFilterActive({ ...DEFAULT_REVISION_FILTER, advanced: { author: "x" } })).toBe(true);
  });
});
