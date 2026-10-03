/**
 * `RevisionService` (architect §4.6): streaming history per filter, graph layout, "latest request
 * wins" cancellation (convention §11.3). Original counterpart drives `RevisionGridControl`.
 */
import { previewRevisionBody, type GitRevision } from "../domain/models/revision.js";
import { tryParseObjectId, type ObjectId } from "../domain/primitives.js";
import { commands } from "../git/commands/index.js";
import { layoutRevisionGraph, type GraphRow } from "../features/graph/index.js";
import { buildLogOptionsFromFilter, type RevisionFilter } from "../features/revision-filter/index.js";
import type { GitRepository } from "../engines/git-repository.js";
import type { RepoChangedBus } from "./repo-changed-bus.js";

export interface RevisionPage {
  readonly revisions: readonly GitRevision[];
  readonly graph: readonly GraphRow[];
  /**
   * The checked-out commit (`rev-parse HEAD`), resolved with the page. Authoritative even on a
   * detached HEAD, where no branch ref names it; `undefined` on an unborn branch.
   */
  readonly headId?: ObjectId;
}

/**
 * The already-loaded rows for one query (everything but `maxCount`), so a "load more" that only
 * grows `maxCount` can fetch just the new tail instead of the whole history over again (H6:
 * 2026-09-26 desktop review — "each load more re-reads the whole history").
 */
interface RevisionCache {
  readonly baseKey: string;
  readonly revisions: readonly GitRevision[];
}

export class RevisionService {
  private readonly repository: GitRepository;
  /** The signal of the most recent call; an older call's result is dropped if a newer one started. */
  private latestSignal: AbortSignal | undefined;
  private cache: RevisionCache | undefined;

  constructor(repository: GitRepository, bus?: RepoChangedBus) {
    this.repository = repository;
    // Anything that could change the commit list (an operation, an external watcher tick, even a
    // plain focus refresh) invalidates the cache — reusing it is only safe when the *only*
    // difference between two calls is a bigger `maxCount` and nothing else happened in between.
    bus?.onChanged((event) => {
      // Working-tree/index edits never change the commit list: keep the rows already read
      if (event.reason !== "worktree") {
        this.cache = undefined;
      }
    });
  }

  /**
   * Reads revisions for `filter` and lays out the graph. "Latest request wins": if a newer call
   * starts before this one's stream finishes, this call's result is discarded (never returned).
   */
  async getRevisions(filter: RevisionFilter, signal?: AbortSignal): Promise<RevisionPage | undefined> {
    const mySignal = signal;
    this.latestSignal = mySignal;
    const { maxCount, ...baseOptions } = buildLogOptionsFromFilter(filter);
    const baseKey = JSON.stringify(baseOptions);
    const cached = this.cache?.baseKey === baseKey ? this.cache : undefined;

    let revisions: readonly GitRevision[];
    if (cached !== undefined && maxCount !== undefined && cached.revisions.length >= maxCount) {
      // Same query, same or smaller page: every row we need is already loaded — no git call at all.
      revisions = cached.revisions.slice(0, maxCount);
    } else if (cached !== undefined && maxCount !== undefined) {
      // Same query, bigger page ("load more"): fetch only the new tail and append.
      const already = cached.revisions.length;
      const appended: GitRevision[] = [];
      for await (const batch of this.repository.readRevisions({ ...baseOptions, skip: already, maxCount: maxCount - already }, mySignal)) {
        appended.push(...batch);
      }
      if (this.latestSignal !== mySignal) {
        return undefined;
      }
      revisions = [...cached.revisions, ...appended];
    } else {
      // First call for this query, or an unbounded one ("all history") — read it in full.
      const all: GitRevision[] = [];
      const fullOptions = maxCount === undefined ? baseOptions : { ...baseOptions, maxCount };
      for await (const batch of this.repository.readRevisions(fullOptions, mySignal)) {
        all.push(...batch);
      }
      if (this.latestSignal !== mySignal) {
        return undefined;
      }
      revisions = all;
    }

    this.cache = { baseKey, revisions };
    // The checked-out commit's line gets the graph's first column (`GraphLayoutOptions.priorityId`)
    const headId = await this.resolveHead();
    if (this.latestSignal !== mySignal) {
      return undefined;
    }
    // Laying out the graph over rows already in memory is pure computation (no process spawn, no
    // IPC) — cheap enough to always redo in full rather than trying to cache/patch it too.
    const graph = layoutRevisionGraph(revisions, undefined, { priorityId: headId });
    // The cache keeps full messages; only what is sent back is trimmed, when the caller asks
    const sent = filter.previewBodies === true ? revisions.map(previewRevisionBody) : revisions;
    return headId === undefined ? { revisions: sent, graph } : { revisions: sent, graph, headId };
  }

  /**
   * The position (0-based) of `objectId` in the history `filter` describes, looking at most `searchLimit`
   * commits deep, or `undefined` when it is not there. Lets a view that must show one commit (the checked-out
   * one after opening a repository) load the right number of rows in one read instead of growing the page
   * and re-reading until the commit turns up.
   */
  async locate(filter: RevisionFilter, objectId: ObjectId, searchLimit: number): Promise<number | undefined> {
    // Same query as the page (so the same order), but as many ids as `searchLimit` instead of the page's `maxCount`
    const result = await this.repository.execute(commands.revListIds({ ...buildLogOptionsFromFilter(filter), maxCount: searchLimit }));
    if (result.kind !== "succeeded") {
      return undefined;
    }
    const index = result.stdout.split("\n").indexOf(objectId);
    return index === -1 ? undefined : index;
  }

  /** HEAD's commit id; `undefined` on an unborn branch (nothing checked out to prioritize). */
  private async resolveHead(): Promise<ObjectId | undefined> {
    const result = await this.repository.execute(commands.revParse(["--verify", "--quiet", "HEAD^{commit}"]));
    if (result.kind !== "succeeded") {
      return undefined;
    }
    return tryParseObjectId(result.stdout.trim());
  }
}
