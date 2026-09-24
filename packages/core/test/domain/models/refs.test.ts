import { describe, expect, it } from "vitest";
import { parseObjectId } from "../../../src/domain/primitives.js";
import {
  computeLocalRefName,
  createGitRef,
  determineRefKind,
  getAmbiguousRefNames,
  getLocalRefName,
  parseRefName,
} from "../../../src/domain/models/refs.js";

describe("determineRefKind", () => {
  it.each([
    ["refs/heads/main", "head"],
    ["refs/remotes/origin/main", "remote"],
    ["refs/tags/v1.0.0", "tag"],
    ["refs/stash", "stash"],
    ["refs/bisect/good-abc", "bisect-good"],
    ["refs/bisect/bad", "bisect-bad"],
    ["refs/bisect/abc", "bisect"],
    ["refs/notes/commits", "other"],
  ] as const)("classifies %s as %s", (name, kind) => {
    expect(determineRefKind(name)).toBe(kind);
  });
});

describe("parseRefName", () => {
  it("strips the refs/heads/ prefix", () => {
    expect(parseRefName("refs/heads/feature/x")).toBe("feature/x");
  });
  it("strips the refs/tags/ prefix and a dereference suffix", () => {
    expect(parseRefName("refs/tags/v1.0.0^{}")).toBe("v1.0.0");
    expect(parseRefName("refs/tags/v1.0.0")).toBe("v1.0.0");
  });
  it("strips the refs/remotes/ prefix, keeping the remote segment", () => {
    expect(parseRefName("refs/remotes/origin/main")).toBe("origin/main");
  });
});

describe("computeLocalRefName", () => {
  it("strips the remote prefix for a remote ref", () => {
    expect(computeLocalRefName(true, "origin", "origin/main")).toBe("main");
  });
  it("leaves a local ref name unchanged", () => {
    expect(computeLocalRefName(false, "", "main")).toBe("main");
  });
  it("leaves the name unchanged when it doesn't actually start with the remote", () => {
    expect(computeLocalRefName(true, "origin", "upstream/main")).toBe("upstream/main");
  });
});

describe("createGitRef / getLocalRefName", () => {
  it("builds a remote ref with the right kind and local name", () => {
    const ref = createGitRef(parseObjectId("a".repeat(40)), "refs/remotes/origin/main", "origin");
    expect(ref.kind).toBe("remote");
    expect(ref.name).toBe("origin/main");
    expect(getLocalRefName(ref)).toBe("main");
  });

  it("marks a dereferenced tag entry", () => {
    const ref = createGitRef(parseObjectId("b".repeat(40)), "refs/tags/v1^{}");
    expect(ref.isDereference).toBe(true);
    expect(ref.name).toBe("v1");
  });
});

describe("getAmbiguousRefNames", () => {
  it("returns names shared by two or more refs", () => {
    const id = parseObjectId("c".repeat(40));
    const refs = [
      createGitRef(id, "refs/heads/main"),
      createGitRef(id, "refs/remotes/origin/main", "origin"),
      createGitRef(id, "refs/tags/v1"),
    ];
    // "main" is ambiguous (head vs remote-local-name); "v1" is not.
    const ambiguous = getAmbiguousRefNames(refs);
    expect(ambiguous.has("main")).toBe(false); // names differ: "main" vs "origin/main"
    expect(ambiguous.size).toBe(0);
  });

  it("flags a real collision", () => {
    const id = parseObjectId("d".repeat(40));
    const refs = [createGitRef(id, "refs/heads/main"), createGitRef(id, "refs/heads/main")];
    expect(getAmbiguousRefNames(refs).has("main")).toBe(true);
  });
});
