/** `ScriptsService` (architect §4.6): user script CRUD + running one against a `ProcessLauncher`. */
import type { KeyValueStore, ProcessLauncher, LaunchResult } from "../interfaces/platform.js";
import {
  buildScriptExecutionPlan,
  encodeScriptDefinitions,
  parseScriptDefinitions,
  type ScriptContext,
  type ScriptDefinition,
  type ScriptEvent,
} from "../features/scripts/index.js";

const STORAGE_KEY = "gitext.scripts";

function generateId(): string {
  return `script-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
}

export class ScriptsService {
  private readonly store: KeyValueStore;
  private readonly launcher: ProcessLauncher;
  private scripts: ScriptDefinition[];

  constructor(store: KeyValueStore, launcher: ProcessLauncher) {
    this.store = store;
    this.launcher = launcher;
    this.scripts = [...parseScriptDefinitions(store.get(STORAGE_KEY))];
  }

  list(): readonly ScriptDefinition[] {
    return this.scripts;
  }

  /** Every enabled script bound to `event`, in definition order (the desktop UI runs them sequentially). */
  listForEvent(event: ScriptEvent): readonly ScriptDefinition[] {
    return this.scripts.filter((script) => script.enabled && script.event === event);
  }

  add(script: Omit<ScriptDefinition, "id">): ScriptDefinition {
    const withId: ScriptDefinition = { ...script, id: generateId() };
    this.scripts = [...this.scripts, withId];
    this.persist();
    return withId;
  }

  update(id: string, patch: Partial<Omit<ScriptDefinition, "id">>): ScriptDefinition | undefined {
    let updated: ScriptDefinition | undefined;
    this.scripts = this.scripts.map((script) => {
      if (script.id !== id) {
        return script;
      }
      updated = { ...script, ...patch };
      return updated;
    });
    this.persist();
    return updated;
  }

  remove(id: string): void {
    this.scripts = this.scripts.filter((script) => script.id !== id);
    this.persist();
  }

  /** Substitutes tokens and runs the script through the injected `ProcessLauncher`. Throws if the launcher doesn't support the "script" kind (a capability gap, not a user error). */
  async run(id: string, ctx: ScriptContext): Promise<LaunchResult> {
    const script = this.scripts.find((s) => s.id === id);
    if (script === undefined) {
      throw new Error(`No script with id ${id}.`);
    }
    if (!this.launcher.supports.has("script")) {
      throw new Error("This platform's ProcessLauncher does not support running scripts.");
    }
    const plan = await buildScriptExecutionPlan(script, ctx);
    return this.launcher.launch({ kind: "script", command: plan.command, args: plan.args, cwd: plan.cwd });
  }

  private persist(): void {
    this.store.set(STORAGE_KEY, encodeScriptDefinitions(this.scripts));
  }
}
