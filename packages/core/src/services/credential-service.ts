/**
 * `CredentialService` (architect §4.6, §7.6): resolves a credential for a URL through git's own
 * credential subsystem. This is the same code path `RemoteService`'s fetch/pull/push/clone use
 * internally when they need to authenticate, exposed directly so the askpass bridge can be
 * exercised deterministically (no live network needed — see `test/services/credential-service.test.ts`).
 */
import type { GitRepository } from "../engines/git-repository.js";
import type { FilledCredential } from "../git/parsers/credential.js";
import type { InteractiveHooks } from "../interfaces/git-runner.js";

export class CredentialService {
  private readonly repository: GitRepository;

  constructor(repository: GitRepository) {
    this.repository = repository;
  }

  fill(url: string, interactive?: InteractiveHooks): Promise<FilledCredential> {
    return this.repository.fillCredential(url, interactive);
  }
}
