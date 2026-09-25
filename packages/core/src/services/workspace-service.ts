/**
 * `WorkspaceService` (architect §4.6): opens/closes repository sessions and wires every other
 * service to one `GitRepository` + `RepoChangedBus`. One `RepositorySession` per open repo (and
 * per submodule — convention §11.3's "one working dir, one module" rule extended to sessions).
 */
import type { Clock } from "../interfaces/platform.js";
import type { GitRepository } from "../engines/git-repository.js";
import { RepoChangedBus } from "./repo-changed-bus.js";
import { OperationService } from "./operation-service.js";
import { RevisionService } from "./revision-service.js";
import { RefsService } from "./refs-service.js";
import { StatusMonitorService } from "./status-monitor-service.js";
import { CommitService } from "./commit-service.js";
import { StagingService } from "./staging-service.js";
import { BranchService, TagService } from "./branch-service.js";
import { CheckoutService } from "./checkout-service.js";
import { StashService } from "./stash-service.js";
import { ResetService, CleanService } from "./reset-clean-service.js";
import { RemoteService } from "./remote-service.js";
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
  readonly refs: RefsService;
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
    revisions: new RevisionService(repository),
    refs: new RefsService(repository),
    status: new StatusMonitorService(repository, clock),
    commit: new CommitService(repository, operations),
    staging: new StagingService(operations),
    branch: new BranchService(operations),
    tag: new TagService(operations),
    checkout: new CheckoutService(operations),
    stash: new StashService(repository, operations),
    reset: new ResetService(operations),
    clean: new CleanService(operations),
    remote: new RemoteService(operations),
    merge: new MergeService(operations),
    rebase: new RebaseService(operations),
    cherryPick: new CherryPickService(operations),
    revert: new RevertService(operations),
    conflicts: new ConflictService(repository, operations),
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

  closeRepository(workingDir: string): void {
    this.sessions.delete(workingDir);
    if (this.currentRepoId === workingDir) {
      this.currentRepoId = undefined;
      this.currentChanged.emit(undefined);
    }
  }

  getCurrent(): RepositorySession | undefined {
    return this.currentRepoId === undefined ? undefined : this.sessions.get(this.currentRepoId);
  }

  onCurrentChanged(listener: (session: RepositorySession | undefined) => void): Unsubscribe {
    return this.currentChanged.subscribe(listener);
  }

  private setCurrent(workingDir: string): void {
    this.currentRepoId = workingDir;
    this.currentChanged.emit(this.sessions.get(workingDir));
  }
}
