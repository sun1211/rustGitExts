// Counterpart of apps/desktop/src/main/service-map.ts (ported per I5 @ 91672f7, reduced to what the Browse
// webview needs and without the Electron-only methods). The commit-file range logic (parent diff with the
// empty-tree fallback for a root commit) is kept in step with desktop's `getCommitFiles`/`getDiffStat`.
/**
 * Implements `VsCodeServices` (the webview's whole API) on top of the active `RepositorySession`.
 * Reads go straight to core services; every write is a `gitext.*` command run by the command layer, so
 * the webview can never reach git directly (CLAUDE.md rule 2).
 */
import type { RevisionFilter } from "@gitext/core/features";
import type { GitItemStatus, GitRevision, ObjectId } from "@gitext/core/domain";
import type { DiffNumstatEntry } from "@gitext/core/git";
import type { RepositorySession } from "@gitext/core/services";
import type {
  BranchOptionModel,
  BrowseStateModel,
  ChangedFilesModel,
  CommitDetailModel,
  FileTarget,
  RevisionPageModel,
  RevisionRequest,
  VsCodeServices,
} from "../../shared/service-contract.js";
import { isAllowedWebviewCommand, isObjectIdLike } from "../../shared/service-contract.js";
import {
  groupRefsByCommit,
  toChangedFiles,
  toCommitDetail,
  toFlatRevisionPageModel,
  toRevisionPageModel,
  type RefsByCommit,
} from "./view-models.js";
import { classifyBranchFamily } from "@gitext/core/features";

/** The well-known empty-tree object id: diffing against it lists every file of a root commit. */
const EMPTY_TREE_OBJECT_ID = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

export interface BrowseServicesDeps {
  getSession(): RepositorySession | undefined;
  getState(): Promise<BrowseStateModel>;
  selectRepository(path: string): void;
  openFile(session: RepositorySession, target: FileTarget): Promise<void>;
  executeCommand(commandId: string, args: readonly unknown[]): Promise<void>;
}

function requireSession(deps: BrowseServicesDeps): RepositorySession {
  const session = deps.getSession();
  if (session === undefined) {
    throw new Error("No repository is open.");
  }
  return session;
}

/** Changed files and `--numstat` counts of a commit against its first parent (or the empty tree for a root commit). */
async function commitChanges(session: RepositorySession, id: string): Promise<ChangedFilesModel> {
  const repository = session.repository;
  const load = async (
    from: string,
  ): Promise<{ items: readonly GitItemStatus[]; stats: readonly DiffNumstatEntry[] }> => {
    const [items, stats] = await Promise.all([
      repository.getChangedFiles({ fromRevision: from, toRevision: id }),
      repository.getDiffStat({ fromRevision: from, toRevision: id }),
    ]);
    return { items, stats };
  };
  try {
    const { items, stats } = await load(`${id}^`);
    return toChangedFiles(items, stats);
  } catch {
    // A root commit has no parent: compare with the empty tree instead
    const { items, stats } = await load(EMPTY_TREE_OBJECT_ID);
    return toChangedFiles(items, stats);
  }
}

/**
 * Working-tree changes for the "Uncommitted changes" row. A file changed both in the index and in the
 * working tree appears once (the working-tree entry wins); a staged-only file is marked staged.
 */
export async function workingChanges(session: RepositorySession): Promise<ChangedFilesModel> {
  const snapshot = await session.status.refresh(true);
  const visible = snapshot.files.filter((file) => !file.isIgnored && !file.isStatusOnly);
  const byPath = new Map<string, GitItemStatus>();
  for (const file of visible) {
    const existing = byPath.get(file.name);
    // Prefer the working-tree entry: it is what the next `git add` would act on
    if (existing === undefined || existing.staged === "index") {
      byPath.set(file.name, file);
    }
  }
  const [unstaged, staged] = await Promise.all([
    session.repository.getDiffStat({}).catch((): readonly DiffNumstatEntry[] => []),
    session.repository.getDiffStat({ staged: true }).catch((): readonly DiffNumstatEntry[] => []),
  ]);
  const merged = new Map<string, DiffNumstatEntry>();
  for (const stat of [...staged, ...unstaged]) {
    const previous = merged.get(stat.path);
    merged.set(stat.path, {
      path: stat.path,
      oldPath: stat.oldPath,
      added: stat.added === undefined ? previous?.added : (previous?.added ?? 0) + stat.added,
      removed: stat.removed === undefined ? previous?.removed : (previous?.removed ?? 0) + stat.removed,
    });
  }
  return toChangedFiles(
    [...byPath.values()].sort((a, b) => a.name.localeCompare(b.name)),
    [...merged.values()],
  );
}

function revisionTime(revision: GitRevision): number {
  return revision.commitUnixTime;
}

/** Text filter: commits whose message or author matches (two git queries, merged), plus an exact revision such as a hash. */
async function filteredRevisions(
  session: RepositorySession,
  request: RevisionRequest,
  base: RevisionFilter,
  currentBranch: string | undefined,
  refsByCommit: RefsByCommit,
): Promise<RevisionPageModel> {
  const text = request.text.trim();
  const [byMessage, byAuthor, exact] = await Promise.all([
    session.revisions.getRevisions({ ...base, messagePattern: text }),
    session.revisions.getRevisions({ ...base, author: text }),
    // A hash (or any rev expression) is looked up directly: `--grep` never matches ids
    session.info.resolveRevision(text),
  ]);
  const found = new Map<string, GitRevision>();
  for (const revision of [...(byMessage?.revisions ?? []), ...(byAuthor?.revisions ?? [])]) {
    found.set(revision.objectId, revision);
  }
  if (exact !== undefined && !found.has(exact)) {
    const commit = await session.info.getCommitDetails(exact);
    if (commit.revision !== undefined) {
      found.set(exact, commit.revision);
    }
  }
  const sorted = [...found.values()].sort((a, b) => revisionTime(b) - revisionTime(a));
  const headId = byMessage?.headId ?? byAuthor?.headId;
  const page = sorted.slice(0, request.maxCount);
  return toFlatRevisionPageModel(page, currentBranch, headId, sorted.length > request.maxCount, refsByCommit);
}

export function createBrowseServices(deps: BrowseServicesDeps): VsCodeServices {
  return {
    getState: () => deps.getState(),

    async getRevisions(request: RevisionRequest): Promise<RevisionPageModel> {
      const session = requireSession(deps);
      const [currentBranch, refs] = await Promise.all([
        session.repository.getCurrentBranch().catch(() => undefined),
        session.refs.getRefs(),
      ]);
      const refsByCommit = groupRefsByCommit(refs);
      const base: RevisionFilter = {
        allBranches: request.allBranches,
        ...(request.firstParentOnly ? { firstParentOnly: true } : {}),
        ...(request.hideMerges ? { showMerges: false } : {}),
        maxCount: request.maxCount,
        // The grid only needs subjects and a short preview of bodies
        previewBodies: true,
      };
      if (request.text.trim().length > 0) {
        return filteredRevisions(session, request, base, currentBranch, refsByCommit);
      }
      const page = await session.revisions.getRevisions(base);
      // `undefined` means a newer request superseded this one: report an empty page, the newer answer wins
      if (page === undefined) {
        return { rows: [], hasMore: false, maxLanes: 1, headId: undefined };
      }
      return toRevisionPageModel(page, currentBranch, request.maxCount, refsByCommit);
    },

    async getCommit(id: string): Promise<CommitDetailModel> {
      // An id from the webview is spliced into git arguments (`<id>^`): only hex ids are accepted
      if (!isObjectIdLike(id)) {
        throw new Error("Not a commit id.");
      }
      const session = requireSession(deps);
      const [details, files, branch] = await Promise.all([
        session.info.getCommitDetails(id as ObjectId),
        commitChanges(session, id),
        session.repository.getCurrentBranch().catch(() => undefined),
      ]);
      const model = toCommitDetail(details, files, branch);
      if (model === undefined) {
        throw new Error(`Commit ${id.slice(0, 7)} was not found.`);
      }
      return model;
    },

    getWorkingChanges: () => workingChanges(requireSession(deps)),

    async getBranches(): Promise<readonly BranchOptionModel[]> {
      const session = requireSession(deps);
      const [locals, remotes, current] = await Promise.all([
        session.refs.getBranches(),
        session.refs.getRemoteBranches(),
        session.repository.getCurrentBranch().catch(() => undefined),
      ]);
      const localOptions = locals.map((ref): BranchOptionModel => {
        const family = classifyBranchFamily(ref.name);
        return {
          name: ref.name,
          isCurrent: ref.name === current,
          isRemote: false,
          ...(family === undefined ? {} : { family }),
        };
      });
      const remoteOptions = remotes
        .filter((ref) => !ref.name.endsWith("/HEAD"))
        .map((ref): BranchOptionModel => ({ name: ref.name, isCurrent: false, isRemote: true }));
      return [...localOptions, ...remoteOptions];
    },

    async selectRepository(path: string): Promise<void> {
      deps.selectRepository(path);
    },

    async openFile(target: FileTarget): Promise<void> {
      await deps.openFile(requireSession(deps), target);
    },

    async runCommand(commandId: string, ...args: readonly unknown[]): Promise<void> {
      // The webview is sandboxed but not trusted: it may only run this extension's own commands
      if (!isAllowedWebviewCommand(commandId)) {
        throw new Error(`Refusing to run "${commandId}": only gitext.* commands may be run from a webview.`);
      }
      await deps.executeCommand(commandId, args);
    },
  };
}
