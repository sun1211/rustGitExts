import { execFileSync } from "node:child_process";
import { existsSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";
import { discoverGit, resolveDirectGit, windowsPathPrependFor, type DirectGitDeps, type DiscoveredGit } from "../src/git-discovery.js";

const LAUNCHER: DiscoveredGit = { path: "git", version: "git version 2.47.1" };
const EXEC_PATH = "/Applications/Xcode.app/Contents/Developer/usr/libexec/git-core";
const DIRECT = `${EXEC_PATH}/git`;

/** Answers what git would, from a table keyed by `<path> <args>`; anything not listed fails to run. */
function fakeDeps(answers: Record<string, string | undefined>, executable: readonly string[] = [DIRECT]): DirectGitDeps {
  return {
    run: async (path, args) => answers[`${path} ${args.join(" ")}`],
    isExecutable: async (path) => executable.includes(path),
  };
}

const matching: Record<string, string> = {
  "git --exec-path": EXEC_PATH,
  [`${DIRECT} --version`]: LAUNCHER.version,
  [`${DIRECT} --exec-path`]: EXEC_PATH,
};

afterEach(() => {
  vi.unstubAllEnvs();
});

describe("resolveDirectGit", () => {
  it("replaces the launcher with the real binary when it is the same git", async () => {
    const resolved = await resolveDirectGit(LAUNCHER, "darwin", fakeDeps(matching), {});
    expect(resolved).toEqual({ path: DIRECT, version: LAUNCHER.version, launcherPath: "git" });
  });

  it("keeps the launcher when the candidate reports a different version", async () => {
    const deps = fakeDeps({ ...matching, [`${DIRECT} --version`]: "git version 2.39.0" });
    expect(await resolveDirectGit(LAUNCHER, "darwin", deps, {})).toBe(LAUNCHER);
  });

  it("keeps the launcher when the candidate reports a different exec path (helpers would not be found)", async () => {
    const deps = fakeDeps({ ...matching, [`${DIRECT} --exec-path`]: "/somewhere/else/git-core" });
    expect(await resolveDirectGit(LAUNCHER, "darwin", deps, {})).toBe(LAUNCHER);
  });

  it("keeps the launcher when the candidate file is missing or not executable", async () => {
    expect(await resolveDirectGit(LAUNCHER, "darwin", fakeDeps(matching, []), {})).toBe(LAUNCHER);
  });

  it("keeps the launcher when --exec-path fails or prints nothing", async () => {
    expect(await resolveDirectGit(LAUNCHER, "darwin", fakeDeps({}), {})).toBe(LAUNCHER);
    expect(await resolveDirectGit(LAUNCHER, "darwin", fakeDeps({ "git --exec-path": "" }), {})).toBe(LAUNCHER);
  });

  it("keeps the launcher when the exec path is relative", async () => {
    const deps = fakeDeps({ "git --exec-path": "libexec/git-core", "libexec/git-core/git --version": LAUNCHER.version, "libexec/git-core/git --exec-path": "libexec/git-core" }, ["libexec/git-core/git"]);
    expect(await resolveDirectGit(LAUNCHER, "darwin", deps, {})).toBe(LAUNCHER);
  });

  it("is off on Windows by default, because cmd\\git.exe also sets up PATH for ssh and credential helpers", async () => {
    const run = vi.fn(async () => "never asked");
    const deps: DirectGitDeps = { run, isExecutable: async () => true };
    expect(await resolveDirectGit({ path: "git", version: "v" }, "win32", deps, {})).toEqual({ path: "git", version: "v" });
    expect(run).not.toHaveBeenCalled();
  });

  it("on Windows with GITEXT_DIRECT_GIT=1, spawns the inner binary and prepends the folders the launcher would add", async () => {
    const exec = "C:\\Program Files\\Git\\mingw64\\libexec\\git-core";
    const inner = `${exec}\\git.exe`;
    const deps = fakeDeps({ "git --exec-path": exec, [`${inner} --version`]: "v", [`${inner} --exec-path`]: exec }, [inner]);
    const resolved = await resolveDirectGit({ path: "git", version: "v" }, "win32", deps, { GITEXT_DIRECT_GIT: "1" });
    expect(resolved.path).toBe(inner);
    expect(resolved.pathPrepend).toEqual(["C:\\Program Files\\Git\\mingw64\\bin", "C:\\Program Files\\Git\\usr\\bin"]);
  });

  it("GITEXT_DIRECT_GIT=0 turns it off everywhere", async () => {
    expect(await resolveDirectGit(LAUNCHER, "darwin", fakeDeps(matching), { GITEXT_DIRECT_GIT: "0" })).toBe(LAUNCHER);
  });
});

describe("windowsPathPrependFor", () => {
  it("derives mingw64\\bin and usr\\bin from the exec path", () => {
    expect(windowsPathPrependFor("D:\\tools\\Git\\mingw64\\libexec\\git-core")).toEqual(["D:\\tools\\Git\\mingw64\\bin", "D:\\tools\\Git\\usr\\bin"]);
  });
});

/** `/usr/bin/git` is the Xcode shim only on a Mac that has the command line tools. */
function hasShim(): boolean {
  if (process.platform !== "darwin" || !existsSync("/usr/bin/git")) {
    return false;
  }
  try {
    execFileSync("/usr/bin/git", ["--version"], { stdio: "ignore" });
    return true;
  } catch {
    return false;
  }
}

describe("discoverGit with launchd's PATH", () => {
  it.skipIf(!hasShim())("returns the real git, not /usr/bin/git, and the same version", async () => {
    // What an app started from Finder, the Dock or Spotlight inherits
    vi.stubEnv("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
    const launcherVersion = execFileSync("/usr/bin/git", ["--version"], { encoding: "utf8" }).trim();
    const discovered = await discoverGit();
    expect(discovered).toBeDefined();
    expect(discovered?.path).not.toBe("/usr/bin/git");
    expect(discovered?.path).not.toBe("git");
    expect(discovered?.version).toBe(launcherVersion);
    expect(discovered?.launcherPath).toBe("git");
    // It really runs, and it is the same git
    expect(execFileSync(discovered?.path ?? "", ["--version"], { encoding: "utf8" }).trim()).toBe(launcherVersion);
  });
});
