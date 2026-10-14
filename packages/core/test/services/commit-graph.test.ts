import { describe, expect, it } from "vitest";
import { ensureCommitGraph } from "../../src/services/commit-graph.js";
import type { RepositorySession } from "../../src/services/workspace-service.js";
import type { FileStat } from "../../src/interfaces/platform.js";

const DAY = 24 * 60 * 60 * 1000;

/** A session that answers `--git-path` and records what git it was asked to run. */
function fakeSession(config: readonly { key: string; value: string }[] = []): { session: RepositorySession; ran: string[][] } {
  const ran: string[][] = [];
  const session = {
    repoId: "/repo",
    workingDir: "/repo",
    info: { getConfigEntries: async () => config },
    repository: {
      execute: async (command: { argv: readonly string[] }) => {
        ran.push([...command.argv]);
        return { kind: "succeeded", stdout: ".git/objects/info/commit-graph\n", stderr: "", exitCode: 0 };
      },
    },
  } as unknown as RepositorySession;
  return { session, ran };
}

function fileSystem(files: Readonly<Record<string, number>>): { stat(path: string): Promise<FileStat | undefined>; readonly asked: string[] } {
  const asked: string[] = [];
  return {
    asked,
    stat: async (path) => {
      asked.push(path);
      const mtimeMs = files[path];
      return mtimeMs === undefined ? undefined : { isDirectory: false, isFile: true, size: 1, mtimeMs };
    },
  };
}

const writes = (ran: string[][]): number => ran.filter((argv) => argv.includes("commit-graph")).length;

describe("ensureCommitGraph", () => {
  it("writes the file when the repository has none", async () => {
    const { session, ran } = fakeSession();
    const fs = fileSystem({});
    await ensureCommitGraph(session, fs, () => 10 * DAY);
    expect(fs.asked).toContain("/repo/.git/objects/info/commit-graph");
    expect(writes(ran)).toBe(1);
  });

  it("leaves a fresh file, or a fresh split graph, alone, and rewrites a stale one", async () => {
    for (const [files, expected] of [
      [{ "/repo/.git/objects/info/commit-graph": 10 * DAY - 1000 }, 0],
      [{ "/repo/.git/objects/info/commit-graphs/commit-graph-chain": 10 * DAY - 1000 }, 0],
      [{ "/repo/.git/objects/info/commit-graph": 8 * DAY }, 1],
    ] as const) {
      const { session, ran } = fakeSession();
      await ensureCommitGraph(session, fileSystem(files), () => 10 * DAY);
      expect(writes(ran)).toBe(expected);
    }
  });

  it("does nothing when the user turned commit graphs off", async () => {
    const { session, ran } = fakeSession([{ key: "core.commitgraph", value: "false" }]);
    await ensureCommitGraph(session, fileSystem({}), () => 10 * DAY);
    expect(ran).toEqual([]);
  });

  it("never throws: a failing git or file system leaves everything as it was", async () => {
    const { session } = fakeSession();
    await expect(ensureCommitGraph(session, { stat: () => Promise.reject(new Error("EACCES")) })).resolves.toBeUndefined();
  });
});
