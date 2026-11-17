import { describe, expect, it } from "vitest";
import { DEFAULT_TEXT_MATCH, buildTextPattern, escapeForExtendedRegex, isDefaultTextMatch } from "../../../src/features/revision-filter/text-pattern.js";

describe("escapeForExtendedRegex", () => {
  it("escapes every character an extended regex gives a meaning to", () => {
    expect(escapeForExtendedRegex("a.b*c+d?e")).toBe("a\\.b\\*c\\+d\\?e");
    expect(escapeForExtendedRegex("(x|y)[z]{1}^$\\")).toBe("\\(x\\|y\\)\\[z\\]\\{1\\}\\^\\$\\\\");
  });

  it("leaves letters, digits, spaces and non-ASCII text alone", () => {
    expect(escapeForExtendedRegex("fix #42 über-café")).toBe("fix #42 über-café");
  });
});

describe("buildTextPattern", () => {
  // The pattern is what git receives, so these assert its exact text; behavior against a real git is in the node package's integration test
  it("gives an empty pattern for empty text, whatever the toggles say", () => {
    expect(buildTextPattern("", { matchCase: true, wholeWord: true, regex: true })).toBe("");
  });

  it("takes the text literally by default, so typing a bracket or a dot cannot break the filter", () => {
    expect(buildTextPattern("fix(core): a.b", DEFAULT_TEXT_MATCH)).toBe("fix\\(core\\): a\\.b");
  });

  it("hands a regex to git exactly as typed", () => {
    expect(buildTextPattern("^fix|^feat", { ...DEFAULT_TEXT_MATCH, regex: true })).toBe("^fix|^feat");
  });

  it("wraps literal text in word boundaries made of POSIX classes only", () => {
    expect(buildTextPattern("fix", { ...DEFAULT_TEXT_MATCH, wholeWord: true })).toBe("(^|[^[:alnum:]_])(fix)([^[:alnum:]_]|$)");
  });

  it("keeps an alternation inside the boundaries instead of splitting them", () => {
    const pattern = buildTextPattern("fix|feat", { ...DEFAULT_TEXT_MATCH, regex: true, wholeWord: true });
    expect(pattern).toBe("(^|[^[:alnum:]_])(fix|feat)([^[:alnum:]_]|$)");
  });

  it("does not use the escapes that macOS and Windows git disagree on", () => {
    const pattern = buildTextPattern("fix", { matchCase: false, wholeWord: true, regex: false });
    // A backslash followed by b, B, w, W, < or >: the GNU/PCRE escapes that are not portable
    expect(pattern).not.toMatch(/\\[bBwW<>]/);
  });
});

describe("isDefaultTextMatch", () => {
  it("is true only when no toggle is on", () => {
    expect(isDefaultTextMatch(DEFAULT_TEXT_MATCH)).toBe(true);
    expect(isDefaultTextMatch({ ...DEFAULT_TEXT_MATCH, matchCase: true })).toBe(false);
    expect(isDefaultTextMatch({ ...DEFAULT_TEXT_MATCH, wholeWord: true })).toBe(false);
    expect(isDefaultTextMatch({ ...DEFAULT_TEXT_MATCH, regex: true })).toBe(false);
  });
});
