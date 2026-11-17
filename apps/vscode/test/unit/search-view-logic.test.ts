import { describe, expect, it } from "vitest";
import type { SearchResponseModel } from "../../src/shared/service-contract.js";
import { DEFAULT_REVISION_FILTER } from "../../src/shared/service-contract.js";
import {
  buildSmartSearchRequest,
  describeHistoryError,
  describeNotice,
  describeStatus,
  formatHitDate,
  getShortId,
  getSmartSearchScope,
  getSignalLabel,
  getSignalTitle,
  isSmartSearchActive,
  moveActiveIndex,
  splitHighlight,
} from "../../src/webview/browse/search/search-view-logic.js";

function response(overrides: Partial<SearchResponseModel> = {}): SearchResponseModel {
  return {
    hits: [],
    poolSize: 0,
    status: { indexedCommits: 0, windowLimit: 20_000, isWindowTruncated: false, semanticModelId: undefined, semanticCoverage: 0 },
    notices: [],
    ...overrides,
  };
}

describe("splitHighlight", () => {
  it("returns the whole text as one plain segment when nothing matched", () => {
    expect(splitHighlight("fix crash", [])).toEqual([{ text: "fix crash", isMatch: false }]);
  });

  it("cuts the text into plain and matched segments", () => {
    expect(splitHighlight("fix: Retry the fetch", [{ start: 5, end: 10 }])).toEqual([
      { text: "fix: ", isMatch: false },
      { text: "Retry", isMatch: true },
      { text: " the fetch", isMatch: false },
    ]);
  });

  it("merges overlapping, touching and unordered ranges instead of nesting highlights", () => {
    expect(splitHighlight("abcdef", [{ start: 3, end: 5 }, { start: 1, end: 4 }])).toEqual([
      { text: "a", isMatch: false },
      { text: "bcde", isMatch: true },
      { text: "f", isMatch: false },
    ]);
    expect(splitHighlight("abc", [{ start: -5, end: 2 }, { start: 2, end: 99 }, { start: 1, end: 1 }])).toEqual([{ text: "abc", isMatch: true }]);
  });

  it("clamps ranges that point outside the text (they come from the host)", () => {
    expect(splitHighlight("abc", [{ start: 50, end: 60 }])).toEqual([{ text: "abc", isMatch: false }]);
    expect(splitHighlight("", [{ start: 0, end: 3 }])).toEqual([]);
  });
});

describe("labels and formatting", () => {
  it("names each signal for the user and explains its part in a hit", () => {
    expect(getSignalLabel("lexical")).toBe("keyword");
    expect(getSignalTitle("lexical", { rank: 2, score: 4.321, contribution: 0.016129 })).toBe("keyword: rank 2, score 4.32, adds 0.0161");
    expect(getSignalTitle("semantic", { rank: 1, score: 0.5, contribution: 0.0164 })).toBe("semantic: rank 1, similarity 0.50, adds 0.0164");
    expect(getSignalTitle("exact", { rank: 1, score: 1, contribution: 0.0656 })).toBe("exact: rank 1, adds 0.0656");
    expect(getSignalTitle("exact", undefined)).toBe("exact");
  });

  it("shortens ids and formats dates", () => {
    expect(getShortId("0123456789abcdef")).toBe("01234567");
    expect(formatHitDate(Math.floor(new Date(2026, 0, 5, 12).getTime() / 1000))).toBe("2026-01-05");
    expect(formatHitDate(0)).toBe("");
  });
});

describe("describeStatus and describeNotice", () => {
  it("counts results and commits searched, and says how many more matched", () => {
    const hit = {} as never;
    expect(describeStatus(response({ hits: [hit], poolSize: 1, status: { ...response().status, indexedCommits: 12_345 } }))).toBe("1 result · 12,345 commits searched");
    expect(describeStatus(response({ hits: [hit, hit], poolSize: 9 }))).toContain("2 results (of 9)");
  });

  it("mentions semantic coverage only while it is partial", () => {
    expect(describeStatus(response({ status: { ...response().status, semanticModelId: "m", semanticCoverage: 0.42 } }))).toContain("semantic 42%");
    expect(describeStatus(response({ status: { ...response().status, semanticModelId: "m", semanticCoverage: 1 } }))).not.toContain("semantic");
  });

  it("has a sentence for every notice, naming the offending value for a bad date or path", () => {
    for (const kind of ["query-truncated", "terms-dropped", "exclusions-only", "invalid-date", "invalid-path", "semantic-unavailable", "window-truncated"] as const) {
      expect(describeNotice({ kind }).length).toBeGreaterThan(10);
    }
    expect(describeNotice({ kind: "invalid-date", detail: "since:soon" })).toContain("since:soon");
  });
});

describe("moveActiveIndex", () => {
  it("moves the active row and stays inside the list", () => {
    expect(moveActiveIndex(0, 1, 5)).toBe(1);
    expect(moveActiveIndex(4, 1, 5)).toBe(4);
    expect(moveActiveIndex(0, -1, 5)).toBe(0);
    expect(moveActiveIndex(0, 1, 0)).toBe(0);
  });
});

describe("isSmartSearchActive", () => {
  it("needs both the Smart toggle and some text to look for", () => {
    expect(isSmartSearchActive({ smart: true, text: "retry" })).toBe(true);
    expect(isSmartSearchActive({ smart: true, text: "   " })).toBe(false);
    expect(isSmartSearchActive({ smart: false, text: "retry" })).toBe(false);
  });
});

describe("getSmartSearchScope", () => {
  it("reads every branch only while the grid shows every branch, so a hit can always be revealed", () => {
    expect(getSmartSearchScope("all")).toBe("all-branches");
    expect(getSmartSearchScope("current")).toBe("current-branch");
    expect(getSmartSearchScope("filtered")).toBe("current-branch");
  });
});

describe("buildSmartSearchRequest", () => {
  it("carries the field's text and ranks by meaning too while no precision toggle is on", () => {
    expect(buildSmartSearchRequest({ ...DEFAULT_REVISION_FILTER, text: "retry author:ana", scope: "current" })).toEqual({
      query: "retry author:ana",
      scope: "current-branch",
      matchCase: false,
      wholeWord: false,
      semantic: true,
    });
  });

  it("turns meaning-based matches off while Match case or Whole word is on, so those toggles can exclude commits", () => {
    expect(buildSmartSearchRequest({ ...DEFAULT_REVISION_FILTER, text: "retry", matchCase: true })).toMatchObject({ matchCase: true, semantic: false });
    expect(buildSmartSearchRequest({ ...DEFAULT_REVISION_FILTER, text: "retry", wholeWord: true })).toMatchObject({ wholeWord: true, semantic: false });
  });
});

describe("describeHistoryError", () => {
  it("shows nothing when nothing failed", () => {
    expect(describeHistoryError(undefined, { regex: true, smart: false, text: "(x" })).toBeUndefined();
  });

  it("names the regular expression as the thing to check when Regex is on and text is typed, keeping git's line as detail", () => {
    expect(describeHistoryError("git log exited with code 128", { regex: true, smart: false, text: "(x" })).toBe(
      "That regular expression cannot be used. Check it, or turn Regex off. (git log exited with code 128)",
    );
  });

  it("leaves any other failure as it is: Regex off, Smart on (the text filters nothing), or nothing typed", () => {
    const message = "git log exited with code 128";
    expect(describeHistoryError(message, { regex: false, smart: false, text: "(x" })).toBe(message);
    expect(describeHistoryError(message, { regex: true, smart: true, text: "(x" })).toBe(message);
    expect(describeHistoryError(message, { regex: true, smart: false, text: "  " })).toBe(message);
  });
});
