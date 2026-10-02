/** `ExternalToolsService`: opens the user's configured external diff tool (`git difftool`). */
import { commands } from "../git/commands/index.js";
import type { OperationResult, GitRepository } from "../engines/git-repository.js";
import { createConfigLookup, readToolConfig } from "../features/external-tools/index.js";
import type { OperationService } from "./operation-service.js";

export interface DifftoolRequest {
  /** Zero revisions = working tree vs index; one = vs that commit; two = between them. */
  readonly revisions?: readonly string[];
  readonly path?: string;
  /** Staged changes (index vs HEAD) instead of the working tree. */
  readonly cached?: boolean;
}

export class ExternalToolsService {
  private readonly repository: GitRepository;
  private readonly operations: OperationService;

  constructor(repository: GitRepository, operations: OperationService) {
    this.repository = repository;
    this.operations = operations;
  }

  /** Opens `git difftool` for the request; resolves once the user closes the tool. */
  async startDifftool(request: DifftoolRequest, signal?: AbortSignal): Promise<OperationResult> {
    // git ignores the generic `difftool.path`/`.cmd` the settings page edits; pass them as `-c` overrides
    const { overrides } = readToolConfig("difftool", createConfigLookup(await this.repository.getConfigEntries()));
    return this.operations.execute(commands.difftool(request, overrides), undefined, signal, { notifyOnFailure: true });
  }
}
