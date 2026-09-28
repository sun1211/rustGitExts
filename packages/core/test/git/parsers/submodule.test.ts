import { describe, expect, it } from "vitest";
import { parseGitmodulesUrls, parseSubmoduleStatusOutput } from "../../../src/git/parsers/submodule.js";

const H = "a".repeat(40);

describe("parseSubmoduleStatusOutput", () => {
  it("parses an up-to-date submodule", () => {
    const [sub] = parseSubmoduleStatusOutput(` ${H} libs/foo (heads/main)`);
    expect(sub).toMatchObject({ path: "libs/foo", state: "up-to-date", commitId: H });
  });

  it("parses a not-initialized submodule", () => {
    const [sub] = parseSubmoduleStatusOutput(`-${H} libs/foo`);
    expect(sub?.state).toBe("not-initialized");
  });

  it("parses a dirty (different-commit) submodule", () => {
    const [sub] = parseSubmoduleStatusOutput(`+${H} libs/foo (heads/main)`);
    expect(sub).toMatchObject({ state: "different-commit", isDirty: true });
  });

  it("parses a merge-conflict submodule", () => {
    const [sub] = parseSubmoduleStatusOutput(`U${H} libs/foo`);
    expect(sub?.state).toBe("merge-conflicts");
  });
});

describe("parseGitmodulesUrls", () => {
  it("maps a submodule's path to its url", () => {
    const text = ["submodule.foo.path=libs/foo", "submodule.foo.url=https://example.com/foo.git"].join("\0") + "\0";
    const urls = parseGitmodulesUrls(text);
    expect(urls.get("libs/foo")).toBe("https://example.com/foo.git");
  });

  it("resolves several submodules independently", () => {
    const text = ["submodule.foo.path=libs/foo", "submodule.foo.url=https://example.com/foo.git", "submodule.bar.path=vendor/bar", "submodule.bar.url=git@example.com:bar.git"].join("\0") + "\0";
    const urls = parseGitmodulesUrls(text);
    expect(urls.get("libs/foo")).toBe("https://example.com/foo.git");
    expect(urls.get("vendor/bar")).toBe("git@example.com:bar.git");
  });

  it("resolves a submodule whose declared name differs from its checked-out path", () => {
    // .gitmodules can rename a submodule (name != path); the url must still land on the path key.
    const text = ["submodule.renamed-name.path=libs/actual-path", "submodule.renamed-name.url=https://example.com/foo.git"].join("\0") + "\0";
    const urls = parseGitmodulesUrls(text);
    expect(urls.get("libs/actual-path")).toBe("https://example.com/foo.git");
    expect(urls.has("renamed-name")).toBe(false);
  });

  it("ignores unrelated config keys and returns an empty map for empty input", () => {
    expect(parseGitmodulesUrls("").size).toBe(0);
    const text = ["core.bare=false", "submodule.foo.branch=main"].join("\0") + "\0";
    expect(parseGitmodulesUrls(text).size).toBe(0);
  });
});
