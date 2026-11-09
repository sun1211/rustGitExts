/**
 * Decides what the native diff editor shows for a changed file (V2-03). Pure: the VS Code binding
 * (`file-opener.ts`) turns each side into a real `Uri`. Both sides of a commit diff are `gitext:`
 * documents so they open read-only; a working-tree side is the real file so it stays editable.
 */
import { isObjectIdLike, isSafeRelativePath, type FileTarget } from "../../shared/service-contract.js";
import { EMPTY_REF, parseGitextUri } from "./uri-codec.js";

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

/** The paths and commit ids a target names (each must pass the safety checks). */
function partsOf(target: FileTarget): { readonly paths: readonly string[]; readonly ids: readonly string[] } {
  switch (target.kind) {
    case "revision":
      return { paths: [target.path], ids: [target.commitId] };
    case "commit":
      return {
        paths: filePaths(target.file),
        ids: [target.commitId, ...(target.parentId === undefined ? [] : [target.parentId])],
      };
    case "range":
      return { paths: filePaths(target.file), ids: [target.fromId, target.toId] };
    case "worktree":
      return { paths: filePaths(target.file), ids: [] };
  }
}

function filePaths(file: { readonly path: string; readonly oldPath: string | undefined }): readonly string[] {
  return [file.path, ...(file.oldPath === undefined ? [] : [file.oldPath])];
}

/** Throws for a target whose commit ids or paths could escape what a diff may show (the webview is not trusted). */
export function assertSafeTarget(target: FileTarget): void {
  const { paths, ids } = partsOf(target);
  if (!paths.every(isSafeRelativePath)) {
    throw new Error("Refusing to open a path outside the repository.");
  }
  if (!ids.every(isObjectIdLike)) {
    throw new Error("Refusing to open a file at something that is not a commit id.");
  }
}

/** Both sides of a change between revision `before` and revision `after` (a missing side is empty). */
function betweenRevisions(
  file: { readonly path: string; readonly oldPath: string | undefined; readonly kind: string },
  before: string,
  after: string,
  title: string,
): DiffPlan {
  const left: DiffSide = { kind: "git", ref: before, path: file.oldPath ?? file.path };
  const right: DiffSide = { kind: "git", ref: after, path: file.path };
  if (file.kind === "added" || file.kind === "untracked") {
    return { left: { kind: "empty" }, right, title };
  }
  if (file.kind === "deleted") {
    return { left, right: { kind: "empty" }, title };
  }
  return { left, right, title };
}

/** Where the editor title's "Open File" button goes from a `gitext:` document. */
export type WorkingCopyPlan =
  /** The file at `path` (relative, already checked safe) in the working tree of the repository at `repo`. */
  | { readonly kind: "open"; readonly repo: string; readonly path: string }
  /** The document is the empty side of a diff (the commit deleted the file): there is no copy to go to. */
  | { readonly kind: "empty-side" }
  /** Not a document GitExt made (a hand-typed `gitext:` URI): nothing to navigate to. */
  | { readonly kind: "unsupported" };

/**
 * What "Open File" does for the `gitext:` document an editor shows. The repository comes from the URI, not from the
 * active repository, so the button still works after the user switched repositories with the diff left open.
 */
export function planWorkingCopy(uriPath: string, uriQuery: string): WorkingCopyPlan {
  const parts = parseGitextUri(uriPath, uriQuery);
  if (parts === undefined) {
    return { kind: "unsupported" };
  }
  // The deleted side of a diff is `gitext:/empty?ref=empty`; its path is a placeholder, never a real file
  if (parts.ref === EMPTY_REF) {
    return { kind: "empty-side" };
  }
  // The URI can be hand-made, so the path is checked like any webview-supplied one before it is joined to the repo
  if (!isSafeRelativePath(parts.path)) {
    throw new Error("Refusing to open a path outside the repository.");
  }
  return { kind: "open", repo: parts.repo, path: parts.path };
}

/** The file of a `revision` target, opened read-only (the File tree tab): no diff, one side. */
export function planRevisionFile(target: FileTarget & { readonly kind: "revision" }): DiffSide {
  assertSafeTarget(target);
  return { kind: "git", ref: target.commitId, path: target.path };
}

export function planDiff(target: FileTarget): DiffPlan {
  assertSafeTarget(target);
  if (target.kind === "revision") {
    throw new Error("A file of the tree has no diff; open it instead.");
  }
  const file = target.file;
  const name = baseName(file.path);
  if (target.kind === "range") {
    const title = `${name} (${target.fromId.slice(0, 7)} ↔ ${target.toId.slice(0, 7)})`;
    return betweenRevisions(file, target.fromId, target.toId, title);
  }
  if (target.kind === "commit") {
    const id = target.commitId;
    const short = id.slice(0, 7);
    // A merge commit viewed against another parent than the first
    const before = target.parentId ?? `${id}^`;
    const beforeLabel = target.parentId === undefined ? `${short}^` : target.parentId.slice(0, 7);
    return betweenRevisions(file, before, id, `${name} (${beforeLabel} ↔ ${short})`);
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
