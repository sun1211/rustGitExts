/** Groups a flat changed-file list by folder for the "Tree" mode of the CHANGED FILES pane. */
import type { ChangedFileModel } from "./service-contract.js";

export type FileTreeNode = FileTreeFolder | FileTreeLeaf;

export interface FileTreeFolder {
  readonly type: "folder";
  /** Full folder path (`src/auth`), shown as the folder label like the design does. */
  readonly path: string;
  readonly children: readonly FileTreeNode[];
}

export interface FileTreeLeaf {
  readonly type: "file";
  /** File name without its folder. */
  readonly name: string;
  readonly file: ChangedFileModel;
}

function folderOf(path: string): string {
  const slash = path.lastIndexOf("/");
  return slash === -1 ? "" : path.slice(0, slash);
}

function baseNameOf(path: string): string {
  const slash = path.lastIndexOf("/");
  return slash === -1 ? path : path.slice(slash + 1);
}

/**
 * One folder node per distinct directory (full path as label, as in the design: `src/auth`,
 * `src/routes`), folders sorted by path, files inside sorted by name. Root-level files come first
 * and are not wrapped in a folder.
 */
export function buildFileTree(files: readonly ChangedFileModel[]): readonly FileTreeNode[] {
  const byFolder = new Map<string, FileTreeLeaf[]>();
  for (const file of files) {
    const folder = folderOf(file.path);
    const leaves = byFolder.get(folder) ?? [];
    leaves.push({ type: "file", name: baseNameOf(file.path), file });
    byFolder.set(folder, leaves);
  }
  const nodes: FileTreeNode[] = [];
  const rootLeaves = byFolder.get("");
  if (rootLeaves !== undefined) {
    nodes.push(...sortLeaves(rootLeaves));
  }
  const folders = [...byFolder.keys()].filter((folder) => folder !== "").sort((a, b) => a.localeCompare(b));
  for (const folder of folders) {
    nodes.push({ type: "folder", path: folder, children: sortLeaves(byFolder.get(folder) ?? []) });
  }
  return nodes;
}

function sortLeaves(leaves: readonly FileTreeLeaf[]): readonly FileTreeLeaf[] {
  return [...leaves].sort((a, b) => a.name.localeCompare(b.name));
}

/** Status badge letter used by the design (`M` modified, `A` added...). */
export function fileKindLetter(kind: ChangedFileModel["kind"]): string {
  switch (kind) {
    case "added":
      return "A";
    case "deleted":
      return "D";
    case "renamed":
      return "R";
    case "copied":
      return "C";
    case "unmerged":
      return "U";
    case "untracked":
      return "?";
    case "modified":
      return "M";
  }
}

/** Badge color class from the design (`badge-success|warning|danger`). */
export function fileKindBadgeClass(kind: ChangedFileModel["kind"]): string {
  switch (kind) {
    case "added":
    case "untracked":
    case "copied":
      return "badge badge-success";
    case "deleted":
    case "unmerged":
      return "badge badge-danger";
    case "renamed":
    case "modified":
      return "badge badge-warning";
  }
}
