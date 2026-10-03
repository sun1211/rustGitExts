/** A scripted `VsCodeServices` host for webview tests, served over the protocol's in-process transport. */
import { createInProcessTransportPair, publishEvent, serveServices, type ServiceMap } from "@gitext/protocol";
import { vi } from "vitest";
import { createRuntime, type WebviewRuntime } from "../../src/webview/runtime.js";
import type {
  BranchOptionModel,
  BrowseStateModel,
  ChangedFileModel,
  ChangedFilesModel,
  CommitDetailModel,
  GraphRowModel,
  GridRowModel,
  RevisionPageModel,
  RevisionRequest,
  VsCodeServices,
} from "../../src/shared/service-contract.js";

export const NOW = new Date(2026, 0, 14, 15, 0, 0);
const unix = (month: number, day: number, hour = 10, minute = 41): number =>
  new Date(2026, month, day, hour, minute).getTime() / 1000;

export function graph(patch: Partial<GraphRowModel> = {}): GraphRowModel {
  return {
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

export const ROWS: readonly GridRowModel[] = [
  {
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
    parentCount: 2,
    graph: graph({ parentLanes: [0, 1], laneCount: 2, parentColors: [0, 1] }),
  },
  {
    id: FEATURE_ID,
    shortId: "9c21ab4",
    subject: "Polish login contrast ratios",
    author: "J. Silva",
    authorEmail: "silva@example.com",
    authorUnixTime: unix(0, 13),
    refs: [{ name: "feature/login-page", kind: "local", isCurrent: false, family: "feature" }],
    parentCount: 1,
    graph: graph({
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
    id: "2f18c6e0000000000000000000000000000000c2",
    shortId: "2f18c6e",
    subject: "Bump changelog for v2.4",
    author: "A. Kim",
    authorEmail: "kim@example.com",
    authorUnixTime: unix(0, 12),
    refs: [],
    parentCount: 1,
    graph: graph(),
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
  repoState: "clean",
  busy: undefined,
};

export const BRANCHES: readonly BranchOptionModel[] = [
  { name: "main", isCurrent: true, isRemote: false, family: "main" },
  { name: "feature/login-page", isCurrent: false, isRemote: false, family: "feature" },
  { name: "origin/main", isCurrent: false, isRemote: true },
];

export interface FakeHost {
  state: BrowseStateModel;
  rows: readonly GridRowModel[];
  commit: CommitDetailModel;
  working: ChangedFilesModel;
  hasMore: boolean;
  /** Set to make `getRevisions` reject. */
  revisionError: string | undefined;
  readonly spies: {
    readonly getRevisions: ReturnType<typeof vi.fn<(request: RevisionRequest) => void>>;
    readonly getCommit: ReturnType<typeof vi.fn<(id: string) => void>>;
    readonly runCommand: ReturnType<typeof vi.fn<(commandId: string, ...args: readonly unknown[]) => void>>;
    readonly openFile: ReturnType<typeof vi.fn<(target: unknown) => void>>;
    readonly selectRepository: ReturnType<typeof vi.fn<(path: string) => void>>;
    readonly getBranches: ReturnType<typeof vi.fn<() => void>>;
  };
  /** Pushes a host event to the webview. */
  emit(name: string, payload: unknown): void;
  readonly runtime: WebviewRuntime;
  readonly saved: { value: unknown };
}

export function createFakeHost(
  patch: Partial<Pick<FakeHost, "state" | "rows" | "commit" | "working" | "hasMore">> = {},
  initialViewState?: unknown,
): FakeHost {
  const [hostTransport, webviewTransport] = createInProcessTransportPair();
  const saved = { value: initialViewState };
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
    revisionError: undefined,
    spies: {
      getRevisions: vi.fn(),
      getCommit: vi.fn(),
      runCommand: vi.fn(),
      openFile: vi.fn(),
      selectRepository: vi.fn(),
      getBranches: vi.fn(),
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
      return { rows: host.rows, hasMore: host.hasMore, maxLanes: 2, headId: host.rows[0]?.id };
    },
    getCommit: async (id) => {
      host.spies.getCommit(id);
      return { ...host.commit, id };
    },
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
