/**
 * The CHANGED FILES pane (design right half of the bottom split): a List/Tree toggle over the same
 * files, +/- counts, status badges and a totals footer. Clicking a file opens VS Code's own diff
 * editor: this pane never renders a diff itself.
 */
import { useState, type ReactElement } from "react";
import {
  buildFileTree,
  fileKindBadgeClass,
  fileKindLetter,
  type FileTreeFolder,
  type FileTreeNode,
} from "../../shared/file-tree.js";
import type { ChangedFileModel, ChangedFilesModel, FileTarget } from "../../shared/service-contract.js";
import { Icon } from "../icons.js";
import type { FilesMode } from "../view-state.js";

export interface ChangedFilesProps {
  readonly files: ChangedFilesModel;
  readonly mode: FilesMode;
  /** Set for a commit's files; `undefined` means working-tree files. */
  readonly commitId: string | undefined;
  onModeChange(mode: FilesMode): void;
  onOpenFile(target: FileTarget): void;
}

export function fileTargetOf(commitId: string | undefined, file: ChangedFileModel): FileTarget {
  return commitId === undefined ? { kind: "worktree", file } : { kind: "commit", commitId, file };
}

function contextOf(target: FileTarget): string {
  return JSON.stringify({
    webviewSection: "files",
    fileTarget: target,
    preventDefaultContextMenuItems: true,
  });
}

function fileTitle(file: ChangedFileModel): string {
  return file.oldPath === undefined ? file.path : `${file.oldPath} → ${file.path}`;
}

function renderCounts(file: ChangedFileModel): ReactElement | undefined {
  // Binary and untracked files report no counts: nothing is shown rather than "0"
  if (file.added === undefined || file.removed === undefined) {
    return undefined;
  }
  return (
    <>
      <span className="text-cap" style={{ color: "var(--success)" }}>
        +{file.added}
      </span>
      <span className="text-cap" style={{ color: "var(--danger)" }}>
        −{file.removed}
      </span>
    </>
  );
}

function renderStagedDot(file: ChangedFileModel): ReactElement | undefined {
  return file.isStaged ? <span className="vsc-staged-dot" title="Staged" /> : undefined;
}

function renderFileRow(
  props: ChangedFilesProps,
  file: ChangedFileModel,
  label: string,
  indent: number | undefined,
): ReactElement {
  const target = fileTargetOf(props.commitId, file);
  const style = indent === undefined ? undefined : { paddingLeft: `${indent}px` };
  return (
    <div
      key={`${file.path}-${file.isStaged}`}
      className="tree-row vsc-clickable"
      style={style}
      title={fileTitle(file)}
      data-testid={`file-${file.path}`}
      data-vscode-context={contextOf(target)}
      onClick={() => props.onOpenFile(target)}
    >
      <Icon name="file" size={16} color="var(--label-3)" />
      <span className="vsc-grow vsc-ellipsis">{label}</span>
      {renderStagedDot(file)}
      {renderCounts(file)}
      <span className={fileKindBadgeClass(file.kind)}>{fileKindLetter(file.kind)}</span>
    </div>
  );
}

function renderFolder(
  folder: FileTreeFolder,
  isOpen: boolean,
  toggle: () => void,
  props: ChangedFilesProps,
): ReactElement {
  return (
    <div key={`folder-${folder.path}`}>
      <div
        className="tree-row vsc-clickable"
        style={{ paddingLeft: "4px", marginTop: "2px" }}
        onClick={toggle}
        role="treeitem"
        aria-expanded={isOpen}
      >
        <Icon name={disclosureIcon(isOpen)} size={11} color="var(--label-3)" />
        <Icon name="folder" size={16} color="var(--label-2)" />
        <span className="text-cap vsc-tree-folder-label">{folder.path}</span>
      </div>
      {renderFolderChildren(folder, isOpen, props)}
    </div>
  );
}

function renderFolderChildren(
  folder: FileTreeFolder,
  isOpen: boolean,
  props: ChangedFilesProps,
): ReactElement | undefined {
  if (!isOpen) {
    return undefined;
  }
  return <>{folder.children.map((child) => renderLeaf(props, child))}</>;
}

function renderLeaf(props: ChangedFilesProps, node: FileTreeNode): ReactElement | undefined {
  // Folders hold only files, so anything else cannot occur here
  if (node.type !== "file") {
    return undefined;
  }
  return renderFileRow(props, node.file, node.name, 26);
}

function disclosureIcon(isOpen: boolean): "chevronDown" | "chevronRight" {
  return isOpen ? "chevronDown" : "chevronRight";
}

function TreeMode(props: ChangedFilesProps): ReactElement {
  const [collapsed, setCollapsed] = useState<ReadonlySet<string>>(new Set());
  const nodes = buildFileTree(props.files.files);
  const toggle = (path: string): void =>
    setCollapsed((previous) => {
      const next = new Set(previous);
      if (next.has(path)) {
        next.delete(path);
      } else {
        next.add(path);
      }
      return next;
    });
  const renderNode = (node: FileTreeNode): ReactElement | undefined => {
    if (node.type === "folder") {
      return renderFolder(node, !collapsed.has(node.path), () => toggle(node.path), props);
    }
    // Root-level files sit at the left edge, without a folder row
    return renderFileRow(props, node.file, node.name, 4);
  };
  return <>{nodes.map(renderNode)}</>;
}

function ListMode(props: ChangedFilesProps): ReactElement {
  return <>{props.files.files.map((file) => renderFileRow(props, file, file.path, undefined))}</>;
}

function renderBody(props: ChangedFilesProps): ReactElement {
  if (props.files.files.length === 0) {
    return (
      <div className="empty-state" style={{ height: "100%" }}>
        <span className="text-sec">No changed files.</span>
      </div>
    );
  }
  return props.mode === "tree" ? <TreeMode {...props} /> : <ListMode {...props} />;
}

function segmentClass(isOn: boolean): string {
  return isOn ? "segmented-item segmented-item-on" : "segmented-item";
}

function renderSummary(count: number): string {
  return count === 1 ? "1 file changed" : `${count} files changed`;
}

export function ChangedFiles(props: ChangedFilesProps): ReactElement {
  const count = props.files.files.length;
  return (
    <div className="vsc-details-right">
      <div className="vsc-files-header">
        <span className="text-header">CHANGED FILES</span>
        <span className="text-cap" style={{ marginLeft: "8px" }}>
          {count}
        </span>
        <div style={{ flex: 1 }} />
        <div className="segmented" style={{ padding: "1px" }} role="group" aria-label="File view">
          <span
            className={segmentClass(props.mode === "list")}
            role="button"
            aria-pressed={props.mode === "list"}
            onClick={() => props.onModeChange("list")}
          >
            <Icon name="list" size={12} />
            List
          </span>
          <span
            className={segmentClass(props.mode === "tree")}
            role="button"
            aria-pressed={props.mode === "tree"}
            onClick={() => props.onModeChange("tree")}
          >
            <Icon name="folder" size={12} />
            Tree
          </span>
        </div>
      </div>
      <div className="vsc-files-body">{renderBody(props)}</div>
      <div className="vsc-files-footer">
        <span className="text-cap">{renderSummary(count)}</span>
        <span className="text-cap">
          <span style={{ color: "var(--success)" }}>+{props.files.totalAdded}</span>{" "}
          <span style={{ color: "var(--danger)" }}>−{props.files.totalRemoved}</span>
        </span>
      </div>
    </div>
  );
}
