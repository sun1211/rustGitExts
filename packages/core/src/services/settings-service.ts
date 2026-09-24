/** `SettingsService` (architect §4.6): app settings, persisted through `KeyValueStore`. */
import type { KeyValueStore } from "../interfaces/platform.js";
import { decodeAppSettings, encodeAppSettings, type AppSettings } from "../features/settings/index.js";
import { EventBus, type Unsubscribe } from "./event-bus.js";

const STORAGE_KEY = "gitext.settings";

export class SettingsService {
  private readonly store: KeyValueStore;
  private readonly saved = new EventBus<AppSettings>();
  private current: AppSettings;

  constructor(store: KeyValueStore) {
    this.store = store;
    this.current = decodeAppSettings(store.get(STORAGE_KEY));
  }

  getSettings(): AppSettings {
    return this.current;
  }

  /** Merges `patch` into the current settings and persists the result. */
  update(patch: Partial<AppSettings>): AppSettings {
    const next = { ...this.current, ...patch };
    this.current = next;
    this.store.set(STORAGE_KEY, encodeAppSettings(next));
    this.saved.emit(next);
    return next;
  }

  onSaved(listener: (settings: AppSettings) => void): Unsubscribe {
    return this.saved.subscribe(listener);
  }
}
