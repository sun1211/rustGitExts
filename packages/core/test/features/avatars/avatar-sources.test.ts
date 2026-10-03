import { describe, expect, it } from "vitest";
import { getAvatarUrlCandidates, getGithubAvatarUrl, getGithubEmailAvatarUrl, getGravatarUrl, isGithubIdenticon } from "../../../src/features/avatars/avatar-sources.js";

describe("getGithubAvatarUrl", () => {
  it("resolves the current id+login noreply shape to the id-based avatar endpoint", () => {
    expect(getGithubAvatarUrl("12345+octocat@users.noreply.github.com")).toBe("https://avatars.githubusercontent.com/u/12345?v=4&s=64");
  });

  it("resolves the legacy login-only noreply shape to the login-based endpoint", () => {
    expect(getGithubAvatarUrl("octocat@users.noreply.github.com")).toBe("https://github.com/octocat.png?size=64");
  });

  it("is case-insensitive and honors a custom size", () => {
    expect(getGithubAvatarUrl("12345+Octocat@USERS.NOREPLY.GITHUB.COM", 32)).toBe("https://avatars.githubusercontent.com/u/12345?v=4&s=32");
  });

  it("returns undefined for a non-GitHub email", () => {
    expect(getGithubAvatarUrl("octocat@example.com")).toBeUndefined();
  });
});

describe("getGravatarUrl", () => {
  it("hashes the trimmed, lowercased email and requests a 404 instead of a generated fallback image", () => {
    expect(getGravatarUrl(" Test@Example.com ")).toBe("https://www.gravatar.com/avatar/55502f40dc8b7c769880b10874abc9d0?s=64&d=404");
  });
});

describe("getAvatarUrlCandidates", () => {
  it("lists GitHub before Gravatar for a GitHub noreply email", () => {
    expect(getAvatarUrlCandidates("12345+octocat@users.noreply.github.com")).toEqual(["https://avatars.githubusercontent.com/u/12345?v=4&s=64", getGravatarUrl("12345+octocat@users.noreply.github.com")]);
  });

  it("asks GitHub by email, then Gravatar, for a non-noreply email", () => {
    expect(getAvatarUrlCandidates("octocat@example.com")).toEqual([getGithubEmailAvatarUrl("octocat@example.com"), getGravatarUrl("octocat@example.com")]);
  });

  it("is empty with no email, so the caller renders initials", () => {
    expect(getAvatarUrlCandidates(undefined)).toEqual([]);
    expect(getAvatarUrlCandidates("")).toEqual([]);
    expect(getAvatarUrlCandidates("   ")).toEqual([]);
  });
});

describe("isGithubIdenticon", () => {
  const url = getGithubEmailAvatarUrl("a@b.c", 64);

  it("flags GitHub's unscaled 420px fallback for the email lookup", () => {
    expect(isGithubIdenticon(url, 420, 64)).toBe(true);
  });

  it("accepts a properly scaled picture and other hosts", () => {
    expect(isGithubIdenticon(url, 64, 64)).toBe(false);
    expect(isGithubIdenticon(getGravatarUrl("a@b.c"), 420, 64)).toBe(false);
  });
});
