import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, realpathSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { listIgnoredDirectories } from "../../src/git/commands/read.js";
import { parseIgnoredDirectories } from "../../src/git/parsers/ignored-directories.js";

describe("listIgnoredDirectories against real git", () => {
  it("lists an ignored folder whole, and never a folder that holds a tracked file", () => {
    const dir = realpathSync(mkdtempSync(join(tmpdir(), "gitext-ignored-")));
    const git = (...args: string[]): string => execFileSync("git", args, { cwd: dir, encoding: "utf8" });
    git("init", "-q", "-b", "main");
    writeFileSync(join(dir, ".gitignore"), "dist/\nbuild/\n*.log\n");
    mkdirSync(join(dir, "dist", "out"), { recursive: true });
    writeFileSync(join(dir, "dist", "out", "a.js"), "x");
    mkdirSync(join(dir, "build"));
    writeFileSync(join(dir, "build", "keep.txt"), "tracked even though ignored");
    writeFileSync(join(dir, "debug.log"), "x");
    git("add", ".gitignore");
    git("add", "-f", "build/keep.txt");
    git("-c", "user.email=t@example.com", "-c", "user.name=T", "commit", "-q", "-m", "first");
    const output = execFileSync("git", [...listIgnoredDirectories().argv], { cwd: dir, encoding: "utf8" });
    // `dist/` is ignored and untracked: one entry. `build/` holds a tracked file: it must not be listed as a folder to skip
    expect(parseIgnoredDirectories(output)).toEqual(["dist"]);
  });
});
