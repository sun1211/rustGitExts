/**
 * `ConfigService` and `NotesService`: small local-config mutations. Original: `FormSettings`'
 * git-config pages (`SetSetting`/`UnsetSetting`) and `FormNotes`/`git notes edit`.
 */
import { commands } from "../git/commands/index.js";
import type { OperationResult } from "../engines/git-repository.js";
import type { OperationService } from "./operation-service.js";

export type ConfigScope = "local" | "global";

export class ConfigService {
  private readonly operations: OperationService;

  constructor(operations: OperationService) {
    this.operations = operations;
  }

  set(key: string, value: string, scope: ConfigScope = "local", signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.setSetting(key, value, { global: scope === "global" }), undefined, signal);
  }

  unset(key: string, scope: ConfigScope = "local", signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.unsetSetting(key, { global: scope === "global" }), undefined, signal);
  }
}

export class NotesService {
  private readonly operations: OperationService;

  constructor(operations: OperationService) {
    this.operations = operations;
  }

  /** Sets (or replaces) the note on `objectId` from the message written to `messageFile`. */
  edit(objectId: string, messageFile: string, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.editNotes(objectId, messageFile), undefined, signal);
  }
}
