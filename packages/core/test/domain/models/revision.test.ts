import { describe, expect, it } from "vitest";
import { parseObjectId, WORK_TREE_ID } from "../../../src/domain/primitives.js";
import {
  getAuthorDate,
  getFirstParentId,
  getRevisionBody,
  hasParent,
  isArtificialRevision,
  isFullSha1Hash,
  isStashRevision,
  type GitRevision,
} from "../../../src/domain/models/revision.js";

function makeRevision(overrides: Partial<GitRevision> = {}): GitRevision {
  return {
    objectId: parseObjectId("a".repeat(40)),
    refs: [],
    parentIds: undefined,
    treeId: undefined,
    author: undefined,
    authorEmail: undefined,
    authorUnixTime: 0,
    committer: undefined,
    committerEmail: undefined,
    commitUnixTime: 0,
    subject: "",
    body: undefined,
    hasMultiLineMessage: false,
    notes: undefined,
    isAutostash: false,
    reflogSelector: undefined,
    ...overrides,
  };
}

describe("isFullSha1Hash", () => {
  it("accepts a 40-char lowercase hex string", () => {
    expect(isFullSha1Hash("a".repeat(40))).toBe(true);
  });
  it("rejects uppercase or wrong-length strings", () => {
    expect(isFullSha1Hash("A".repeat(40))).toBe(false);
    expect(isFullSha1Hash("a".repeat(39))).toBe(false);
  });
});

describe("isArtificialRevision", () => {
  it("is true for the WorkTree row", () => {
    expect(isArtificialRevision(makeRevision({ objectId: WORK_TREE_ID }))).toBe(true);
  });
  it("is false for a real commit", () => {
    expect(isArtificialRevision(makeRevision())).toBe(false);
  });
});

describe("isStashRevision", () => {
  it("is true when reflogSelector is set", () => {
    expect(isStashRevision(makeRevision({ reflogSelector: "stash@{0}" }))).toBe(true);
  });
  it("is false otherwise", () => {
    expect(isStashRevision(makeRevision())).toBe(false);
  });
});

describe("hasParent / getFirstParentId", () => {
  it("is false/undefined when parents are not loaded", () => {
    const rev = makeRevision();
    expect(hasParent(rev)).toBe(false);
    expect(getFirstParentId(rev)).toBeUndefined();
  });
  it("is true/set when parents exist", () => {
    const parent = parseObjectId("b".repeat(40));
    const rev = makeRevision({ parentIds: [parent] });
    expect(hasParent(rev)).toBe(true);
    expect(getFirstParentId(rev)).toBe(parent);
  });
});

describe("getRevisionBody", () => {
  it("returns the stored body when present", () => {
    expect(getRevisionBody(makeRevision({ body: "explicit body" }))).toBe("explicit body");
  });
  it("falls back to the subject for a single-line message", () => {
    expect(getRevisionBody(makeRevision({ subject: "fix: bug", hasMultiLineMessage: false }))).toBe("fix: bug");
  });
  it("is undefined for a multi-line message whose body wasn't loaded", () => {
    expect(getRevisionBody(makeRevision({ subject: "fix: bug", hasMultiLineMessage: true }))).toBeUndefined();
  });
});

describe("getAuthorDate", () => {
  it("is undefined when unixTime is 0 (unset)", () => {
    expect(getAuthorDate(makeRevision({ authorUnixTime: 0 }))).toBeUndefined();
  });
  it("converts unix seconds to a Date", () => {
    const date = getAuthorDate(makeRevision({ authorUnixTime: 1700000000 }));
    expect(date?.getTime()).toBe(1700000000 * 1000);
  });
});
