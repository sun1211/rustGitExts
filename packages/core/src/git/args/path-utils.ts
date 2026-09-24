/**
 * Path conversion helpers (Original: `PathUtil`). Core never reads `process.platform` (convention
 * §5.1), so every function that behaves differently per OS takes the separator/kind as a parameter
 * — the app passes in what it knows about its own platform.
 */

export const POSIX_SEPARATOR = "/";
export const WINDOWS_SEPARATOR = "\\";

/** Replaces `\` with `/` (Original: PathUtil.ToPosixPath). */
export function toPosixPath(path: string): string {
  return path.replaceAll(WINDOWS_SEPARATOR, POSIX_SEPARATOR);
}

/** Replaces `/` with the given native separator (Original: PathUtil.ToNativePath). */
export function toNativePath(path: string, nativeSeparator: string): string {
  return path.replaceAll(POSIX_SEPARATOR, nativeSeparator);
}

const DRIVE_LETTER_PATTERN = /^([a-zA-Z]):(.*)$/;

/** `X:\a\b` → `<prefix>x/a/b`, for WSL (`/mnt/`) and Cygwin (`/cygdrive/`) path forms. */
function toMountPath(path: string, prefix: string): string {
  const posix = toPosixPath(path);
  const match = DRIVE_LETTER_PATTERN.exec(posix);
  if (match === null) {
    return posix;
  }
  const [, drive, rest] = match;
  return `${prefix}${(drive ?? "").toLowerCase()}${rest}`;
}

/** Original: PathUtil.ToWslPath. */
export function toWslPath(path: string): string {
  return toMountPath(path, "/mnt/");
}

/** Original: PathUtil.ToCygwinPath. */
export function toCygwinPath(path: string): string {
  return toMountPath(path, "/cygdrive/");
}

/** Strips one trailing separator (`/` or `\`), if present (Original: RemoveTrailingPathSeparator). */
export function removeTrailingPathSeparator(dirPath: string): string {
  if (dirPath.length === 0) {
    return dirPath;
  }
  const last = dirPath[dirPath.length - 1];
  if (last === POSIX_SEPARATOR || last === WINDOWS_SEPARATOR) {
    return dirPath.slice(0, -1);
  }
  return dirPath;
}

/** Adds a trailing separator if `dirPath` doesn't already end with one (Original: EnsureTrailingPathSeparator). */
export function ensureTrailingPathSeparator(dirPath: string, nativeSeparator: string = POSIX_SEPARATOR): string {
  if (dirPath.length === 0) {
    return dirPath;
  }
  const last = dirPath[dirPath.length - 1];
  if (last === POSIX_SEPARATOR || last === WINDOWS_SEPARATOR) {
    return dirPath;
  }
  return dirPath + nativeSeparator;
}

/**
 * True for a character git accepts in a branch name / loose-ref file name
 * (Original: PathUtil.IsValidPathChar — printable ASCII minus `^ : " < >`, plus the OS's own
 * invalid-path-char set, which on POSIX is only NUL; we check the shared cross-OS subset here).
 */
export function isValidPathChar(ch: string): boolean {
  const code = ch.codePointAt(0) ?? 0;
  if (code <= 0x20 || code === 0x7f) {
    return false;
  }
  return ch !== "^" && ch !== ":" && ch !== '"' && ch !== "<" && ch !== ">";
}

/** The file-name portion after the last `/` or `\` (Original: PathUtil.GetFileName). */
export function getFileName(path: string): string {
  const lastSlash = Math.max(path.lastIndexOf(POSIX_SEPARATOR), path.lastIndexOf(WINDOWS_SEPARATOR));
  return lastSlash === -1 ? path : path.slice(lastSlash + 1);
}

// scheme://rest — deliberately loose (core has no DOM/Node `URL` global to fully validate with,
// convention §5.1); good enough to distinguish "looks like a URL" from a bare local path.
const ABSOLUTE_URI_PATTERN = /^[a-zA-Z][a-zA-Z0-9+.-]*:\/\/\S+$/;

/**
 * True when `url` looks like a git remote URL: a well-formed absolute URI without `?`/`#`, or a
 * path ending in `.git`/`.git/` (Original: PathUtil.CanBeGitURL, minus the local-working-dir check
 * — core doesn't have filesystem access to verify that here).
 */
export function canBeGitUrl(url: string | undefined): boolean {
  if (url === undefined || url.trim().length === 0) {
    return false;
  }
  if (url.endsWith(".git") || url.endsWith(".git/")) {
    return true;
  }
  return ABSOLUTE_URI_PATTERN.test(url) && !url.includes("?") && !url.includes("#");
}
