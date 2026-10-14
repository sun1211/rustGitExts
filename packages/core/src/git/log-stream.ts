/**
 * A `git log` kept open and read a page at a time (`GitModule.openLogStream`).
 *
 * Paging with `--skip` starts a new `git log` for every page, and with `--topo-order` (the grid's
 * order) git must sort the whole history before printing anything — so every "load more" paid for a
 * full history walk again: ~80 ms per page at 20k commits, ~0.9 s at 200k, whatever the page. One
 * process per query walks the history once; between pages it simply blocks writing to its stdout
 * pipe (nothing pulls from it), costing nothing until the next page is read.
 */
import { GitError } from "../errors/index.js";
import { redactArgv } from "../log/redact.js";
import type { GitRevision } from "../domain/models/revision.js";
import type { GitProcess, TextCodec } from "../interfaces/git-runner.js";
import { parseLogRecord } from "./parsers/log.js";

/** Revisions of one `git log`, read on demand. */
export interface RevisionStream {
  /** Up to `count` more revisions; fewer only once the history is exhausted (or the stream closed). */
  read(count: number): Promise<readonly GitRevision[]>;
  /** Every revision has been read: further reads return nothing. */
  readonly isExhausted: boolean;
  /** Stops git. A read in progress returns what it has. */
  close(): void;
}

/** NUL: git's `-z` record terminator, a single 0x00 byte in every encoding git writes a log in. */
const RECORD_END = 0;

export class GitLogStream implements RevisionStream {
  private readonly process: GitProcess;
  private readonly codec: TextCodec;
  private readonly encoding: string;
  private readonly argv: readonly string[];
  private readonly stdout: AsyncIterator<Uint8Array>;
  /** Drained from the start: git must never block on a full stderr pipe while stdout is paused. */
  private readonly stderr: Promise<Uint8Array[]>;
  /** Bytes after the last complete record (a record split across two chunks). */
  private pending: Uint8Array[] = [];
  /** Parsed, not yet handed out. */
  private parsed: GitRevision[] = [];
  /** Reads run one after another, so two pages never interleave their rows. */
  private queue: Promise<unknown> = Promise.resolve();
  private ended = false;
  private closed = false;

  constructor(process: GitProcess, codec: TextCodec, encoding: string, argv: readonly string[]) {
    this.process = process;
    this.codec = codec;
    this.encoding = encoding;
    this.argv = argv;
    this.stdout = process.stdout[Symbol.asyncIterator]();
    this.stderr = collect(process.stderr);
  }

  get isExhausted(): boolean {
    return (this.ended || this.closed) && this.parsed.length === 0;
  }

  read(count: number): Promise<readonly GitRevision[]> {
    const next = this.queue.then(() => this.readNow(count));
    // A failed read must not wedge the reads queued after it
    this.queue = next.catch(() => undefined);
    return next;
  }

  close(): void {
    if (this.closed) {
      return;
    }
    this.closed = true;
    this.process.kill();
    // Ends the stdout iteration, which also releases the pipe
    void this.stdout.return?.().catch(() => undefined);
  }

  private async readNow(count: number): Promise<readonly GitRevision[]> {
    while (this.parsed.length < count && !this.ended && !this.closed) {
      const chunk = await this.stdout.next();
      if (chunk.done === true) {
        await this.finish();
        break;
      }
      this.consume(chunk.value);
    }
    return this.parsed.splice(0, count);
  }

  /** Decodes and parses every complete record in `chunk` (plus the bytes left over from the last one). */
  private consume(chunk: Uint8Array): void {
    const last = chunk.lastIndexOf(RECORD_END);
    // No record ends in this chunk: keep it whole for the next
    if (last === -1) {
      this.pending.push(chunk);
      return;
    }
    // Decoded in one piece up to the last terminator: a multi-byte character can only be split at
    // the chunk boundary inside a record, and no record boundary falls in the middle of one
    const complete = concat([...this.pending, chunk.subarray(0, last)]);
    this.pending = last + 1 < chunk.length ? [chunk.slice(last + 1)] : [];
    for (const record of this.codec.decode(complete, this.encoding).split("\0")) {
      const revision = parseLogRecord(record);
      if (revision !== undefined) {
        this.parsed.push(revision);
      }
    }
  }

  /** git finished writing: parse a last unterminated record, and report a failure as `runGit` would. */
  private async finish(): Promise<void> {
    this.ended = true;
    if (this.pending.length > 0) {
      const revision = parseLogRecord(this.codec.decode(concat(this.pending), this.encoding));
      this.pending = [];
      if (revision !== undefined) {
        this.parsed.push(revision);
      }
    }
    const exit = await this.process.exit;
    // Killed by `close()`: not a failure, the caller stopped wanting the rest
    if (exit.code === 0 || this.closed) {
      return;
    }
    const stderr = this.codec.decode(concat(await this.stderr), this.encoding);
    throw new GitError(`git ${this.argv[0] ?? ""} exited with code ${exit.code}`, { exitCode: exit.code, redactedArgv: redactArgv(this.argv), stderr });
  }
}

async function collect(stream: AsyncIterable<Uint8Array>): Promise<Uint8Array[]> {
  const chunks: Uint8Array[] = [];
  for await (const chunk of stream) {
    chunks.push(chunk);
  }
  return chunks;
}

function concat(chunks: readonly Uint8Array[]): Uint8Array {
  if (chunks.length === 1) {
    return chunks[0] as Uint8Array;
  }
  let total = 0;
  for (const chunk of chunks) {
    total += chunk.length;
  }
  const result = new Uint8Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    result.set(chunk, offset);
    offset += chunk.length;
  }
  return result;
}
