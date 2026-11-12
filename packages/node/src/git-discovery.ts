/**
 * Finds the system `git` executable (architect §6.1). Tries PATH first, then the well-known
 * per-OS install locations, running `--version` at each candidate to confirm it's really git.
 */
import { spawn } from "node:child_process";
import { access, constants } from "node:fs/promises";
import { posix, win32 } from "node:path";

export interface DiscoveredGit {
  /** What the runner spawns: after `resolveDirectGit`, the real binary rather than a launcher. */
  readonly path: string;
  readonly version: string;
  /** What `discoverGit` found before it looked for the real binary (for diagnostics and the About dialog). */
  readonly launcherPath?: string;
  /**
   * Folders to put at the front of the child's `PATH` (Windows only, behind `GITEXT_DIRECT_GIT=1`): the
   * `cmd\git.exe` launcher adds them for ssh and credential helpers, and spawning the inner binary directly
   * skips the launcher.
   */
  readonly pathPrepend?: readonly string[];
}

const WELL_KNOWN_PATHS: Readonly<Record<NodeJS.Platform, readonly string[]>> = {
  darwin: ["/opt/homebrew/bin/git", "/usr/local/bin/git", "/usr/bin/git"],
  win32: ["C:\\Program Files\\Git\\cmd\\git.exe", "C:\\Program Files (x86)\\Git\\cmd\\git.exe"],
  linux: ["/usr/bin/git", "/usr/local/bin/git"],
  aix: [],
  android: [],
  cygwin: [],
  freebsd: [],
  haiku: [],
  netbsd: [],
  openbsd: [],
  sunos: [],
  win32ce: [],
} as unknown as Readonly<Record<NodeJS.Platform, readonly string[]>>;

/** Runs `<gitPath> <args>`; the trimmed stdout, or `undefined` when it cannot start or exits non-zero. */
async function runGit(gitPath: string, args: readonly string[]): Promise<string | undefined> {
  return new Promise((resolve) => {
    let stdout = "";
    try {
      const child = spawn(gitPath, [...args]);
      child.stdout?.on("data", (chunk: Buffer) => {
        stdout += chunk.toString("utf8");
      });
      child.on("error", () => resolve(undefined));
      child.on("close", (code) => resolve(code === 0 ? stdout.trim() : undefined));
    } catch {
      resolve(undefined);
    }
  });
}

function tryRunVersion(gitPath: string): Promise<string | undefined> {
  return runGit(gitPath, ["--version"]);
}

async function pathExists(path: string): Promise<boolean> {
  try {
    await access(path, constants.X_OK);
    return true;
  } catch {
    return false;
  }
}

/** What `resolveDirectGit` needs from the system, injectable for tests. */
export interface DirectGitDeps {
  readonly run: (gitPath: string, args: readonly string[]) => Promise<string | undefined>;
  readonly isExecutable: (path: string) => Promise<boolean>;
}

const systemDirectGitDeps: DirectGitDeps = { run: runGit, isExecutable: pathExists };

/**
 * `GITEXT_DIRECT_GIT`: `0` turns the direct binary off everywhere (an escape hatch); `1` turns it on for
 * Windows too, where it is off by default (see `resolveDirectGit`).
 */
const DIRECT_GIT_ENV = "GITEXT_DIRECT_GIT";

/**
 * The folders Git for Windows' `cmd\git.exe` launcher puts on `PATH` before it starts `mingw64\bin\git.exe`:
 * `<root>\mingw64\bin` and `<root>\usr\bin` (ssh, the credential helpers, sh). Derived from the exec-path
 * (`<root>\mingw64\libexec\git-core`), so it follows wherever Git was installed.
 */
export function windowsPathPrependFor(execPath: string): readonly string[] {
  const mingwRoot = win32.dirname(win32.dirname(execPath));
  return [win32.join(mingwRoot, "bin"), win32.join(win32.dirname(mingwRoot), "usr", "bin")];
}

/**
 * Looks behind a launcher for the real git binary, so every later process skips the launcher's extra hop.
 *
 * On macOS an app started from Finder, the Dock or Spotlight gets launchd's minimal `PATH`, where `git` is
 * `/usr/bin/git`: the `xcode-select` shim, which runs `xcrun` and only then the real git. That costs about
 * 7 ms per process (12.6 vs 5.1 ms measured), and the app starts dozens.
 *
 * It runs `<found> --exec-path` and takes `<exec-path>/git` (`libexec/git-core/git` is the same binary as
 * `bin/git`). The candidate is accepted ONLY when it is executable and answers `--version` and `--exec-path`
 * exactly as the launcher does. Same version means it is the same git, so behaviour cannot change; same
 * exec-path means it finds the same helpers (`git-remote-https`, credential helpers, `git-http-backend`).
 * Anything else, and the original path stays.
 *
 * Windows is off by default: `cmd\git.exe` also adds `mingw64\bin` and `usr\bin` to `PATH`, which ssh and
 * the credential helpers need, so spawning the inner binary directly must prepend them (`pathPrepend`) and
 * has to be measured on Windows first. `GITEXT_DIRECT_GIT=1` opts in.
 */
export async function resolveDirectGit(
  found: DiscoveredGit,
  platform: NodeJS.Platform = process.platform,
  deps: DirectGitDeps = systemDirectGitDeps,
  env: Readonly<Record<string, string | undefined>> = process.env,
): Promise<DiscoveredGit> {
  const flag = env[DIRECT_GIT_ENV];
  if (flag === "0" || (platform === "win32" && flag !== "1")) {
    return found;
  }
  const execPath = await deps.run(found.path, ["--exec-path"]);
  if (execPath === undefined || execPath.length === 0) {
    return found;
  }
  const pathApi = platform === "win32" ? win32 : posix;
  const candidate = pathApi.join(execPath, platform === "win32" ? "git.exe" : "git");
  // The path git printed may be relative to the launcher or not exist (a git built without a libexec copy)
  if (!pathApi.isAbsolute(candidate) || !(await deps.isExecutable(candidate))) {
    return found;
  }
  const [version, candidateExecPath] = await Promise.all([deps.run(candidate, ["--version"]), deps.run(candidate, ["--exec-path"])]);
  if (version !== found.version || candidateExecPath !== execPath) {
    return found;
  }
  return {
    path: candidate,
    version: found.version,
    launcherPath: found.path,
    ...(platform === "win32" ? { pathPrepend: windowsPathPrependFor(execPath) } : {}),
  };
}

/**
 * Finds git: first `git` on `PATH` (works for every OS, since `spawn` searches `PATH` itself),
 * then the well-known per-OS install paths. Returns `undefined` if none work.
 */
export async function discoverGit(platform: NodeJS.Platform = process.platform): Promise<DiscoveredGit | undefined> {
  const found = await findGit(platform);
  // The launcher found on PATH (or at a well-known path) is replaced by the real binary when that is provably the same git
  return found === undefined ? undefined : resolveDirectGit(found, platform);
}

async function findGit(platform: NodeJS.Platform): Promise<DiscoveredGit | undefined> {
  const pathVersion = await tryRunVersion("git");
  if (pathVersion !== undefined) {
    return { path: "git", version: pathVersion };
  }

  for (const candidate of WELL_KNOWN_PATHS[platform] ?? []) {
    if (!(await pathExists(candidate))) {
      continue;
    }
    const version = await tryRunVersion(candidate);
    if (version !== undefined) {
      return { path: candidate, version };
    }
  }
  return undefined;
}
