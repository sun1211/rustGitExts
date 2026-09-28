/**
 * `RemoteService` (architect §4.6): fetch, pull, push, clone, remote CRUD. The askpass bridge
 * itself (spawning the helper, brokering the prompt) is a platform concern the app's `GitRunner`
 * owns; this service only threads the caller's `InteractiveHooks` through to it.
 */
import { commands, type CloneOptions, type FetchOptions, type ForcePushMode, type PullOptions, type PushOptions, type PushRef } from "../git/commands/index.js";
import type { OperationResult } from "../engines/git-repository.js";
import type { OperationService } from "./operation-service.js";
import type { InteractiveHooks } from "../interfaces/git-runner.js";

/** `exactOptionalPropertyTypes` needs the key omitted entirely, not set to `undefined`, when there's no hook. */
function interactiveOptions(interactive: InteractiveHooks | undefined): { readonly interactive?: InteractiveHooks } {
  return interactive === undefined ? {} : { interactive };
}

export class RemoteService {
  private readonly operations: OperationService;

  constructor(operations: OperationService) {
    this.operations = operations;
  }

  fetch(options: FetchOptions = {}, signal?: AbortSignal, interactive?: InteractiveHooks): Promise<OperationResult> {
    return this.operations.execute(commands.fetch(options), undefined, signal, interactiveOptions(interactive));
  }

  pull(options: PullOptions, signal?: AbortSignal, interactive?: InteractiveHooks): Promise<OperationResult> {
    return this.operations.execute(commands.pull(options), undefined, signal, interactiveOptions(interactive));
  }

  /** Defaults to a plain push (`ForcePushMode` docs): callers must opt in to `--force-with-lease`/`--force` explicitly. */
  push(options: PushOptions, signal?: AbortSignal, interactive?: InteractiveHooks): Promise<OperationResult> {
    return this.operations.execute(commands.push(options), undefined, signal, interactiveOptions(interactive));
  }

  pushAll(remote: string, options: { readonly force?: ForcePushMode; readonly track?: boolean } = {}, signal?: AbortSignal, interactive?: InteractiveHooks): Promise<OperationResult> {
    return this.operations.execute(commands.pushAll(remote, options), undefined, signal, interactiveOptions(interactive));
  }

  pushMultiple(remote: string, refs: readonly PushRef[], signal?: AbortSignal, interactive?: InteractiveHooks): Promise<OperationResult> {
    return this.operations.execute(commands.pushMultiple(remote, refs), undefined, signal, interactiveOptions(interactive));
  }

  clone(fromPath: string, toPath: string, options: CloneOptions = {}, signal?: AbortSignal, interactive?: InteractiveHooks): Promise<OperationResult> {
    return this.operations.execute(commands.clone(fromPath, toPath, options), undefined, signal, interactiveOptions(interactive));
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
  setUrl(name: string, url: string, options: { readonly push?: boolean } = {}, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.setRemoteUrl(name, url, options), undefined, signal);
  }
  /** Sets (`#rrggbb`) or clears (`undefined`) the color of a remote's branch labels: `remote.<name>.color` in the local config. */
  setColor(name: string, color: string | undefined, signal?: AbortSignal): Promise<OperationResult> {
    const key = `remote.${name}.color`;
    if (color === undefined) {
      return this.operations.execute(commands.unsetSetting(key), undefined, signal);
    }
    return this.operations.execute(commands.setSetting(key, color), undefined, signal);
  }
  /** `git remote prune <name>`: drops remote-tracking refs whose branch no longer exists on the remote. */
  prune(name: string, signal?: AbortSignal, interactive?: InteractiveHooks): Promise<OperationResult> {
    return this.operations.execute(commands.pruneRemote(name), undefined, signal, interactiveOptions(interactive));
  }
  /** Pushes one tag (`tag` set) or every tag (`all`) to `remote`. */
  pushTags(remote: string, options: { readonly tag?: string; readonly all?: boolean; readonly force?: ForcePushMode } = {}, signal?: AbortSignal, interactive?: InteractiveHooks): Promise<OperationResult> {
    return this.operations.execute(commands.pushTag(remote, options), undefined, signal, interactiveOptions(interactive));
  }
  deleteRemoteBranches(remote: string, branchNames: readonly string[], signal?: AbortSignal, interactive?: InteractiveHooks): Promise<OperationResult> {
    return this.operations.execute(commands.deleteRemoteBranches(remote, branchNames), undefined, signal, interactiveOptions(interactive));
  }
}
