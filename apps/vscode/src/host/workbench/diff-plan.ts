/**
 * Decides what the native diff editor shows for a changed file (V2-03). Pure: the VS Code binding
 * (`file-opener.ts`) turns each side into a real `Uri`. Both sides of a commit diff are `gitext:`
 * documents so they open read-only; a working-tree side is the real file so it stays editable.
 */
import { isObjectIdLike, isSafeRelativePath, type FileTarget } from "../../shared/service-contract.js";

export type DiffSide =
  | { readonly kind: "empty" }
  /** The file at a git revision (`<sha>`, `<sha>^`) or in the index (`:0`). */
  | { readonly kind: "git"; readonly ref: string; readonly path: string }
  /** The real file in the working tree. */
  | { readonly kind: "file"; readonly path: string };

export interface DiffPlan {
  readonly left: DiffSide;
  readonly right: DiffSide;
  readonly title: string;
}

/** The ref git understands for "the index version of this path". */
export const INDEX_REF = ":0";

function baseName(path: string): string {
  const slash = path.lastIndexOf("/");
  return slash === -1 ? path : path.slice(slash + 1);
}

/** Throws for a target whose commit id or paths could escape what a diff may show (the webview is not trusted). */
export function assertSafeTarget(target: FileTarget): void {
  const paths = [target.file.path, ...(target.file.oldPath === undefined ? [] : [target.file.oldPath])];
  if (!paths.every(isSafeRelativePath)) {
    throw new Error("Refusing to open a path outside the repository.");
  }
  if (target.kind === "commit" && !isObjectIdLike(target.commitId)) {
    throw new Error("Refusing to open a file at something that is not a commit id.");
  }
}

export function planDiff(target: FileTarget): DiffPlan {
  assertSafeTarget(target);
  const file = target.file;
  const name = baseName(file.path);
  if (target.kind === "commit") {
    const id = target.commitId;
    const short = id.slice(0, 7);
    const title = `${name} (${short}^ ↔ ${short})`;
    const before: DiffSide = { kind: "git", ref: `${id}^`, path: file.oldPath ?? file.path };
    const after: DiffSide = { kind: "git", ref: id, path: file.path };
    if (file.kind === "added" || file.kind === "untracked") {
      return { left: { kind: "empty" }, right: after, title };
    }
    if (file.kind === "deleted") {
      return { left: before, right: { kind: "empty" }, title };
    }
    return { left: before, right: after, title };
  }
  // Working tree. A change that is staged only compares HEAD with the index
  if (file.isStaged) {
    const left: DiffSide =
      file.kind === "added"
        ? { kind: "empty" }
        : { kind: "git", ref: "HEAD", path: file.oldPath ?? file.path };
    const right: DiffSide =
      file.kind === "deleted" ? { kind: "empty" } : { kind: "git", ref: INDEX_REF, path: file.path };
    return { left, right, title: `${name} (HEAD ↔ Index)` };
  }
  // Unstaged: the index (or nothing for an untracked file) against the file on disk
  const left: DiffSide =
    file.kind === "untracked" ? { kind: "empty" } : { kind: "git", ref: INDEX_REF, path: file.path };
  const right: DiffSide = file.kind === "deleted" ? { kind: "empty" } : { kind: "file", path: file.path };
  return { left, right, title: `${name} (Index ↔ Working Tree)` };
}
