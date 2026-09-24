/**
 * Finds the system `git` executable (architect §6.1). Tries PATH first, then the well-known
 * per-OS install locations, running `--version` at each candidate to confirm it's really git.
 */
import { spawn } from "node:child_process";
import { access, constants } from "node:fs/promises";

export interface DiscoveredGit {
  readonly path: string;
  readonly version: string;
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

async function tryRunVersion(gitPath: string): Promise<string | undefined> {
  return new Promise((resolve) => {
    let stdout = "";
    try {
      const child = spawn(gitPath, ["--version"]);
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

async function pathExists(path: string): Promise<boolean> {
  try {
    await access(path, constants.X_OK);
    return true;
  } catch {
    return false;
  }
}

/**
 * Finds git: first `git` on `PATH` (works for every OS, since `spawn` searches `PATH` itself),
 * then the well-known per-OS install paths. Returns `undefined` if none work.
 */
export async function discoverGit(platform: NodeJS.Platform = process.platform): Promise<DiscoveredGit | undefined> {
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
