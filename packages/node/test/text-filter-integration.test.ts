/**
 * The toolbar's Match case / Whole word / Regex toggles against a real git: the core unit tests assert the exact
 * text of the pattern, this proves that git (whichever regex library it was built with) reads that text the way
 * the toggles promise. Each case runs `git log` with the arguments core builds.
 */
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DEFAULT_TEXT_MATCH, buildLogOptionsFromFilter, buildTextPattern, type TextMatchOptions } from "@gitext/core/features";
import { discoverGit, type DiscoveredGit } from "../src/git-discovery.js";

let git: DiscoveredGit;
let repo: string;

/** Runs the real git in `dir` with a fixed identity and no user configuration leaking in. */
function run(dir: string, args: readonly string[]): string {
  return execFileSync(git.path, [...args], {
    cwd: dir,
    encoding: "utf8",
    env: { ...process.env, GIT_CONFIG_GLOBAL: "/dev/null", GIT_CONFIG_SYSTEM: "/dev/null", GIT_AUTHOR_NAME: "Ana Silva", GIT_AUTHOR_EMAIL: "ana@example.com", GIT_COMMITTER_NAME: "Ana Silva", GIT_COMMITTER_EMAIL: "ana@example.com" },
  }).trim();
}

/** The subjects `git log` lists for a message filter built the way the browse window builds it, newest first. */
function subjectsFor(text: string, options: TextMatchOptions): string[] {
  const filter = buildLogOptionsFromFilter({ messagePattern: buildTextPattern(text, options), extendedRegexp: true, ignoreCase: !options.matchCase });
  const output = run(repo, ["log", "--format=%s", ...filter.extraArgs]);
  return output.length === 0 ? [] : output.split("\n");
}

beforeAll(async () => {
  const discovered = await discoverGit();
  // Without git there is nothing to prove
  if (discovered === undefined) {
    throw new Error("These integration tests need a git executable.");
  }
  git = discovered;
  repo = mkdtempSync(join(tmpdir(), "gitext-text-filter-"));
  run(repo, ["init", "-q", "-b", "main"]);
  // One commit per subject, each with its own file content so none is empty
  for (const subject of ["fix the crash", "prefix handling", "Fix: Crash on start", "refix a.b value", "feat(core): add (x) option"]) {
    writeFileSync(join(repo, "f.txt"), `${subject}\n`);
    run(repo, ["add", "."]);
    run(repo, ["commit", "-q", "-m", subject]);
  }
});

afterAll(() => {
  rmSync(repo, { recursive: true, force: true });
});

describe("text filter toggles against real git", () => {
  it("is case-insensitive and substring by default", () => {
    expect(subjectsFor("fix", DEFAULT_TEXT_MATCH)).toEqual(["refix a.b value", "Fix: Crash on start", "prefix handling", "fix the crash"]);
  });

  it("Match case keeps only the commits whose letters are identical", () => {
    expect(subjectsFor("Fix", { ...DEFAULT_TEXT_MATCH, matchCase: true })).toEqual(["Fix: Crash on start"]);
  });

  it("Whole word skips a word that only contains the text", () => {
    expect(subjectsFor("fix", { ...DEFAULT_TEXT_MATCH, wholeWord: true })).toEqual(["Fix: Crash on start", "fix the crash"]);
  });

  it("Whole word and Match case combine", () => {
    expect(subjectsFor("fix", { matchCase: true, wholeWord: true, regex: false })).toEqual(["fix the crash"]);
  });

  it("takes a dot literally unless Regex is on", () => {
    expect(subjectsFor("a.b", DEFAULT_TEXT_MATCH)).toEqual(["refix a.b value"]);
    // As a regex the dot matches any character, but nothing else in the history has "a" and "b" two apart
    expect(subjectsFor("a.b", { ...DEFAULT_TEXT_MATCH, regex: true })).toEqual(["refix a.b value"]);
  });

  it("takes brackets literally, so typing one never makes git fail", () => {
    expect(subjectsFor("(x)", DEFAULT_TEXT_MATCH)).toEqual(["feat(core): add (x) option"]);
  });

  it("reads Regex as a regular expression", () => {
    expect(subjectsFor("^(fix|feat)", { ...DEFAULT_TEXT_MATCH, regex: true })).toEqual(["feat(core): add (x) option", "Fix: Crash on start", "fix the crash"]);
  });

  it("lets git report a regex that does not compile", () => {
    // git's own wording ("parentheses not balanced"), which the grid shows as the filter's error
    expect(() => subjectsFor("(x", { ...DEFAULT_TEXT_MATCH, regex: true })).toThrow(/parenthes/i);
  });
});
