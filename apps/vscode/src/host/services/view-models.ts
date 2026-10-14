/**
 * Pure builders from core's domain objects to the JSON view models of `shared/service-contract.ts`.
 * No VS Code and no I/O here, so every mapping rule is covered by plain unit tests.
 */
import type { GitItemStatus, GitRef, GitRevision } from "@gitext/core/domain";
import { classifyBranchFamily, type GraphRow } from "@gitext/core/features";
import type { DiffNumstatEntry } from "@gitext/core/git";
import type { CommitDetails, RevisionPage } from "@gitext/core/services";
import type {
  ChangedFileModel,
  ChangedFilesModel,
  CommitDetailModel,
  FileChangeKind,
  GridRefModel,
  GridRowModel,
  RevisionLinkModel,
  RevisionPageModel,
} from "../../shared/service-contract.js";

/** Length of the abbreviated hash shown in the grid and the details header. */
export const SHORT_ID_LENGTH = 7;
export const DETAIL_SHORT_ID_LENGTH = 11;

export function shortId(objectId: string, length = SHORT_ID_LENGTH): string {
  return objectId.slice(0, length);
}

/** `origin/HEAD` is a symbolic alias of another remote branch, not a branch worth showing. */
function isRemoteHeadAlias(ref: GitRef): boolean {
  return ref.kind === "remote" && ref.name.endsWith("/HEAD");
}

/** Maps a core ref to a badge; `undefined` for refs the grid does not show (bisect markers, tag dereferences, remote HEAD). */
export function toGridRef(ref: GitRef, currentBranch: string | undefined): GridRefModel | undefined {
  // A tag's peeled `^{}` entry would draw the same tag twice
  if (ref.isDereference || isRemoteHeadAlias(ref)) {
    return undefined;
  }
  switch (ref.kind) {
    case "head": {
      const family = classifyBranchFamily(ref.name);
      return {
        name: ref.name,
        kind: "local",
        isCurrent: ref.name === currentBranch,
        ...(family === undefined ? {} : { family }),
      };
    }
    case "remote":
      return { name: ref.name, kind: "remote", isCurrent: false };
    case "tag":
      return { name: ref.name, kind: "tag", isCurrent: false };
    case "stash":
      return { name: "stash", kind: "stash", isCurrent: false };
    default:
      return undefined;
  }
}

export function toGridRefs(
  refs: readonly GitRef[],
  currentBranch: string | undefined,
): readonly GridRefModel[] {
  const models: GridRefModel[] = [];
  for (const ref of refs) {
    const model = toGridRef(ref, currentBranch);
    if (model !== undefined) {
      models.push(model);
    }
  }
  // The checked-out branch first (it carries the HEAD badge), then locals, remotes, tags
  const order: Record<GridRefModel["kind"], number> = { local: 1, remote: 2, tag: 3, stash: 4, other: 5 };
  return models.sort(
    (a, b) =>
      Number(b.isCurrent) - Number(a.isCurrent) ||
      order[a.kind] - order[b.kind] ||
      a.name.localeCompare(b.name),
  );
}

/**
 * Groups refs by the commit they point at. `git log` does not decorate revisions with their refs, so the
 * grid joins the ref list on object id. An annotated tag's own object id is the tag object, not a commit:
 * its peeled (`^{}`) entry carries the commit id, so that one is used and the unpeeled entry is dropped.
 */
export function groupRefsByCommit(refs: readonly GitRef[]): ReadonlyMap<string, readonly GitRef[]> {
  const peeled = new Map<string, string>();
  for (const ref of refs) {
    if (ref.isDereference) {
      peeled.set(ref.completeName.replace(/\^\{\}$/, ""), ref.objectId);
    }
  }
  const grouped = new Map<string, GitRef[]>();
  for (const ref of refs) {
    if (ref.isDereference) {
      continue;
    }
    const commitId = ref.kind === "tag" ? (peeled.get(ref.completeName) ?? ref.objectId) : ref.objectId;
    grouped.set(commitId, [...(grouped.get(commitId) ?? []), ref]);
  }
  return grouped;
}

export type RefsByCommit = ReadonlyMap<string, readonly GitRef[]>;

export function toGridRow(
  revision: GitRevision,
  graph: GraphRow | undefined,
  currentBranch: string | undefined,
  refsByCommit: RefsByCommit,
): GridRowModel {
  return {
    id: revision.objectId,
    shortId: shortId(revision.objectId),
    subject: revision.subject,
    author: revision.author ?? "",
    authorEmail: revision.authorEmail ?? "",
    authorUnixTime: revision.authorUnixTime,
    refs: toGridRefs([...revision.refs, ...(refsByCommit.get(revision.objectId) ?? [])], currentBranch),
    parentIds: revision.parentIds ?? [],
    graph,
    bodyPreview: bodyPreviewOf(revision),
    bodyTruncated: revision.isBodyTruncated === true,
    committer: revision.committer ?? "",
    commitUnixTime: revision.commitUnixTime,
  };
}

/** The message after its subject line, for the hover card (the page already trimmed bodies to a preview). */
export function bodyPreviewOf(revision: GitRevision): string {
  if (revision.body === undefined) {
    return "";
  }
  return splitMessage(revision.body).body;
}

/**
 * Rows plus the layout of a core `RevisionPage`; `pageSize` decides `hasMore`. `withGraph: false` (the reflog,
 * whose entries are not one history) leaves every row without lanes, as the desktop does.
 */
export function toRevisionPageModel(
  page: RevisionPage,
  currentBranch: string | undefined,
  pageSize: number,
  refsByCommit: RefsByCommit,
  withGraph = true,
): RevisionPageModel {
  const rows = page.revisions.map((revision, index) =>
    toGridRow(revision, withGraph ? page.graph[index] : undefined, currentBranch, refsByCommit),
  );
  // An incremental page holds only the rows after the `reused` ones the webview keeps
  const reused = page.reused ?? 0;
  return {
    rows,
    hasMore: reused + page.revisions.length >= pageSize,
    headId: page.headId,
    ...(page.token === undefined ? {} : { token: page.token }),
    ...(reused > 0 ? { reused } : {}),
  };
}

export function toChangeKind(item: GitItemStatus): FileChangeKind {
  if (item.isUnmerged) {
    return "unmerged";
  }
  // Untracked: new in the working tree and never added to the index
  if (item.isNew && !item.isTracked) {
    return "untracked";
  }
  if (item.isNew) {
    return "added";
  }
  if (item.isDeleted) {
    return "deleted";
  }
  if (item.isRenamed) {
    return "renamed";
  }
  if (item.isCopied) {
    return "copied";
  }
  return "modified";
}

/** Joins a changed-file list with `--numstat` counts by path and sums the totals. */
export function toChangedFiles(
  items: readonly GitItemStatus[],
  stats: readonly DiffNumstatEntry[],
): ChangedFilesModel {
  const statByPath = new Map(stats.map((stat) => [stat.path, stat]));
  let totalAdded = 0;
  let totalRemoved = 0;
  const files: ChangedFileModel[] = items
    .filter((item) => !item.isStatusOnly)
    .map((item) => {
      const stat = statByPath.get(item.name);
      // Binary files report no counts (`-`): shown without numbers and left out of the totals
      totalAdded += stat?.added ?? 0;
      totalRemoved += stat?.removed ?? 0;
      return {
        path: item.name,
        oldPath: item.oldName,
        kind: toChangeKind(item),
        added: stat?.added,
        removed: stat?.removed,
        isStaged: item.staged === "index",
      };
    });
  return { files, totalAdded, totalRemoved };
}

/** First line of a message is the subject, the rest (trimmed) the body. */
export function splitMessage(message: string): { readonly subject: string; readonly body: string } {
  const newline = message.indexOf("\n");
  if (newline === -1) {
    return { subject: message.trim(), body: "" };
  }
  return { subject: message.slice(0, newline).trim(), body: message.slice(newline + 1).trim() };
}

export interface CommitDetailExtras {
  readonly links: readonly RevisionLinkModel[];
  readonly parentIndex: number;
}

export function toCommitDetail(
  details: CommitDetails,
  files: ChangedFilesModel,
  currentBranch: string | undefined,
  extras: CommitDetailExtras = { links: [], parentIndex: 0 },
): CommitDetailModel | undefined {
  const revision = details.revision;
  if (revision === undefined) {
    return undefined;
  }
  const { subject, body } = splitMessage(revision.body ?? revision.subject);
  const containedIn: GridRefModel[] = [
    ...details.localBranches.map((name): GridRefModel => {
      const family = classifyBranchFamily(name);
      return {
        name,
        kind: "local",
        isCurrent: name === currentBranch,
        ...(family === undefined ? {} : { family }),
      };
    }),
    ...details.remoteBranches.map((name): GridRefModel => ({ name, kind: "remote", isCurrent: false })),
    ...details.tags.map((name): GridRefModel => ({ name, kind: "tag", isCurrent: false })),
  ];
  return {
    id: revision.objectId,
    shortId: shortId(revision.objectId, DETAIL_SHORT_ID_LENGTH),
    authorName: revision.author ?? "",
    authorEmail: revision.authorEmail ?? "",
    authorUnixTime: revision.authorUnixTime,
    committerName: revision.committer ?? "",
    committerEmail: revision.committerEmail ?? "",
    committerUnixTime: revision.commitUnixTime,
    parents: (revision.parentIds ?? []).map((id) => ({ id, shortId: shortId(id) })),
    subject: subject.length > 0 ? subject : revision.subject,
    body,
    containedIn,
    notes: revision.notes?.trim() ?? "",
    describe: details.describe,
    links: extras.links,
    parentIndex: extras.parentIndex,
    files,
  };
}
