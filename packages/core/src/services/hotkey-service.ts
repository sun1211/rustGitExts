/** `HotkeyService` (architect §4.6): the effective keymap (platform defaults + user overrides) and resolution. */
import type { KeyValueStore } from "../interfaces/platform.js";
import {
  DEFAULT_HOTKEYS,
  defaultHotkeysFor,
  mergeKeymap,
  resolveHotkey,
  setHotkeyBinding,
  type HotkeyBinding,
  type HotkeyCommand,
  type HotkeyDefinition,
  type HotkeyPlatform,
  type HotkeyScope,
  type KeyInput,
} from "../features/hotkeys/index.js";

const STORAGE_KEY = "gitext.hotkeys";

function decodeStored(json: string | undefined): readonly HotkeyDefinition[] {
  if (json === undefined) {
    return [];
  }
  try {
    const parsed: unknown = JSON.parse(json);
    return Array.isArray(parsed) ? (parsed as readonly HotkeyDefinition[]) : [];
  } catch {
    return [];
  }
}

function sameBinding(a: HotkeyBinding, b: HotkeyBinding): boolean {
  return a.key === b.key && (a.mod ?? false) === (b.mod ?? false) && (a.shift ?? false) === (b.shift ?? false) && (a.alt ?? false) === (b.alt ?? false);
}

export class HotkeyService {
  private readonly store: KeyValueStore;
  private readonly platform: HotkeyPlatform;
  /** Only what the user changed: defaults differ per platform and evolve, so they are never persisted. */
  private overrides: readonly HotkeyDefinition[];
  private readonly listeners = new Set<() => void>();

  constructor(store: KeyValueStore, platform: HotkeyPlatform = "other") {
    this.store = store;
    this.platform = platform;
    // Older builds persisted the whole keymap; keep only the entries that differ from the shipped
    // Windows/Linux defaults so they still count as the user's own choices.
    this.overrides = decodeStored(store.get(STORAGE_KEY)).filter((def) => !DEFAULT_HOTKEYS.some((d) => d.scope === def.scope && d.command === def.command && sameBinding(d.binding, def.binding)));
  }

  getKeymap(): readonly HotkeyDefinition[] {
    return mergeKeymap(defaultHotkeysFor(this.platform), this.overrides);
  }

  setBinding(scope: HotkeyScope, command: HotkeyCommand, binding: HotkeyBinding): readonly HotkeyDefinition[] {
    this.overrides = setHotkeyBinding(this.overrides, scope, command, binding);
    this.persist();
    return this.getKeymap();
  }

  resetToDefaults(): readonly HotkeyDefinition[] {
    this.overrides = [];
    this.persist();
    return this.getKeymap();
  }

  resolve(event: KeyInput, scope: HotkeyScope, platform: HotkeyPlatform): HotkeyCommand | undefined {
    return resolveHotkey(event, scope, platform, this.getKeymap());
  }

  /** Called after every change (native menu accelerators follow the keymap). Returns an unsubscribe. */
  onChanged(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  private persist(): void {
    this.store.set(STORAGE_KEY, JSON.stringify(this.overrides));
    for (const listener of this.listeners) {
      listener();
    }
  }
}
