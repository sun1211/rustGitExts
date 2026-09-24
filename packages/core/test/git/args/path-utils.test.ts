import { describe, expect, it } from "vitest";
import {
  canBeGitUrl,
  ensureTrailingPathSeparator,
  getFileName,
  isValidPathChar,
  removeTrailingPathSeparator,
  toCygwinPath,
  toNativePath,
  toPosixPath,
  toWslPath,
} from "../../../src/git/args/path-utils.js";

describe("toPosixPath / toNativePath", () => {
  it("converts backslashes to forward slashes and back", () => {
    expect(toPosixPath("a\\b\\c")).toBe("a/b/c");
    expect(toNativePath("a/b/c", "\\")).toBe("a\\b\\c");
  });
});

describe("toWslPath / toCygwinPath", () => {
  it("converts a Windows drive path to a WSL mount path", () => {
    expect(toWslPath("C:\\Users\\me")).toBe("/mnt/c/Users/me");
  });
  it("converts a Windows drive path to a Cygwin path", () => {
    expect(toCygwinPath("D:\\repo")).toBe("/cygdrive/d/repo");
  });
  it("leaves a non-drive path unchanged (other than separator normalization)", () => {
    expect(toWslPath("/already/posix")).toBe("/already/posix");
  });
});

describe("removeTrailingPathSeparator / ensureTrailingPathSeparator", () => {
  it("removes exactly one trailing separator", () => {
    expect(removeTrailingPathSeparator("/a/b/")).toBe("/a/b");
    expect(removeTrailingPathSeparator("/a/b")).toBe("/a/b");
  });
  it("adds a separator only when missing", () => {
    expect(ensureTrailingPathSeparator("/a/b")).toBe("/a/b/");
    expect(ensureTrailingPathSeparator("/a/b/")).toBe("/a/b/");
  });
});

describe("isValidPathChar", () => {
  it("rejects control chars and the forbidden punctuation", () => {
    expect(isValidPathChar("\u0001")).toBe(false);
    expect(isValidPathChar("^")).toBe(false);
    expect(isValidPathChar(":")).toBe(false);
    expect(isValidPathChar('"')).toBe(false);
  });
  it("accepts ordinary letters and punctuation", () => {
    expect(isValidPathChar("a")).toBe(true);
    expect(isValidPathChar("-")).toBe(true);
  });
});

describe("getFileName", () => {
  it("returns the last path segment for either separator", () => {
    expect(getFileName("a/b/c.txt")).toBe("c.txt");
    expect(getFileName("a\\b\\c.txt")).toBe("c.txt");
    expect(getFileName("c.txt")).toBe("c.txt");
  });
});

describe("canBeGitUrl", () => {
  it("accepts an https URL and an ssh-style URL", () => {
    expect(canBeGitUrl("https://example.com/repo.git")).toBe(true);
    expect(canBeGitUrl("ssh://git@example.com/repo.git")).toBe(true);
  });
  it("accepts a bare path ending in .git", () => {
    expect(canBeGitUrl("/home/me/repo.git")).toBe(true);
  });
  it("rejects blank input", () => {
    expect(canBeGitUrl("")).toBe(false);
    expect(canBeGitUrl(undefined)).toBe(false);
  });
});
