/** `RefsService` (architect §4.6): branches, remotes, tags, stashes for the left panel and grid labels. */
import type { GitRef } from "../domain/models/refs.js";
import type { RefsFilter } from "../git/commands/index.js";
import type { GitRepository } from "../engines/git-repository.js";

export class RefsService {
  private readonly repository: GitRepository;

  constructor(repository: GitRepository) {
    this.repository = repository;
  }

  getRefs(filter?: RefsFilter): Promise<readonly GitRef[]> {
    return this.repository.getRefs(filter);
  }

  async getBranches(): Promise<readonly GitRef[]> {
    return this.repository.getRefs("heads");
  }

  async getRemoteBranches(): Promise<readonly GitRef[]> {
    return this.repository.getRefs("remotes");
  }

  async getTags(): Promise<readonly GitRef[]> {
    return this.repository.getRefs("tags");
  }
}
