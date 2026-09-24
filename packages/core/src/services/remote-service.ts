/**
 * `RemoteService` (architect §4.6): fetch, pull, push, clone, remote CRUD. Credentials
 * (`CredentialService`, the askpass bridge) are a platform concern layered on by the app that owns
 * `GitRunner`'s interactive hooks — this service only builds and runs the commands.
 */
import { commands, type CloneOptions, type FetchOptions, type ForcePushMode, type PullOptions, type PushOptions, type PushRef } from "../git/commands/index.js";
import type { OperationResult } from "../engines/git-repository.js";
import type { OperationService } from "./operation-service.js";

export class RemoteService {
  private readonly operations: OperationService;

  constructor(operations: OperationService) {
    this.operations = operations;
  }

  fetch(options: FetchOptions = {}, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.fetch(options), undefined, signal);
  }

  pull(options: PullOptions, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.pull(options), undefined, signal);
  }

  /** Defaults to `--force-with-lease` (convention §11.4); plain `--force` needs the caller's explicit confirmation. */
  push(options: PushOptions, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.push(options), undefined, signal);
  }

  pushAll(remote: string, options: { readonly force?: ForcePushMode; readonly track?: boolean } = {}, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.pushAll(remote, options), undefined, signal);
  }

  pushMultiple(remote: string, refs: readonly PushRef[], signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.pushMultiple(remote, refs), undefined, signal);
  }

  clone(fromPath: string, toPath: string, options: CloneOptions = {}, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.clone(fromPath, toPath, options), undefined, signal);
  }

  addRemote(name: string, url: string, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.addRemote(name, url), undefined, signal);
  }
  removeRemote(name: string, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.removeRemote(name), undefined, signal);
  }
  renameRemote(name: string, newName: string, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.renameRemote(name, newName), undefined, signal);
  }
}
