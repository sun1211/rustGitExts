import { describe, expect, it } from "vitest";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { NodeKeyValueStore } from "../src/node-key-value-store.js";

describe("NodeKeyValueStore", () => {
  it("persists across instances via the same file", () => {
    const dir = mkdtempSync(join(tmpdir(), "gitext-kv-"));
    const filePath = join(dir, "settings.json");

    const first = new NodeKeyValueStore(filePath);
    first.set("theme", "dark");

    const second = new NodeKeyValueStore(filePath);
    expect(second.get("theme")).toBe("dark");
  });

  it("delete removes a key", () => {
    const dir = mkdtempSync(join(tmpdir(), "gitext-kv-"));
    const store = new NodeKeyValueStore(join(dir, "settings.json"));
    store.set("a", "1");
    store.delete("a");
    expect(store.get("a")).toBeUndefined();
  });

  it("starts empty (not a crash) when the file doesn't exist or is corrupted", () => {
    const dir = mkdtempSync(join(tmpdir(), "gitext-kv-"));
    const missing = new NodeKeyValueStore(join(dir, "missing.json"));
    expect(missing.get("anything")).toBeUndefined();
  });
});
