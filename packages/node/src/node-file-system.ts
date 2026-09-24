/** `FileSystem` over Node's `fs/promises` (architect §4.4 adapter matrix). */
import { mkdir, readdir, readFile, rm, stat, writeFile } from "node:fs/promises";
import type { FileStat, FileSystem } from "@gitext/core/interfaces";

export const nodeFileSystem: FileSystem = {
  async readFile(path: string): Promise<Uint8Array> {
    const buffer = await readFile(path);
    return new Uint8Array(buffer);
  },
  async writeFile(path: string, data: Uint8Array): Promise<void> {
    await writeFile(path, data);
  },
  async stat(path: string): Promise<FileStat | undefined> {
    try {
      const s = await stat(path);
      return { isDirectory: s.isDirectory(), isFile: s.isFile(), size: s.size, mtimeMs: s.mtimeMs };
    } catch {
      return undefined;
    }
  },
  async readdir(path: string): Promise<readonly string[]> {
    return readdir(path);
  },
  async mkdir(path: string): Promise<void> {
    await mkdir(path, { recursive: true });
  },
  async rm(path: string, options?: { readonly recursive?: boolean }): Promise<void> {
    await rm(path, { recursive: options?.recursive ?? false, force: true });
  },
};
