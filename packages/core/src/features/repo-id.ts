/**
 * Comparing repository ids. A repository's id is its working directory as the app first spelled it, and the
 * renderer holds that same string; this makes the comparison tolerant of a trailing separator
 * (`/work/repo` vs `/work/repo/`), the one difference two spellings of the same folder reliably have.
 * Symlinks are NOT resolved: that needs the file system, which neither core nor the renderer may touch.
 */

/** `id` without trailing path separators (a bare root such as `/` or `C:\` is kept as it is). */
export function normalizeRepoId(id: string): string {
  let end = id.length;
  // Stop at 1 so "/" stays "/", and never strip the separator of a drive root ("C:\")
  while (end > 1 && (id[end - 1] === "/" || id[end - 1] === "\\") && !(end === 3 && id[1] === ":")) {
    end -= 1;
  }
  return id.slice(0, end);
}

/** True when both ids name the same repository (ignoring a trailing separator). */
export function isSameRepoId(a: string, b: string): boolean {
  return normalizeRepoId(a) === normalizeRepoId(b);
}
