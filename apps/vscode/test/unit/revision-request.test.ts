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

describe("isFilterActive and smart mode", () => {
  it("does not count the field's text as a filter while the field is in smart mode", () => {
    expect(isFilterActive({ ...DEFAULT_REVISION_FILTER, text: "retry" })).toBe(true);
    expect(isFilterActive({ ...DEFAULT_REVISION_FILTER, text: "retry", smart: true })).toBe(false);
  });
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

  it("reads the field's text literally and without regard to case by default, so a bracket cannot break the filter", () => {
    const filter = toRevisionFilter(request({ text: "fix(core)" }));
    expect(filter).toMatchObject({ messagePattern: "fix\\(core\\)", extendedRegexp: true, ignoreCase: true });
  });

  it("applies Match case, Whole word and Regex to whichever field the filter is on", () => {
    // Match case turns the case-insensitive flag off
    expect(toRevisionFilter(request({ text: "ana", matchCase: true })).ignoreCase).toBe(false);
    // Whole word wraps the pattern, and it lands on the author when the filter is "by author"
    const byAuthor = toRevisionFilter(request({ text: "ana", textKind: "author", wholeWord: true }));
    expect(byAuthor.author).toBe("(^|[^[:alnum:]_])(ana)([^[:alnum:]_]|$)");
    expect(byAuthor.messagePattern).toBeUndefined();
    // Regex hands the text to git as typed
    expect(toRevisionFilter(request({ text: "^fix|^feat", regex: true })).messagePattern).toBe("^fix|^feat");
  });

  it("adds no pattern and no flags for an empty field", () => {
    const filter = toRevisionFilter(request({ text: "   ", matchCase: true, wholeWord: true, regex: true }));
    expect(filter).toEqual(toRevisionFilter(request()));
  });

  it("leaves the grid unfiltered while the field is in smart mode: ranked hits are listed above it instead", () => {
    expect(toRevisionFilter(request({ text: "retry", smart: true }))).toEqual(toRevisionFilter(request()));
  });

  it("only treats a toggle as on when it is the boolean true (the request comes from an untrusted webview)", () => {
    const hostile = request({ text: "fix", matchCase: "yes" as unknown as boolean, smart: 1 as unknown as boolean });
    // Neither a string nor a number counts: the text still filters, and the search stays case-insensitive
    expect(toRevisionFilter(hostile)).toMatchObject({ messagePattern: "fix", ignoreCase: true });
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
