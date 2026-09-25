/** `HotkeyService` (architect §4.6): the effective keymap (defaults + user overrides) and resolution. */
import type { KeyValueStore } from "../interfaces/platform.js";
import {
  DEFAULT_HOTKEYS,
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

function decodeKeymap(json: string | undefined): readonly HotkeyDefinition[] {
  if (json === undefined) {
    return DEFAULT_HOTKEYS;
  }
  try {
    const parsed: unknown = JSON.parse(json);
    return Array.isArray(parsed) ? (parsed as readonly HotkeyDefinition[]) : DEFAULT_HOTKEYS;
  } catch {
    return DEFAULT_HOTKEYS;
  }
}

export class HotkeyService {
  private readonly store: KeyValueStore;
  private keymap: readonly HotkeyDefinition[];

  constructor(store: KeyValueStore) {
    this.store = store;
    this.keymap = decodeKeymap(store.get(STORAGE_KEY));
  }

  getKeymap(): readonly HotkeyDefinition[] {
    return this.keymap;
  }

  setBinding(scope: HotkeyScope, command: HotkeyCommand, binding: HotkeyBinding): readonly HotkeyDefinition[] {
    this.keymap = setHotkeyBinding(this.keymap, scope, command, binding);
    this.store.set(STORAGE_KEY, JSON.stringify(this.keymap));
    return this.keymap;
  }

  resetToDefaults(): readonly HotkeyDefinition[] {
    this.keymap = DEFAULT_HOTKEYS;
    this.store.set(STORAGE_KEY, JSON.stringify(this.keymap));
    return this.keymap;
  }

  resolve(event: KeyInput, scope: HotkeyScope, platform: HotkeyPlatform): HotkeyCommand | undefined {
    return resolveHotkey(event, scope, platform, this.keymap);
  }
}
