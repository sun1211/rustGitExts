import { describe, expect, it } from "vitest";
import { GitLogStream } from "../../src/git/log-stream.js";
import { GitError } from "../../src/errors/index.js";
import type { GitProcess } from "../../src/interfaces/git-runner.js";
import { identityTextCodec } from "../support/identity-text-codec.js";

/** A `git log -z` record in the Contract format for commit number `n` (40-hex id, parent n-1). */
function record(n: number, subject: string): string {
  const id = n.toString(16).padStart(40, "0");
  const parent = n > 1 ? (n - 1).toString(16).padStart(40, "0") : "";
  return [id, "f".repeat(40), parent, "1700000000", "1700000000", "Ann", "ann@example.com", "Ann", "ann@example.com", subject].join("\n") + "\n\0";
}

/** A process whose stdout yields `bytes` cut into `chunkSize`-byte pieces, recording how far it was read. */
function fakeProcess(bytes: Uint8Array, chunkSize: number, exitCode = 0, stderr = ""): GitProcess & { readonly pulled: () => number; readonly killed: () => boolean } {
  let pulled = 0;
  let killed = false;
  return {
    stdout: {
      async *[Symbol.asyncIterator]() {
        for (let offset = 0; offset < bytes.length && !killed; offset += chunkSize) {
          pulled += 1;
          yield bytes.slice(offset, offset + chunkSize);
        }
      },
    },
    stderr: {
      async *[Symbol.asyncIterator]() {
        if (stderr.length > 0) {
          yield new TextEncoder().encode(stderr);
        }
      },
    },
    exit: Promise.resolve({ code: exitCode }),
    kill: () => {
      killed = true;
    },
    pulled: () => pulled,
    killed: () => killed,
  };
}

function history(count: number): Uint8Array {
  let text = "";
  for (let n = count; n >= 1; n -= 1) {
    // Multi-byte characters, so some chunk boundaries fall inside one
    text += record(n, `Commit ${n} — résumé 漢字`);
  }
  return new TextEncoder().encode(text);
}

describe("GitLogStream", () => {
  it("parses records split across chunks anywhere, even inside a multi-byte character", async () => {
    for (const chunkSize of [1, 7, 64, 1000]) {
      const stream = new GitLogStream(fakeProcess(history(30), chunkSize), identityTextCodec, "utf-8", ["log"]);
      const page = await stream.read(30);
      expect(page.map((revision) => revision.subject)).toEqual(Array.from({ length: 30 }, (_, index) => `Commit ${30 - index} — résumé 漢字`));
      expect(page[0]?.parentIds).toEqual([(29).toString(16).padStart(40, "0")]);
    }
  });

  it("reads only as far as the page needs, and continues where it stopped", async () => {
    const process = fakeProcess(history(100), 256);
    const stream = new GitLogStream(process, identityTextCodec, "utf-8", ["log"]);
    const first = await stream.read(10);
    expect(first.map((revision) => revision.subject.split(" ")[1])).toEqual(["100", "99", "98", "97", "96", "95", "94", "93", "92", "91"]);
    const pulledAfterFirst = process.pulled();
    expect(pulledAfterFirst).toBeLessThan(10);
    const second = await stream.read(10);
    expect(second[0]?.subject.startsWith("Commit 90 ")).toBe(true);
    expect(stream.isExhausted).toBe(false);
  });

  it("returns what is left and reports exhaustion at the end of the history", async () => {
    const stream = new GitLogStream(fakeProcess(history(5), 50), identityTextCodec, "utf-8", ["log"]);
    expect(await stream.read(3)).toHaveLength(3);
    expect(await stream.read(10)).toHaveLength(2);
    expect(stream.isExhausted).toBe(true);
    expect(await stream.read(10)).toEqual([]);
  });

  it("keeps concurrent reads in order: each page continues after the previous one", async () => {
    const stream = new GitLogStream(fakeProcess(history(20), 30), identityTextCodec, "utf-8", ["log"]);
    const [a, b] = await Promise.all([stream.read(5), stream.read(5)]);
    expect(a.map((revision) => revision.subject.split(" ")[1])).toEqual(["20", "19", "18", "17", "16"]);
    expect(b.map((revision) => revision.subject.split(" ")[1])).toEqual(["15", "14", "13", "12", "11"]);
  });

  it("throws a GitError with git's stderr when git fails", async () => {
    const stream = new GitLogStream(fakeProcess(new Uint8Array(), 10, 128, "fatal: your current branch 'main' does not have any commits yet"), identityTextCodec, "utf-8", ["log"]);
    const error = await stream.read(10).catch((caught: unknown) => caught);
    expect(error).toBeInstanceOf(GitError);
    expect((error as GitError).exitCode).toBe(128);
    expect((error as GitError).stderr).toContain("does not have any commits yet");
  });

  it("stops git on close; a closed stream reads nothing and is not a failure", async () => {
    const process = fakeProcess(history(50), 100);
    const stream = new GitLogStream(process, identityTextCodec, "utf-8", ["log"]);
    await stream.read(2);
    stream.close();
    expect(process.killed()).toBe(true);
    // Only rows already parsed before the close can still come out; git is never read again
    const pulled = process.pulled();
    const rest = await stream.read(1000);
    expect(rest.length).toBeLessThan(48);
    expect(process.pulled()).toBe(pulled);
    expect(stream.isExhausted).toBe(true);
    expect(await stream.read(10)).toEqual([]);
  });
});
