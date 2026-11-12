/**
 * Parses `commands.listIgnoredDirectories()` output: NUL-separated paths, of which only the entries ending in `/`
 * (a whole ignored folder) are kept.
 *
 * Why only folders: with `--directory` git lists a folder as one entry only when nothing in it is tracked, so a
 * tracked file inside an ignored folder is never skipped by a watcher that ignores the folder. Individual ignored
 * files (`.DS_Store`, `*.log`) are not worth a rule: they come as separate entries without a trailing slash.
 */

/** The most folders handed to a watcher: more would cost more to match on every event than they save. */
export const MAX_IGNORED_DIRECTORIES = 500;

/**
 * The ignored folders as relative paths without the trailing slash (`dist`, `packages/app/build`), shortest paths
 * first (the outermost folders cover the ones inside them), at most `MAX_IGNORED_DIRECTORIES`.
 */
export function parseIgnoredDirectories(text: string): readonly string[] {
  const folders = text
    .split("\0")
    .filter((entry) => entry.endsWith("/") && entry.length > 1)
    .map((entry) => entry.slice(0, -1));
  // Shortest first, then alphabetical so the result is stable; the cap then drops the deepest ones
  folders.sort((a, b) => a.length - b.length || a.localeCompare(b));
  return folders.slice(0, MAX_IGNORED_DIRECTORIES);
}
