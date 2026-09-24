/**
 * `KeyValueStore` backed by one JSON file (architect §5.2: `userData/settings.json`,
 * `userData/repositories.json`). Synchronous by interface contract, so the file is loaded once at
 * construction and rewritten (also synchronously) on every `set`/`delete` — settings/history
 * writes are small and infrequent, so this is simpler than a debounced async writer.
 */
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import type { KeyValueStore } from "@gitext/core/interfaces";

function loadJson(filePath: string): Record<string, string> {
  if (!existsSync(filePath)) {
    return {};
  }
  try {
    const parsed: unknown = JSON.parse(readFileSync(filePath, "utf8"));
    return typeof parsed === "object" && parsed !== null ? (parsed as Record<string, string>) : {};
  } catch {
    // A corrupted store file must never crash boot — start fresh rather than throw.
    return {};
  }
}

export class NodeKeyValueStore implements KeyValueStore {
  private readonly filePath: string;
  private data: Record<string, string>;

  constructor(filePath: string) {
    this.filePath = filePath;
    this.data = loadJson(filePath);
  }

  get(key: string): string | undefined {
    return this.data[key];
  }

  set(key: string, value: string): void {
    this.data[key] = value;
    this.persist();
  }

  delete(key: string): void {
    delete this.data[key];
    this.persist();
  }

  private persist(): void {
    mkdirSync(dirname(this.filePath), { recursive: true });
    writeFileSync(this.filePath, JSON.stringify(this.data, undefined, 2), "utf8");
  }
}
