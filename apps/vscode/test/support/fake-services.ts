/** A scripted `VsCodeServices` host for webview tests, served over the protocol's in-process transport. */
import { createInProcessTransportPair, publishEvent, serveServices, type ServiceMap } from "@gitext/protocol";
import type { GraphRow } from "@gitext/core/features";
import { vi } from "vitest";
import { createRuntime, type WebviewRuntime } from "../../src/webview/runtime.js";
import {
  DEFAULT_APPEARANCE,
  type AppearanceModel,
  type BranchOptionModel,
  type BrowseStateModel,
  type ChangedFileModel,
  type ChangedFilesModel,
  type CommitDetailModel,
  type GridRowModel,
  type RevisionPageModel,
  type RevisionRequest,
  type SearchRequestModel,
  type SearchResponseModel,
  type VsCodeServices,
} from "../../src/shared/service-contract.js";

export const NOW = new Date(2026, 0, 14, 15, 0, 0);
const unix = (month: number, day: number, hour = 10, minute = 41): number =>
  new Date(2026, month, day, hour, minute).getTime() / 1000;

export function graph(objectId: string, patch: Partial<GraphRow> = {}): GraphRow {
  return {
    objectId: objectId as GraphRow["objectId"],
    lane: 0,
    parentLanes: [0],
    laneCount: 1,
    isBranchTip: false,
    passThroughLanes: [],
    nodeColor: 0,
    parentColors: [0],
    passThroughColors: [],
    joinLanes: [],
    joinColors: [],
    ...patch,
  };
}

export const MERGE_ID = "a4d51834f5b0000000000000000000000000000a";
export const FEATURE_ID = "9c21ab40000000000000000000000000000000b1";

/** The fields a test rarely cares about, with plausible values. */
export const ROW_DEFAULTS = {
  bodyPreview: "",
  bodyTruncated: false,
  committer: "A. Kim",
  commitUnixTime: 0,
} as const;

export const ROWS: readonly GridRowModel[] = [
  {
    ...ROW_DEFAULTS,
    id: MERGE_ID,
    shortId: "a4d5183",
    subject: "Merge pull request #482 from acme/feature/login-page",
    author: "A. Kim",
    authorEmail: "kim@example.com",
    authorUnixTime: unix(0, 14, 10, 41),
    refs: [
      { name: "main", kind: "local", isCurrent: true, family: "main" },
      { name: "v2.4.0", kind: "tag", isCurrent: false },
    ],
    parentIds: [FEATURE_ID, "2f18c6e0000000000000000000000000000000c2"],
    graph: graph(MERGE_ID, { parentLanes: [0, 1], laneCount: 2, parentColors: [0, 1] }),
  },
  {
    ...ROW_DEFAULTS,
    id: FEATURE_ID,
    shortId: "9c21ab4",
    subject: "Polish login contrast ratios",
    author: "J. Silva",
    authorEmail: "silva@example.com",
    authorUnixTime: unix(0, 13),
    refs: [{ name: "feature/login-page", kind: "local", isCurrent: false, family: "feature" }],
    parentIds: ["2f18c6e0000000000000000000000000000000c2"],
    graph: graph(FEATURE_ID, {
      lane: 1,
      parentLanes: [1],
      laneCount: 2,
      passThroughLanes: [0],
      passThroughColors: [0],
      nodeColor: 1,
      parentColors: [1],
    }),
  },
  {
    ...ROW_DEFAULTS,
    id: "2f18c6e0000000000000000000000000000000c2",
    shortId: "2f18c6e",
    subject: "Bump changelog for v2.4",
    author: "A. Kim",
    authorEmail: "kim@example.com",
    authorUnixTime: unix(0, 12),
    refs: [],
    parentIds: [],
    graph: graph("2f18c6e0000000000000000000000000000000c2"),
  },
];

export const FILES: ChangedFilesModel = {
  files: [
    {
      path: "src/auth/login-form.tsx",
      oldPath: undefined,
      kind: "modified",
      added: 21,
      removed: 6,
      isStaged: false,
    },
    {
      path: "src/routes/guard.ts",
      oldPath: undefined,
      kind: "modified",
      added: 9,
      removed: 3,
      isStaged: false,
    },
  ],
  totalAdded: 30,
  totalRemoved: 9,
};

export function commitDetail(patch: Partial<CommitDetailModel> = {}): CommitDetailModel {
  return {
    id: MERGE_ID,
    shortId: "a4d51834f5b",
    authorName: "A. Kim",
    authorEmail: "kim@example.com",
    authorUnixTime: unix(0, 12),
    committerName: "A. Kim",
    committerEmail: "kim@example.com",
    committerUnixTime: unix(0, 12),
    parents: [
      { id: "2f18c6e0000000000000000000000000000000c2", shortId: "2f18c6e" },
      { id: FEATURE_ID, shortId: "9c21ab4" },
    ],
    subject: "Merge pull request #482 from acme/feature/login-page",
    body: "Adds the redesigned login screen and fixes the cold-start crash.",
    containedIn: [
      { name: "main", kind: "local", isCurrent: true, family: "main" },
      { name: "v2.4.0", kind: "tag", isCurrent: false },
    ],
    notes: "",
    describe: undefined,
    links: [],
    parentIndex: 0,
    files: FILES,
    ...patch,
  };
}

export const STATE: BrowseStateModel = {
  gitFound: true,
  repos: [
    { path: "/work/demo-repo", name: "demo-repo" },
    { path: "/work/acme-site", name: "acme-site" },
  ],
  activeRepo: "/work/demo-repo",
  branch: "main",
  isDetached: false,
  upstream: "origin/main",
  ahead: 2,
  behind: 0,
  changedCount: 3,
  unstagedCount: 3,
  stagedCount: 0,
  hasConflicts: false,
  stashCount: 0,
  rebaseStep: undefined,
  repoState: "clean",
  busy: undefined,
};

export const BRANCHES: readonly BranchOptionModel[] = [
  { name: "main", isCurrent: true, isRemote: false, family: "main" },
  { name: "feature/login-page", isCurrent: false, isRemote: false, family: "feature" },
  { name: "origin/main", isCurrent: false, isRemote: true },
];

/** A search that found nothing in an empty index. */
export const EMPTY_SEARCH_RESPONSE: SearchResponseModel = {
  hits: [],
  poolSize: 0,
  status: { indexedCommits: 0, windowLimit: 20_000, isWindowTruncated: false, semanticModelId: undefined, semanticCoverage: 0 },
  notices: [],
};

export interface FakeHost {
  state: BrowseStateModel;
  rows: readonly GridRowModel[];
  commit: CommitDetailModel;
  working: ChangedFilesModel;
  hasMore: boolean;
  /** The checked-out commit; defaults to the first row. May sit beyond the first page (the HEAD jump). */
  headId: string | undefined;
  /** Set to make `getRevisions` reject. */
  revisionError: string | undefined;
  /** What `searchCommits` answers (default: no hits); set `searchError` to make it reject instead. */
  searchResponse: SearchResponseModel;
  searchError: string | undefined;
  appearance: AppearanceModel;
  readonly spies: {
    readonly getRevisions: ReturnType<typeof vi.fn<(request: RevisionRequest) => void>>;
    readonly getCommit: ReturnType<typeof vi.fn<(id: string) => void>>;
    readonly runCommand: ReturnType<typeof vi.fn<(commandId: string, ...args: readonly unknown[]) => void>>;
    readonly openFile: ReturnType<typeof vi.fn<(target: unknown) => void>>;
    readonly selectRepository: ReturnType<typeof vi.fn<(path: string) => void>>;
    readonly getBranches: ReturnType<typeof vi.fn<() => void>>;
    readonly locateRevision: ReturnType<typeof vi.fn<(id: string, searchLimit: number) => void>>;
    readonly searchCommits: ReturnType<typeof vi.fn<(request: SearchRequestModel) => void>>;
    readonly setSelection: ReturnType<typeof vi.fn<(ids: readonly string[]) => void>>;
    readonly getFilesBetween: ReturnType<typeof vi.fn<(fromId: string, toId: string) => void>>;
    readonly getTree: ReturnType<typeof vi.fn<(id: string, path: string) => void>>;
    readonly openLink: ReturnType<typeof vi.fn<(url: string) => void>>;
  };
  /** Pushes a host event to the webview. */
  emit(name: string, payload: unknown): void;
  readonly runtime: WebviewRuntime;
  readonly saved: { value: unknown };
}

export function createFakeHost(
  patch: Partial<
    Pick<FakeHost, "state" | "rows" | "commit" | "working" | "hasMore" | "headId" | "appearance">
  > = {},
  initialViewState?: unknown,
): FakeHost {
  const [hostTransport, webviewTransport] = createInProcessTransportPair();
  // Most tests look at the details pane, which the real default keeps closed until a double-click
  const saved: { value: unknown } = { value: initialViewState ?? { detailsOpen: true } };
  const host: FakeHost = {
    state: patch.state ?? STATE,
    rows: patch.rows ?? ROWS,
    commit: patch.commit ?? commitDetail(),
    working: patch.working ?? {
      files: [
        { path: "README.md", oldPath: undefined, kind: "modified", added: 1, removed: 0, isStaged: false },
        {
          path: "new.txt",
          oldPath: undefined,
          kind: "untracked",
          added: undefined,
          removed: undefined,
          isStaged: false,
        },
        { path: "staged.ts", oldPath: undefined, kind: "added", added: 4, removed: 0, isStaged: true },
      ],
      totalAdded: 5,
      totalRemoved: 0,
    },
    hasMore: patch.hasMore ?? false,
    headId: patch.headId,
    revisionError: undefined,
    searchResponse: EMPTY_SEARCH_RESPONSE,
    searchError: undefined,
    appearance: patch.appearance ?? DEFAULT_APPEARANCE,
    spies: {
      getRevisions: vi.fn(),
      getCommit: vi.fn(),
      runCommand: vi.fn(),
      openFile: vi.fn(),
      selectRepository: vi.fn(),
      getBranches: vi.fn(),
      locateRevision: vi.fn(),
      searchCommits: vi.fn(),
      setSelection: vi.fn(),
      getFilesBetween: vi.fn(),
      getTree: vi.fn(),
      openLink: vi.fn(),
    },
    emit: (name, payload) => publishEvent(hostTransport, name, payload),
    runtime: undefined as never,
    saved,
  };
  const services: VsCodeServices = {
    getState: async () => host.state,
    getRevisions: async (request): Promise<RevisionPageModel> => {
      host.spies.getRevisions(request);
      if (host.revisionError !== undefined) {
        throw new Error(host.revisionError);
      }
      // Pages like the real host: the first `maxCount` rows of the history
      return {
        rows: host.rows.slice(0, request.maxCount),
        hasMore: host.hasMore || host.rows.length > request.maxCount,
        headId: host.headId ?? host.rows[0]?.id,
      };
    },
    searchCommits: async (request) => {
      host.spies.searchCommits(request);
      if (host.searchError !== undefined) {
        throw new Error(host.searchError);
      }
      return host.searchResponse;
    },
    locateRevision: async (_request, id, searchLimit) => {
      host.spies.locateRevision(id, searchLimit);
      const index = host.rows.findIndex((row) => row.id === id);
      return index === -1 || index >= searchLimit ? undefined : index;
    },
    getCommit: async (id, parentIndex) => {
      host.spies.getCommit(id);
      return { ...host.commit, id, parentIndex: parentIndex ?? 0 };
    },
    getFilesBetween: async (fromId, toId) => {
      host.spies.getFilesBetween(fromId, toId);
      return FILES;
    },
    getTree: async (id, path) => {
      host.spies.getTree(id, path);
      return path === ""
        ? [
            { path: "src", name: "src", kind: "tree" },
            { path: "README.md", name: "README.md", kind: "blob" },
          ]
        : [{ path: `${path}/app.ts`, name: "app.ts", kind: "blob" }];
    },
    getAppearance: async () => host.appearance,
    setSelection: async (ids) => host.spies.setSelection(ids),
    openLink: async (url) => host.spies.openLink(url),
    getWorkingChanges: async () => host.working,
    getBranches: async () => {
      host.spies.getBranches();
      return BRANCHES;
    },
    selectRepository: async (path) => host.spies.selectRepository(path),
    openFile: async (target) => host.spies.openFile(target),
    runCommand: async (commandId, ...args) => host.spies.runCommand(commandId, ...args),
  };
  serveServices(services as unknown as ServiceMap, hostTransport);
  const runtime = createRuntime(webviewTransport, {
    get: () => saved.value,
    set: (value) => void (saved.value = value),
  });
  return Object.assign(host, { runtime });
}

export function file(patch: Partial<ChangedFileModel> & { path: string }): ChangedFileModel {
  return { oldPath: undefined, kind: "modified", added: 1, removed: 0, isStaged: false, ...patch };
}
