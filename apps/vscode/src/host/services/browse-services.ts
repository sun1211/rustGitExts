// Counterpart of apps/desktop/src/main/service-map.ts (ported per I5 @ 91672f7, reduced to what the Browse
// webview needs and without the Electron-only methods). The commit-file range logic (parent diff with the
// empty-tree fallback for a root commit) is kept in step with desktop's `getCommitFiles`/`getDiffStat`.
/**
 * Implements `VsCodeServices` (the webview's whole API) on top of the active `RepositorySession`.
 * Reads go straight to core services; every write is a `gitext.*` command run by the command layer, so
 * the webview can never reach git directly (CLAUDE.md rule 2).
 */
import type { GitItemStatus, GitRef, ObjectId } from "@gitext/core/domain";
import {
  classifyBranchFamily,
  emptySearchResponse,
  findRevisionLinks,
  LINK_DEFINITIONS_SETTING_KEY,
  nonRelativeDimmingOf,
  normalizeSearchRequest,
  parseLinkDefinitions,
  type AppSettings,
} from "@gitext/core/features";
import type { DiffNumstatEntry } from "@gitext/core/git";
import type { RepositorySession, RevisionPageBase } from "@gitext/core/services";
import type {
  AppearanceModel,
  BranchOptionModel,
  BrowseStateModel,
  ChangedFilesModel,
  CommitDetailModel,
  FileTarget,
  RevisionLinkModel,
  RevisionPageBaseModel,
  RevisionPageModel,
  RevisionRequest,
  SearchRequestModel,
  SearchResponseModel,
  TreeEntryModel,
  VsCodeServices,
} from "../../shared/service-contract.js";
import {
  DEFAULT_APPEARANCE,
  isAllowedWebviewCommand,
  isObjectIdLike,
  isSafeRelativePath,
  isWebLink,
} from "../../shared/service-contract.js";
import { historyLimit, toLocateFilter, toRevisionFilter } from "./revision-request.js";
import { groupRefsByCommit, toChangedFiles, toCommitDetail, toRevisionPageModel } from "./view-models.js";

/** The well-known empty-tree object id: diffing against it lists every file of a root commit. */
const EMPTY_TREE_OBJECT_ID = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

export interface BrowseServicesDeps {
  getSession(): RepositorySession | undefined;
  getState(): Promise<BrowseStateModel>;
  selectRepository(path: string): void;
  openFile(session: RepositorySession, target: FileTarget): Promise<void>;
  executeCommand(commandId: string, args: readonly unknown[]): Promise<void>;
  /** GitExt's own settings (core `SettingsService`): colors, date format, revision links. */
  getSettings(): AppSettings | undefined;
  /** Remembers the grid's selection for palette commands and keybindings. */
  setSelection(ids: readonly string[]): void;
  openExternal(url: string): Promise<void>;
}

function requireSession(deps: BrowseServicesDeps): RepositorySession {
  const session = deps.getSession();
  if (session === undefined) {
    throw new Error("No repository is open.");
  }
  return session;
}

/** Changed files and `--numstat` counts between two revisions. */
async function changesBetween(
  session: RepositorySession,
  from: string,
  to: string,
): Promise<ChangedFilesModel> {
  const [items, stats] = await Promise.all([
    session.repository.getChangedFiles({ fromRevision: from, toRevision: to }),
    session.repository.getDiffStat({ fromRevision: from, toRevision: to }),
  ]);
  return toChangedFiles(items, stats);
}

/**
 * Changed files of a commit against its first parent (or `parent`, a merge commit's other side), or against the
 * empty tree for a root commit.
 */
async function commitChanges(
  session: RepositorySession,
  id: string,
  parent?: string,
): Promise<ChangedFilesModel> {
  if (parent !== undefined) {
    return changesBetween(session, parent, id);
  }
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
 * Working-tree changes for the two working rows: every status entry, so a file changed both in the index and
 * in the working tree appears twice (once staged, once not), as the desktop's "Staged changes" and
 * "Uncommitted changes" rows list it. Each entry carries the line counts of its own side.
 */
export async function workingChanges(session: RepositorySession): Promise<ChangedFilesModel> {
  const snapshot = await session.status.refresh(true);
  const visible = snapshot.files
    .filter((file) => !file.isIgnored && !file.isStatusOnly)
    .sort(
      (a, b) => a.name.localeCompare(b.name) || Number(a.staged === "index") - Number(b.staged === "index"),
    );
  const [unstaged, staged] = await Promise.all([
    session.repository.getDiffStat({}).catch((): readonly DiffNumstatEntry[] => []),
    session.repository.getDiffStat({ staged: true }).catch((): readonly DiffNumstatEntry[] => []),
  ]);
  const stagedModel = toChangedFiles(
    visible.filter((file) => file.staged === "index"),
    staged,
  );
  const unstagedModel = toChangedFiles(
    visible.filter((file) => file.staged !== "index"),
    unstaged,
  );
  const files = [...stagedModel.files, ...unstagedModel.files].sort(
    (a, b) => a.path.localeCompare(b.path) || Number(b.isStaged) - Number(a.isStaged),
  );
  return {
    files,
    totalAdded: stagedModel.totalAdded + unstagedModel.totalAdded,
    totalRemoved: stagedModel.totalRemoved + unstagedModel.totalRemoved,
  };
}

/** Deepest history `locateRevision` reads (ids only): the webview asks for at most a few pages past what it has. */
const MAX_LOCATE_LIMIT = 50_000;

/** The refs the rows of a page were labeled with, by page token (see `getRevisions`). */
interface PageRefs {
  readonly token: string;
  readonly refsKey: string;
}

/**
 * Everything a row's ref badges are built from. Core reuses rows by comparing commits and lanes, which
 * do not include the refs the host joins in: a page whose refs changed since (a new tag, a checkout)
 * must be sent whole, or the webview would keep the old badges on the rows it reuses.
 */
function refsKeyOf(refs: readonly GitRef[], currentBranch: string | undefined): string {
  return `${currentBranch ?? ""}\n${refs.map((ref) => `${ref.completeName} ${ref.objectId}`).join("\n")}`;
}

/**
 * The webview's base, if well-formed (it comes from the webview, which is not trusted). Checked as unknown data:
 * webview messages travel as JSON, so a base the webview left `undefined` arrives here as `null`.
 */
function toPageBase(base: unknown): RevisionPageBase | undefined {
  if (typeof base !== "object" || base === null) {
    return undefined;
  }
  const { token, count } = base as { readonly token?: unknown; readonly count?: unknown };
  if (typeof token !== "string" || typeof count !== "number" || !Number.isInteger(count) || count < 0) {
    return undefined;
  }
  return { token, count };
}

export function createBrowseServices(deps: BrowseServicesDeps): VsCodeServices {
  let lastPageRefs: PageRefs | undefined;
  return {
    getState: () => deps.getState(),

    async getRevisions(request: RevisionRequest, base?: RevisionPageBaseModel): Promise<RevisionPageModel> {
      const session = requireSession(deps);
      // Validated before any git runs: a bad branch or path filter is reported, not passed on
      const filter = toRevisionFilter(request);
      const [currentBranch, refs] = await Promise.all([
        session.repository.getCurrentBranch().catch(() => undefined),
        session.refs.getRefs(),
      ]);
      // The webview's rows may be reused only while they were labeled with the same refs as now
      const refsKey = refsKeyOf(refs, currentBranch);
      const pageBase = toPageBase(base);
      const usableBase =
        pageBase !== undefined && lastPageRefs?.token === pageBase.token && lastPageRefs.refsKey === refsKey
          ? pageBase
          : undefined;
      const page = await session.revisions.getRevisions(filter, undefined, { base: usableBase });
      // `undefined` means a newer request superseded this one: report an empty page, the newer answer wins
      if (page === undefined) {
        return { rows: [], hasMore: false, headId: undefined };
      }
      if (page.token !== undefined) {
        lastPageRefs = { token: page.token, refsKey };
      }
      // One query whatever the filter, so the graph (and the active-branch dimming) survives filtering, as the
      // desktop; only the reflog has no graph, its entries are not one history
      const model = toRevisionPageModel(
        page,
        currentBranch,
        request.maxCount,
        groupRefsByCommit(refs),
        !request.reflog,
      );
      // The advanced limit caps the history itself: once it is reached there is nothing more to page in
      const limit = historyLimit(request);
      const total = (model.reused ?? 0) + model.rows.length;
      return limit !== undefined && total >= limit ? { ...model, hasMore: false } : model;
    },

    async searchCommits(request: SearchRequestModel): Promise<SearchResponseModel> {
      const session = requireSession(deps);
      // The request comes from the webview (not trusted): rebuilt field by field, never passed on as received
      const response = await session.search.search(normalizeSearchRequest(request));
      return response ?? emptySearchResponse();
    },

    async locateRevision(
      request: RevisionRequest,
      id: string,
      searchLimit: number,
    ): Promise<number | undefined> {
      // Both come from the webview: only a hex id, and a bounded positive depth
      if (!isObjectIdLike(id) || !Number.isInteger(searchLimit) || searchLimit <= 0) {
        return undefined;
      }
      const session = requireSession(deps);
      return session.revisions.locate(
        toLocateFilter(request),
        id as ObjectId,
        Math.min(searchLimit, MAX_LOCATE_LIMIT),
      );
    },

    async getCommit(id: string, parentIndex = 0): Promise<CommitDetailModel> {
      // An id from the webview is spliced into git arguments (`<id>^`): only hex ids are accepted
      if (!isObjectIdLike(id) || !Number.isInteger(parentIndex) || parentIndex < 0) {
        throw new Error("Not a commit id.");
      }
      const session = requireSession(deps);
      const [details, branch] = await Promise.all([
        session.info.getCommitDetails(id as ObjectId),
        session.repository.getCurrentBranch().catch(() => undefined),
      ]);
      const revision = details.revision;
      if (revision === undefined) {
        throw new Error(`Commit ${id.slice(0, 7)} was not found.`);
      }
      // A merge commit can be viewed against any parent; the first one otherwise (or the empty tree for a root)
      const parents = revision.parentIds ?? [];
      const index = parentIndex < parents.length ? parentIndex : 0;
      const files = await commitChanges(session, id, index > 0 ? parents[index] : undefined);
      const links = revisionLinks(deps.getSettings(), revision.body ?? revision.subject, details);
      const model = toCommitDetail(details, files, branch, { links, parentIndex: index });
      if (model === undefined) {
        throw new Error(`Commit ${id.slice(0, 7)} was not found.`);
      }
      return model;
    },

    async getFilesBetween(fromId: string, toId: string): Promise<ChangedFilesModel> {
      if (!isObjectIdLike(fromId) || !isObjectIdLike(toId)) {
        throw new Error("Not a commit id.");
      }
      return changesBetween(requireSession(deps), fromId, toId);
    },

    async getTree(id: string, path: string): Promise<readonly TreeEntryModel[]> {
      // Both are spliced into `git ls-tree <id> -- <path>/`: a hex id and a path inside the repository only
      if (!isObjectIdLike(id) || (path.length > 0 && !isSafeRelativePath(path))) {
        throw new Error("Not a commit or path of this repository.");
      }
      const session = requireSession(deps);
      // The trailing slash lists the folder's children instead of the folder entry itself
      const entries = await session.info.getTree(id, path.length > 0 ? `${path}/` : undefined);
      return toTreeEntries(entries);
    },

    getAppearance: async () => toAppearance(deps.getSettings(), await userEmail(deps.getSession())),

    async setSelection(ids: readonly string[]): Promise<void> {
      // Only ids reach the command layer, and those are re-checked there before use
      deps.setSelection(ids.filter((id) => isObjectIdLike(id)));
    },

    async openLink(url: string): Promise<void> {
      // A link comes from commit text through the user's link rules: never a file, command or vscode: URI
      if (!isWebLink(url)) {
        throw new Error("Only http and https links can be opened.");
      }
      await deps.openExternal(url);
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

/** Folders first, then files, each alphabetically (the desktop's File tree order). */
export function toTreeEntries(
  entries: readonly { readonly kind: "blob" | "tree" | "commit"; readonly path: string }[],
): readonly TreeEntryModel[] {
  const models = entries.map((entry): TreeEntryModel => {
    const slash = entry.path.lastIndexOf("/");
    return { path: entry.path, name: entry.path.slice(slash + 1), kind: entry.kind };
  });
  const rank = (entry: TreeEntryModel): number => (entry.kind === "tree" ? 0 : 1);
  return models.sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
}

/** The desktop's grid colors and date format from GitExt's settings (registry defaults when unset). */
export function toAppearance(settings: AppSettings | undefined, email: string | undefined): AppearanceModel {
  if (settings === undefined) {
    return { ...DEFAULT_APPEARANCE, authorEmail: email };
  }
  const values = settings.values;
  const dimming = nonRelativeDimmingOf(settings);
  return {
    dimGraph: dimming.graph,
    dimText: dimming.text,
    alternateRows: values["colors.alternateBackground"] !== false,
    authorEmail: values["colors.highlightAuthored"] === false ? undefined : email,
    dateFormat: settings.appearance.dateFormat,
  };
}

/** The effective `user.email` (later config scopes win), lower-cased; `undefined` when unset. */
async function userEmail(session: RepositorySession | undefined): Promise<string | undefined> {
  if (session === undefined) {
    return undefined;
  }
  const entries = await session.info.getConfigEntries().catch(() => []);
  const found = [...entries]
    .reverse()
    .find((entry) => entry.key === "user.email")
    ?.value.trim()
    .toLowerCase();
  return found === undefined || found.length === 0 ? undefined : found;
}

/** Links found by the user's "Revision links" rules in the message and the branches containing the commit. */
function revisionLinks(
  settings: AppSettings | undefined,
  message: string,
  details: { readonly localBranches: readonly string[]; readonly remoteBranches: readonly string[] },
): readonly RevisionLinkModel[] {
  const stored = settings?.values[LINK_DEFINITIONS_SETTING_KEY];
  const definitions = parseLinkDefinitions(typeof stored === "string" ? stored : undefined);
  return (
    findRevisionLinks(definitions, {
      message,
      localBranches: details.localBranches,
      remoteBranches: details.remoteBranches,
    })
      // Only web links reach the webview; a rule producing anything else is skipped
      .filter((link) => isWebLink(link.url))
      .map((link) => ({ caption: link.caption, url: link.url }))
  );
}
