/**
 * Where "Create new repository" puts the repository and what it is called. Pure helpers shared by
 * every app (the desktop dialog now, the VS Code init flow later), so the name is detected the same
 * way everywhere and no app re-implements path splitting (convention §0.1).
 *
 * Original: FormInit has only a Directory box. GitExt keeps that meaning (a location typed or picked
 * on its own *is* the repository folder) and adds a Name that is detected from it, or typed first.
 */

/** Why a target can not be created yet. A {@link RepositoryTarget} without a problem is ready. */
export type RepositoryTargetProblem = "no-location" | "no-name" | "invalid-name";

/** The resolved "Create new repository" target: the folder to run `git init` in, and its name. */
export interface RepositoryTarget {
  /** The folder `git init` runs in (created when missing); empty while the location is unknown. */
  readonly path: string;
  /** The repository's name, which is its folder's name. */
  readonly name: string;
  /** Whether `name` was typed by the user or detected from the location. */
  readonly nameSource: "typed" | "detected";
  /** What blocks creating the repository, or `undefined` when it can be created. */
  readonly problem: RepositoryTargetProblem | undefined;
}

/** Characters no portable folder name may contain: separators, Windows-reserved, and control characters. */
const INVALID_NAME_CHARACTERS = /[\\/<>:"|?*\u0000-\u001f]/;

/** Last path segment of `path` (`/work/app/` → `app`, `C:\work\app` → `app`); empty for a root. */
export function folderNameOf(path: string): string {
  // A trailing separator ("/work/app/") must not make the last segment empty
  const trimmed = path.trim().replace(/[\\/]+$/, "");
  // "C:" is a drive root, not a folder called "C:"
  if (/^[A-Za-z]:$/.test(trimmed)) {
    return "";
  }
  // Either separator may appear: Windows paths are typed with "/" as often as "\"
  const index = Math.max(trimmed.lastIndexOf("/"), trimmed.lastIndexOf("\\"));
  return trimmed.slice(index + 1);
}

/** `directory` + `name` with one separator between them, in the style `directory` already uses. */
export function joinFolderPath(directory: string, name: string): string {
  // Nothing to put a separator between
  if (directory.length === 0 || name.length === 0) {
    return directory + name;
  }
  // A path written only with backslashes is a Windows path: keep its separator style
  const separator = directory.includes("\\") && !directory.includes("/") ? "\\" : "/";
  // Drop trailing separators first so "/work/" + "app" never becomes "/work//app"
  return directory.replace(/[\\/]+$/, "") + separator + name;
}

/** Why `name` can not be the name of a new repository folder, or `undefined` when it can. */
export function getRepositoryNameProblem(name: string): RepositoryTargetProblem | undefined {
  const trimmed = name.trim();
  if (trimmed.length === 0) {
    return "no-name";
  }
  // "." and ".." resolve to existing folders; a trailing dot is silently dropped by Windows
  if (trimmed === "." || trimmed === ".." || trimmed.endsWith(".")) {
    return "invalid-name";
  }
  // A separator would nest folders, and the other characters fail on Windows
  if (INVALID_NAME_CHARACTERS.test(trimmed)) {
    return "invalid-name";
  }
  return undefined;
}

/** `path` without trailing separators, except for a root, whose separator is part of its meaning. */
function stripTrailingSeparators(path: string): string {
  const stripped = path.replace(/[\\/]+$/, "");
  // "/" strips to "" and "C:\" to "C:" (the drive's *current* folder): keep roots as typed
  if (stripped.length === 0 || /^[A-Za-z]:$/.test(stripped)) {
    return path;
  }
  return stripped;
}

/**
 * Resolves the Location and Name boxes into the folder to create and the repository's name.
 *
 * - `typedName === undefined` (the user has not typed a name): the location *is* the repository
 *   folder, and its name is detected from the last segment, live, as the location is typed or picked.
 * - `typedName` given: the location is the parent and the repository is `<location>/<name>`, so a
 *   name can be entered before any location is chosen.
 */
export function resolveRepositoryTarget(location: string, typedName: string | undefined): RepositoryTarget {
  const trimmedLocation = location.trim();

  // 1. A typed name always wins: the location becomes its parent folder
  if (typedName !== undefined) {
    const name = typedName.trim();
    // A name problem is reported before a missing location: it is what the user is typing now
    const problem = getRepositoryNameProblem(name) ?? getLocationProblem(trimmedLocation);
    // Without a usable location there is no path yet, even though the name is already known
    const path = resolveTypedPath(trimmedLocation, name, problem);
    return { path, name, nameSource: "typed", problem };
  }

  // 2. No name typed: the location is the repository folder, so detect the name from it
  const name = folderNameOf(trimmedLocation);
  // The folder already exists as far as the user is concerned, so only emptiness is checked: a
  // detected name is never rejected for characters the OS itself allowed in that folder's name
  const problem = getLocationProblem(trimmedLocation) ?? getDetectedNameProblem(name);
  return { path: stripTrailingSeparators(trimmedLocation), name, nameSource: "detected", problem };
}

/** A missing location is the only problem a location can have on its own. */
function getLocationProblem(location: string): RepositoryTargetProblem | undefined {
  if (location.length === 0) {
    return "no-location";
  }
  return undefined;
}

/** A detected name is fine unless the location is a root (`/`, `C:\`), which has no folder name. */
function getDetectedNameProblem(name: string): RepositoryTargetProblem | undefined {
  if (name.length === 0) {
    return "no-name";
  }
  return undefined;
}

/** `<location>/<name>`, or an empty path while the target has a problem (nothing to create yet). */
function resolveTypedPath(location: string, name: string, problem: RepositoryTargetProblem | undefined): string {
  if (problem !== undefined) {
    return "";
  }
  return joinFolderPath(location, name);
}
