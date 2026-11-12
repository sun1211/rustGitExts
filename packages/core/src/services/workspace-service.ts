/**
 * `WorkspaceService` (architect §4.6): opens/closes repository sessions and wires every other
 * service to one `GitRepository` + `RepoChangedBus`. One `RepositorySession` per open repo (and
 * per submodule — convention §11.3's "one working dir, one module" rule extended to sessions).
 */
import type { Clock } from "../interfaces/platform.js";
import type { GitRepository, OperationResult } from "../engines/git-repository.js";
import { commands, type CloneOptions } from "../git/commands/index.js";
import type { InteractiveHooks } from "../interfaces/git-runner.js";
import { RepoChangedBus } from "./repo-changed-bus.js";
import { OperationService } from "./operation-service.js";
import { RevisionService } from "./revision-service.js";
import { SearchService } from "./search-service.js";
import { RefsService } from "./refs-service.js";
import { RepositoryInfoService } from "./repository-info-service.js";
import { ConfigService, NotesService } from "./repo-config-service.js";
import { StatusMonitorService } from "./status-monitor-service.js";
import { CommitService } from "./commit-service.js";
import { StagingService } from "./staging-service.js";
import { BranchService, TagService } from "./branch-service.js";
import { CheckoutService } from "./checkout-service.js";
import { StashService } from "./stash-service.js";
import { ResetService, CleanService } from "./reset-clean-service.js";
import { RemoteService } from "./remote-service.js";
import { ExternalToolsService } from "./external-tools-service.js";
import { MergeService, RebaseService, CherryPickService, RevertService, ConflictService, ApplyMailboxService, BisectService } from "./merge-rebase-service.js";
import { SubmoduleService, WorktreeService, SparseCheckoutService, ArchiveService, PatchService, MaintenanceService } from "./repo-tools-service.js";
import { CredentialService } from "./credential-service.js";
import type { RepoHistoryService } from "./repo-history-service.js";
import { EventBus, type Unsubscribe } from "./event-bus.js";

export interface RepositorySession {
  readonly repoId: string;
  readonly workingDir: string;
  readonly repository: GitRepository;
  readonly bus: RepoChangedBus;
  readonly operations: OperationService;
  readonly revisions: RevisionService;
  readonly search: SearchService;
  readonly refs: RefsService;
  readonly info: RepositoryInfoService;
  readonly config: ConfigService;
  readonly notes: NotesService;
  readonly status: StatusMonitorService;
  readonly commit: CommitService;
  readonly staging: StagingService;
  readonly branch: BranchService;
  readonly tag: TagService;
  readonly checkout: CheckoutService;
  readonly stash: StashService;
  readonly reset: ResetService;
  readonly clean: CleanService;
  readonly remote: RemoteService;
  readonly merge: MergeService;
  readonly rebase: RebaseService;
  readonly cherryPick: CherryPickService;
  readonly revert: RevertService;
  readonly conflicts: ConflictService;
  readonly tools: ExternalToolsService;
  readonly applyMailbox: ApplyMailboxService;
  readonly bisect: BisectService;
  readonly submodules: SubmoduleService;
  readonly worktrees: WorktreeService;
  readonly sparseCheckout: SparseCheckoutService;
  readonly archive: ArchiveService;
  readonly patches: PatchService;
  readonly maintenance: MaintenanceService;
  readonly credentials: CredentialService;
}

export type RepositoryFactory = (workingDir: string) => GitRepository;

export interface WorkspaceServiceDeps {
  readonly createRepository: RepositoryFactory;
  readonly clock: Clock;
  readonly history: RepoHistoryService;
}

function buildSession(workingDir: string, repository: GitRepository, clock: Clock): RepositorySession {
  const bus = new RepoChangedBus();
  const operations = new OperationService({ repository, bus, repoId: workingDir });
  return {
    repoId: workingDir,
    workingDir,
    repository,
    bus,
    operations,
    revisions: new RevisionService(repository, bus),
    // The index reads the history in the background: its reads queue behind the user's (`GitRepository.background`)
    search: new SearchService(repository.background(), { bus }),
    refs: new RefsService(repository),
    info: new RepositoryInfoService(repository),
    config: new ConfigService(operations),
    notes: new NotesService(operations),
    status: new StatusMonitorService(repository, clock),
    commit: new CommitService(repository, operations),
    staging: new StagingService(operations),
    branch: new BranchService(operations),
    tag: new TagService(operations),
    checkout: new CheckoutService(repository, operations),
    stash: new StashService(repository, operations),
    reset: new ResetService(operations),
    clean: new CleanService(operations),
    remote: new RemoteService(operations),
    merge: new MergeService(operations),
    rebase: new RebaseService(operations),
    cherryPick: new CherryPickService(operations),
    revert: new RevertService(operations),
    conflicts: new ConflictService(repository, operations),
    tools: new ExternalToolsService(repository, operations),
    applyMailbox: new ApplyMailboxService(operations),
    bisect: new BisectService(operations),
    submodules: new SubmoduleService(repository, operations),
    worktrees: new WorktreeService(repository, operations),
    sparseCheckout: new SparseCheckoutService(operations),
    archive: new ArchiveService(operations),
    patches: new PatchService(operations),
    maintenance: new MaintenanceService(operations),
    credentials: new CredentialService(repository),
  };
}

export class WorkspaceService {
  private readonly createRepository: RepositoryFactory;
  private readonly clock: Clock;
  private readonly history: RepoHistoryService;
  private readonly sessions = new Map<string, RepositorySession>();
  private readonly currentChanged = new EventBus<RepositorySession | undefined>();
  private readonly sessionClosed = new EventBus<string>();
  private currentRepoId: string | undefined;

  constructor(deps: WorkspaceServiceDeps) {
    this.createRepository = deps.createRepository;
    this.clock = deps.clock;
    this.history = deps.history;
  }

  /** Opens `workingDir` (or returns the existing session) and makes it the current repo. */
  openRepository(workingDir: string): RepositorySession {
    let session = this.sessions.get(workingDir);
    if (session === undefined) {
      session = buildSession(workingDir, this.createRepository(workingDir), this.clock);
      this.sessions.set(workingDir, session);
      this.history.recordOpened(workingDir);
    }
    this.setCurrent(workingDir);
    return session;
  }

  /**
   * Clones `fromPath` into `toPath`. There is no repository yet, so the command runs with the
   * target's parent directory as its working directory through a throwaway engine; the caller
   * then opens `toPath` like any other repository.
   */
  clone(fromPath: string, toPath: string, options: CloneOptions = {}, interactive?: InteractiveHooks): Promise<OperationResult> {
    const separatorIndex = Math.max(toPath.lastIndexOf("/"), toPath.lastIndexOf("\\"));
    const parent = separatorIndex > 0 ? toPath.slice(0, separatorIndex) : toPath;
    return this.createRepository(parent).execute(commands.clone(fromPath, toPath, options), undefined, undefined, interactive);
  }

  /** `git init` at `directory` (created if missing) through a throwaway engine, like {@link clone}. */
  init(directory: string, options: { readonly bare?: boolean } = {}): Promise<OperationResult> {
    const separatorIndex = Math.max(directory.lastIndexOf("/"), directory.lastIndexOf("\\"));
    const parent = separatorIndex > 0 ? directory.slice(0, separatorIndex) : directory;
    return this.createRepository(parent).execute(commands.initRepository(directory, options));
  }

  /** A throwaway engine on `workingDir` for read-only peeks (the dashboard's branch labels) that must not open a session. */
  probe(workingDir: string): GitRepository {
    return this.createRepository(workingDir);
  }

  closeRepository(workingDir: string): void {
    // Its history reads keep a `git log` open between pages: stop them with the session
    this.sessions.get(workingDir)?.revisions.dispose();
    // Its index is memory proportional to the history: free it with the session
    this.sessions.get(workingDir)?.search.dispose();
    this.sessions.delete(workingDir);
    if (this.currentRepoId === workingDir) {
      this.currentRepoId = undefined;
      this.currentChanged.emit(undefined);
    }
    this.sessionClosed.emit(workingDir);
  }

  /**
   * No repository is current any more (the window shows the Dashboard), but every open session —
   * every repo tab — stays alive, so switching back to one is instant. Unlike `closeRepository`,
   * nothing is closed.
   */
  clearCurrent(): void {
    if (this.currentRepoId === undefined) {
      return;
    }
    this.currentRepoId = undefined;
    this.currentChanged.emit(undefined);
  }

  /** The open session of `workingDir`, whether or not it is the current one (a background tab's). */
  getSession(workingDir: string): RepositorySession | undefined {
    return this.sessions.get(workingDir);
  }

  getCurrent(): RepositorySession | undefined {
    return this.currentRepoId === undefined ? undefined : this.sessions.get(this.currentRepoId);
  }

  /** Every repo with an open session, oldest first (insertion order) — the multi-repo sidebar's row list. */
  listOpen(): readonly string[] {
    return [...this.sessions.keys()];
  }

  onCurrentChanged(listener: (session: RepositorySession | undefined) => void): Unsubscribe {
    return this.currentChanged.subscribe(listener);
  }

  /** Fires with a repo's `workingDir` whenever its tab is closed — including a backgrounded one
   *  that was never the current session — so callers (a file watcher, a cache) can stop tracking it. */
  onSessionClosed(listener: (repoId: string) => void): Unsubscribe {
    return this.sessionClosed.subscribe(listener);
  }

  private setCurrent(workingDir: string): void {
    this.currentRepoId = workingDir;
    this.currentChanged.emit(this.sessions.get(workingDir));
  }
}
