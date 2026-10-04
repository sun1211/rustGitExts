/**
 * The File tree tab (desktop `file-tree-tab.tsx`): every file of the selected commit, one folder at a time
 * (`git ls-tree`, loaded when a folder opens). Clicking a file opens it read-only at that revision; the
 * context menu (`webviewSection: files.tree`) opens it, opens the working copy, or copies its path.
 */
import { useEffect, useState, type ReactElement } from "react";
import type { FileTarget, TreeEntryModel } from "../../shared/service-contract.js";
import { Icon } from "../icons.js";
import { useRuntime } from "../runtime.js";
import { describeError } from "./hooks.js";

export interface FileTreeProps {
  readonly commitId: string;
  onOpenFile(target: FileTarget): void;
}

type FolderState =
  | { readonly kind: "loading" }
  | { readonly kind: "ready"; readonly entries: readonly TreeEntryModel[] }
  | { readonly kind: "error"; readonly message: string };

interface TreeContext {
  readonly props: FileTreeProps;
  readonly folders: ReadonlyMap<string, FolderState>;
  readonly open: ReadonlySet<string>;
  toggle(path: string): void;
}

function disclosure(isOpen: boolean): "chevronDown" | "chevronRight" {
  return isOpen ? "chevronDown" : "chevronRight";
}

/**
 * Only entries inside the folder being listed: an answer that names the folder itself (or anything outside it)
 * would otherwise nest that folder in itself forever.
 */
export function isInside(entryPath: string, folder: string): boolean {
  // The root lists top-level names; a folder lists paths one level below it
  if (folder === "") {
    return entryPath.length > 0 && !entryPath.includes("/");
  }
  return entryPath.startsWith(`${folder}/`) && !entryPath.slice(folder.length + 1).includes("/");
}

/** A submodule (a `commit` entry) gets the commit glyph, any other file the file glyph. */
function entryIcon(entry: TreeEntryModel): "commitNode" | "file" {
  return entry.kind === "commit" ? "commitNode" : "file";
}

function renderFolderContent(context: TreeContext, path: string, depth: number): ReactElement | undefined {
  const state = context.folders.get(path);
  if (state === undefined || state.kind === "loading") {
    return (
      <div className="tree-row text-cap" style={{ paddingLeft: `${8 + depth * 16}px` }}>
        <span className="spinner" /> Loading…
      </div>
    );
  }
  if (state.kind === "error") {
    return (
      <div
        className="tree-row text-cap"
        style={{ paddingLeft: `${8 + depth * 16}px`, color: "var(--danger)" }}
      >
        {state.message}
      </div>
    );
  }
  return (
    <>
      {state.entries
        .filter((entry) => isInside(entry.path, path))
        .map((entry) => renderEntry(context, entry, depth))}
    </>
  );
}

function renderOpenFolder(
  context: TreeContext,
  path: string,
  depth: number,
  isOpen: boolean,
): ReactElement | undefined {
  if (!isOpen) {
    return undefined;
  }
  return renderFolderContent(context, path, depth);
}

function renderEntry(context: TreeContext, entry: TreeEntryModel, depth: number): ReactElement {
  const indent = { paddingLeft: `${4 + depth * 16}px` };
  if (entry.kind === "tree") {
    const isOpen = context.open.has(entry.path);
    return (
      <div key={entry.path}>
        <div
          className="tree-row vsc-clickable"
          style={indent}
          role="treeitem"
          aria-expanded={isOpen}
          data-testid={`tree-${entry.path}`}
          onClick={() => context.toggle(entry.path)}
        >
          <Icon name={disclosure(isOpen)} size={11} color="var(--label-3)" />
          <Icon name="folder" size={16} color="var(--label-2)" />
          <span className="vsc-ellipsis">{entry.name}</span>
        </div>
        {renderOpenFolder(context, entry.path, depth + 1, isOpen)}
      </div>
    );
  }
  const target: FileTarget = { kind: "revision", commitId: context.props.commitId, path: entry.path };
  return (
    <div
      key={entry.path}
      className="tree-row vsc-clickable"
      style={{ paddingLeft: `${4 + depth * 16 + 15}px` }}
      role="treeitem"
      title={entry.path}
      data-testid={`tree-${entry.path}`}
      data-vscode-context={JSON.stringify({
        webviewSection: "files.tree",
        fileTarget: target,
        preventDefaultContextMenuItems: true,
      })}
      onClick={() => context.props.onOpenFile(target)}
    >
      <Icon name={entryIcon(entry)} size={16} color="var(--label-3)" />
      <span className="vsc-ellipsis">{entry.name}</span>
    </div>
  );
}

export function FileTree(props: FileTreeProps): ReactElement {
  const { services } = useRuntime();
  const [folders, setFolders] = useState<ReadonlyMap<string, FolderState>>(new Map());
  const [open, setOpen] = useState<ReadonlySet<string>>(new Set());

  const load = (path: string): void => {
    setFolders((previous) => new Map(previous).set(path, { kind: "loading" }));
    void services
      .getTree(props.commitId, path)
      .then((entries) => setFolders((previous) => new Map(previous).set(path, { kind: "ready", entries })))
      .catch((failure: unknown) =>
        setFolders((previous) =>
          new Map(previous).set(path, { kind: "error", message: describeError(failure) }),
        ),
      );
  };

  // Another commit: start again from its root
  useEffect(() => {
    setFolders(new Map());
    setOpen(new Set());
    load("");
  }, [props.commitId]);

  const toggle = (path: string): void => {
    const isOpen = open.has(path);
    const next = new Set(open);
    if (isOpen) {
      next.delete(path);
    } else {
      next.add(path);
      // A folder is read the first time it opens, then kept
      if (!folders.has(path)) {
        load(path);
      }
    }
    setOpen(next);
  };

  return (
    <div
      className="vsc-files-body vsc-file-tree"
      role="tree"
      aria-label="Files of the commit"
      data-testid="file-tree"
    >
      {renderFolderContent({ props, folders, open, toggle }, "", 0)}
    </div>
  );
}
