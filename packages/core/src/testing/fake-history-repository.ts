/**
 * A `GitRepository` fake that behaves like a real history for the reads search performs: it answers
 * `rev-list` (with `--max-count` and `-- <paths>`) and `readRevisions` (with `--max-count` and
 * `--no-walk=unsorted <ids>`) from a list of commits, newest first. Search tests use it to assert which
 * commits were read, and the apps' tests use it to run the real `SearchService` without git.
 */
import type { GitRevision } from "../domain/models/revision.js";
import { parseObjectId, type ObjectId } from "../domain/primitives.js";
import type { GitCommand } from "../git/commands/types.js";
import type { LogOptions } from "../git/commands/index.js";
import type { OperationResult } from "../engines/git-repository.js";
import { FakeGitRepository } from "./fakes.js";

/** What a test says about one commit; everything else is filled in. */
export interface FakeCommitSpec {
  readonly subject: string;
  /** Message lines after the subject (a blank line is added between them). */
  readonly body?: string;
  readonly author?: string;
  readonly authorEmail?: string;
  /** Author time, Unix seconds. */
  readonly time?: number;
  /** Files this commit touches, for `rev-list -- <path>`. */
  readonly paths?: readonly string[];
}

/** The 40-hex id of the n-th fake commit (stable, so tests can name commits by number). */
export function fakeCommitId(n: number): ObjectId {
  return parseObjectId(n.toString(16).padStart(40, "0"));
}

/** A `GitRevision` for `spec`, with the id of commit number `n`. */
export function makeFakeRevision(n: number, spec: FakeCommitSpec): GitRevision {
  const hasBody = spec.body !== undefined && spec.body.length > 0;
  const time = spec.time ?? n;
  return {
    objectId: fakeCommitId(n),
    refs: [],
    parentIds: [],
    treeId: undefined,
    author: spec.author ?? "Alex Author",
    authorEmail: spec.authorEmail ?? "alex@example.com",
    authorUnixTime: time,
    committer: spec.author ?? "Alex Author",
    committerEmail: spec.authorEmail ?? "alex@example.com",
    commitUnixTime: time,
    subject: spec.subject,
    // Like the real parser: a body is stored (with the subject as its first line) only for multi-line messages
    body: hasBody ? `${spec.subject}\n\n${spec.body}` : undefined,
    hasMultiLineMessage: hasBody,
    notes: undefined,
    isAutostash: false,
    reflogSelector: undefined,
  };
}

export class FakeHistoryRepository extends FakeGitRepository {
  /** Commits, newest first; commit `n` of `specs[n - 1]`... see `setCommits`. */
  private commits: { readonly revision: GitRevision; readonly paths: readonly string[] }[] = [];

  /** Every `rev-list` argv this repository answered. */
  readonly revListCalls: (readonly string[])[] = [];

  /** Ids of every commit `readRevisions` returned, in order, one entry per call (to assert incremental reads). */
  readonly readIds: (readonly string[])[] = [];

  /** Replaces the history. `specs[0]` is the newest commit and gets the highest number. */
  setCommits(specs: readonly FakeCommitSpec[]): void {
    const total = specs.length;
    this.commits = specs.map((spec, index) => ({ revision: makeFakeRevision(total - index, spec), paths: spec.paths ?? [] }));
  }

  /** Adds `spec` as the new tip, numbered after the current newest commit. */
  pushCommit(spec: FakeCommitSpec): GitRevision {
    const number = this.commits.length === 0 ? 1 : this.numberOf(this.commits[0]?.revision) + 1;
    const entry = { revision: makeFakeRevision(number, spec), paths: spec.paths ?? [] };
    this.commits = [entry, ...this.commits];
    return entry.revision;
  }

  /** Drops the commit with `id`, as a rebase or branch deletion would. */
  removeCommit(id: string): void {
    this.commits = this.commits.filter((commit) => commit.revision.objectId !== id);
  }

  private numberOf(revision: GitRevision | undefined): number {
    return revision === undefined ? 0 : Number.parseInt(revision.objectId, 16);
  }

  override async *readRevisions(filter: LogOptions, signal?: AbortSignal): AsyncIterable<readonly GitRevision[]> {
    this.readRevisionCalls.push(filter);
    signal?.throwIfAborted();
    const extra = filter.extraArgs ?? [];
    let selected = this.commits.map((commit) => commit.revision);
    // `--no-walk=unsorted <ids…>` reads exactly those commits and nothing else
    if (extra.includes("--no-walk=unsorted")) {
      const ids = new Set(extra.filter((arg) => !arg.startsWith("-")));
      selected = selected.filter((revision) => ids.has(revision.objectId));
    }
    const limited = filter.maxCount === undefined ? selected : selected.slice(0, filter.maxCount);
    this.readIds.push(limited.map((revision) => revision.objectId));
    // Two batches, so a consumer that only handled the first batch would be caught
    const half = Math.ceil(limited.length / 2);
    yield await Promise.resolve(limited.slice(0, half));
    yield await Promise.resolve(limited.slice(half));
  }

  override execute(command: GitCommand): Promise<OperationResult> {
    this.executedCommands.push(command);
    const [verb, ...args] = command.argv;
    // Only `rev-list` is simulated; any other command gets the scripted default result
    if (verb !== "rev-list") {
      return Promise.resolve(this.executeResults.shift() ?? this.defaultExecuteResult);
    }
    this.revListCalls.push(args);
    const separator = args.indexOf("--");
    const paths = separator === -1 ? [] : args.slice(separator + 1);
    const maxCountArg = args.find((arg) => arg.startsWith("--max-count="));
    const maxCount = maxCountArg === undefined ? undefined : Number(maxCountArg.slice("--max-count=".length));
    // A pathspec keeps the commits touching a path equal to it or below it
    const touching = this.commits.filter((commit) => paths.length === 0 || commit.paths.some((file) => paths.some((path) => file === path || file.startsWith(path.endsWith("/") ? path : `${path}/`))));
    const ids = touching.slice(0, maxCount).map((commit) => commit.revision.objectId);
    return Promise.resolve({ kind: "succeeded", stdout: ids.join("\n"), stderr: "", exitCode: 0 });
  }
}
