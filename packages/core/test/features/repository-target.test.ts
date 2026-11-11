import { describe, expect, it } from "vitest";
import {
  folderNameOf,
  getRepositoryNameProblem,
  joinFolderPath,
  resolveRepositoryTarget,
} from "../../src/features/repository-target.js";

describe("folderNameOf", () => {
  it("returns the last segment of POSIX and Windows paths", () => {
    // The same folder spelled three ways: detection must not depend on which platform typed it
    expect(folderNameOf("/work/app")).toBe("app");
    expect(folderNameOf("C:\\work\\app")).toBe("app");
    // Windows accepts "/" too, and mixed separators are common in typed paths
    expect(folderNameOf("C:/work\\app")).toBe("app");
  });

  it("ignores trailing separators and surrounding spaces", () => {
    // Pasted paths often end with a separator or stray spaces; neither is part of the name
    expect(folderNameOf("/work/app/")).toBe("app");
    expect(folderNameOf("  /work/app//  ")).toBe("app");
  });

  it("has no name for a root or an empty path", () => {
    // A root has no folder name, so the dialog has nothing to detect and must ask for one
    expect(folderNameOf("/")).toBe("");
    expect(folderNameOf("C:\\")).toBe("");
    expect(folderNameOf("")).toBe("");
  });

  it("treats a bare word as the name itself", () => {
    expect(folderNameOf("my-app")).toBe("my-app");
  });
});

describe("joinFolderPath", () => {
  it("joins with one separator whatever the directory ends with", () => {
    // A location picked from the OS dialog may or may not end with a separator
    expect(joinFolderPath("/work", "app")).toBe("/work/app");
    expect(joinFolderPath("/work/", "app")).toBe("/work/app");
    expect(joinFolderPath("/", "app")).toBe("/app");
  });

  it("keeps the backslash style of a Windows path", () => {
    expect(joinFolderPath("C:\\work", "app")).toBe("C:\\work\\app");
    expect(joinFolderPath("C:\\", "app")).toBe("C:\\app");
    // A path that already mixes both styles falls back to "/"
    expect(joinFolderPath("C:/work\\sub", "app")).toBe("C:/work\\sub/app");
  });

  it("returns whichever side is empty without a separator", () => {
    // With one side missing there is nothing to join, and a lone separator would change the path
    expect(joinFolderPath("", "app")).toBe("app");
    expect(joinFolderPath("/work", "")).toBe("/work");
  });
});

describe("getRepositoryNameProblem", () => {
  it("accepts ordinary names, including dots inside and bare-repository names", () => {
    // Dots are fine inside a name: "central.git" is the usual name of a bare repository
    expect(getRepositoryNameProblem("my-app")).toBeUndefined();
    expect(getRepositoryNameProblem("my app 2")).toBeUndefined();
    expect(getRepositoryNameProblem("central.git")).toBeUndefined();
    expect(getRepositoryNameProblem(".github")).toBeUndefined();
  });

  it("asks for a name when it is empty or blank", () => {
    // Blank counts as empty: a folder called " " is never what the user meant
    expect(getRepositoryNameProblem("")).toBe("no-name");
    expect(getRepositoryNameProblem("   ")).toBe("no-name");
  });

  it("rejects names that would nest, escape, or fail on Windows", () => {
    // Each of these is valid on some OS but would nest, resolve elsewhere, or break on Windows
    for (const name of ["a/b", "a\\b", ".", "..", "app.", "a:b", "a*b", "a?b", 'a"b', "a<b", "a>b", "a|b", "a\u0007b"]) {
      expect(getRepositoryNameProblem(name), name).toBe("invalid-name");
    }
  });
});

describe("resolveRepositoryTarget", () => {
  it("detects the name from the location as soon as one is given", () => {
    // No name typed: the location is the repository folder, so its last segment is the name
    const target = resolveRepositoryTarget("/work/drafts/my-app", undefined);
    expect(target).toEqual({ path: "/work/drafts/my-app", name: "my-app", nameSource: "detected", problem: undefined });
  });

  it("keeps detecting while the location is being typed, with no separator rewrite", () => {
    // Each keystroke re-resolves: the name follows the last segment, the path is the text itself
    expect(resolveRepositoryTarget("/work/dr", undefined).name).toBe("dr");
    expect(resolveRepositoryTarget("/work/drafts/", undefined).name).toBe("drafts");
    expect(resolveRepositoryTarget("/work/drafts/", undefined).path).toBe("/work/drafts");
  });

  it("asks for a location while there is nothing to detect from", () => {
    const target = resolveRepositoryTarget("", undefined);
    expect(target).toEqual({ path: "", name: "", nameSource: "detected", problem: "no-location" });
    // Spaces alone are not a location either
    expect(resolveRepositoryTarget("   ", undefined).problem).toBe("no-location");
  });

  it("has no name to detect for a root location", () => {
    expect(resolveRepositoryTarget("/", undefined)).toMatchObject({ path: "/", name: "", problem: "no-name" });
    expect(resolveRepositoryTarget("C:\\", undefined)).toMatchObject({ path: "C:\\", name: "", problem: "no-name" });
  });

  it("does not reject a detected name for characters only Windows forbids", () => {
    // Regression guard: the folder exists on this OS, so its name is not ours to validate
    const target = resolveRepositoryTarget("/work/a:b", undefined);
    expect(target).toMatchObject({ path: "/work/a:b", name: "a:b", problem: undefined });
  });

  it("treats the location as the parent once a name is typed", () => {
    const target = resolveRepositoryTarget("/work/drafts", "my-app");
    expect(target).toEqual({ path: "/work/drafts/my-app", name: "my-app", nameSource: "typed", problem: undefined });
  });

  it("accepts a name before any location is chosen, and is complete once one is", () => {
    // Name first: known already, but nothing to create until a location is picked
    expect(resolveRepositoryTarget("", "my-app")).toEqual({ path: "", name: "my-app", nameSource: "typed", problem: "no-location" });
    expect(resolveRepositoryTarget("/work", "my-app").path).toBe("/work/my-app");
  });

  it("trims the typed name and the location", () => {
    expect(resolveRepositoryTarget("  /work  ", "  my-app  ")).toMatchObject({ path: "/work/my-app", name: "my-app" });
  });

  it("reports a bad typed name before a missing location, and creates no path for it", () => {
    expect(resolveRepositoryTarget("", "a/b")).toMatchObject({ path: "", problem: "invalid-name" });
    expect(resolveRepositoryTarget("/work", "a/b")).toMatchObject({ path: "", problem: "invalid-name" });
    // An emptied name box is a problem of its own, not a fallback to the detected name
    expect(resolveRepositoryTarget("/work/app", "")).toMatchObject({ path: "", name: "", problem: "no-name" });
  });
});
