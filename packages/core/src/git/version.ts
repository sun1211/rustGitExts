/**
 * Parses and compares `git --version` output (Original: `GitVersion`). Minimum supported version
 * is a Contract (convention §11.3, architect §9): 2.43.0.
 */
export interface GitVersion {
  readonly major: number;
  readonly minor: number;
  readonly patch: number;
  readonly build: number;
  /** The trimmed input this was parsed from, e.g. `"2.43.0.windows.1"`, for display/logging. */
  readonly raw: string;
}

const VERSION_PREFIX = "git version";

/** Parses raw `git --version` stdout (or a bare version string) into a {@link GitVersion}. */
export function parseGitVersion(output: string): GitVersion {
  // Strip the "git version " prefix when present; some builds (e.g. minGW) omit it.
  const trimmed = output.startsWith(VERSION_PREFIX) ? output.slice(VERSION_PREFIX.length).trim() : output.trim();
  const numbers = trimmed
    .split(".")
    .map((part) => Number.parseInt(part, 10))
    .filter((n) => Number.isFinite(n));
  return {
    major: numbers[0] ?? 0,
    minor: numbers[1] ?? 0,
    patch: numbers[2] ?? 0,
    build: numbers[3] ?? 0,
    raw: trimmed,
  };
}

/** `0.0.0.0`: returned when git's version could not be determined. */
export const UNKNOWN_GIT_VERSION: GitVersion = { major: 0, minor: 0, patch: 0, build: 0, raw: "" };

/** The oldest version GitExt reliably supports (convention §11.3, architect §2.2). Older is a hard error. */
export const LAST_SUPPORTED_GIT_VERSION: GitVersion = parseGitVersion("2.43.0");
/** The recommended version — green in the settings checklist. */
export const LAST_RECOMMENDED_GIT_VERSION: GitVersion = parseGitVersion("2.53.0");

/** Orders two versions numerically by major, minor, patch, build (Original: GitVersion.Compare). */
export function compareGitVersion(a: GitVersion, b: GitVersion): number {
  return a.major - b.major || a.minor - b.minor || a.patch - b.patch || a.build - b.build;
}

/** True when `version` is at least `minimum`. */
export function isGitVersionAtLeast(version: GitVersion, minimum: GitVersion): boolean {
  return compareGitVersion(version, minimum) >= 0;
}

/** True when `version` fails to meet the Contract minimum (convention §11.3). */
export function isUnsupportedGitVersion(version: GitVersion): boolean {
  return !isGitVersionAtLeast(version, LAST_SUPPORTED_GIT_VERSION);
}

// Feature gates (Original: GitVersion.Support* booleans) — each names the git release that
// introduced the behaviour core needs to branch on. Add here, never as an ad hoc version check
// elsewhere (convention §11.3: "features that need a newer git check GitVersion in core").
const FEATURE_MINIMUMS = {
  amendCommits: parseGitVersion("2.32.0"),
  guiMergeTool: parseGitVersion("2.20.0"),
  lsFilesFormat: parseGitVersion("2.42.0"),
  newGitConfigSyntax: parseGitVersion("2.46.0"),
  rangeDiffPath: parseGitVersion("2.38.0"),
  rangeDiffTool: parseGitVersion("2.19.0"),
  rebaseMerges: parseGitVersion("2.19.0"),
  stashStaged: parseGitVersion("2.35.0"),
  updateRefs: parseGitVersion("2.38.0"),
  worktreeZ: parseGitVersion("2.36.0"),
} as const;

export type GitFeature = keyof typeof FEATURE_MINIMUMS;

/** True when `version` supports `feature` (introduced at or before that git release). */
export function supportsGitFeature(version: GitVersion, feature: GitFeature): boolean {
  return isGitVersionAtLeast(version, FEATURE_MINIMUMS[feature]);
}
