/**
 * `RevisionService` (architect §4.6): streaming history per filter, graph layout, "latest request
 * wins" cancellation (convention §11.3). Original counterpart drives `RevisionGridControl`.
 */
import { previewRevisionBody, type GitRevision } from "../domain/models/revision.js";
import { tryParseObjectId, type ObjectId } from "../domain/primitives.js";
import { commands } from "../git/commands/index.js";
import { IncrementalGraphLayout, type GraphRow } from "../features/graph/index.js";
import { buildLogOptionsFromFilter, type RevisionFilter } from "../features/revision-filter/index.js";
import { isSameData } from "../features/data/same-data.js";
import type { GitRepository } from "../engines/git-repository.js";
import type { LogOptions } from "../git/commands/index.js";
import type { RevisionStream } from "../git/log-stream.js";
import { isHistoryAffecting, type RepoChangedBus } from "./repo-changed-bus.js";

export interface RevisionPage {
  readonly revisions: readonly GitRevision[];
  readonly graph: readonly GraphRow[];
  /**
   * The checked-out commit (`rev-parse HEAD`), resolved with the page. Authoritative even on a
   * detached HEAD, where no branch ref names it; `undefined` on an unborn branch.
   */
  readonly headId?: ObjectId;
  /**
   * Set when the call opted in to incremental pages (`IncrementalPageOptions`): names this page, so the
   * next call can pass it back as its `base`.
   */
  readonly token?: string;
  /**
   * With a valid `base`: how many leading rows of the base page are unchanged. `revisions` and `graph`
   * then hold only the rows after them, and the caller keeps its own first `reused` rows.
   */
  readonly reused?: number;
}

/** The page a caller already holds: the `token` it came with and how many rows of it the caller kept. */
export interface RevisionPageBase {
  readonly token: string;
  readonly count: number;
}

/**
 * Opts a caller that keeps the rows it was sent (the revision grid) in to incremental pages. Every
 * "load more" and every refresh after a repository event used to send the whole loaded history again
 * (tens of megabytes to serialize across IPC at 50k rows, for a page that adds 1000 new rows or
 * changes none); with the previous page as `base`, only the rows that differ from it are sent.
 */
export interface IncrementalPageOptions {
  readonly base?: RevisionPageBase | undefined;
}

/** The last page returned to an incremental caller: what a `base` naming `token` refers to. */
interface SentPage {
  readonly token: string;
  readonly revisions: readonly GitRevision[];
  readonly graph: readonly GraphRow[];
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

/** How many queries keep their `git log` open at once: the grid's, plus a dialog's or two in between. */
const MAX_OPEN_QUERIES = 3;

/**
 * One query's history read from a single open `git log` (`GitRepository.openRevisionStream`): the rows
 * read so far, and the stream positioned right after them, so a bigger page only reads the rows it
 * adds — git never walks the history again for it, which `--skip` paging made it do on every page.
 */
class StreamedQuery {
  readonly stream: RevisionStream;
  /** Its graph, laid out only for the rows each page adds (see `IncrementalGraphLayout`). */
  readonly layout = new IncrementalGraphLayout();
  private readonly rows: GitRevision[] = [];
  /** Takes run one after another: each continues where the previous left the stream. */
  private queue: Promise<unknown> = Promise.resolve();

  /**
   * `transform` is applied to each row as it is read, and only its result is kept. A preview query (the grid's) keeps
   * trimmed copies, so the full commit messages of everything the user scrolled past never stay in memory: nothing
   * asks for them (the Commit tab reads the full message of the one selected commit on demand).
   */
  private readonly transform: (revision: GitRevision) => GitRevision;

  constructor(stream: RevisionStream, transform: (revision: GitRevision) => GitRevision = (revision) => revision) {
    this.stream = stream;
    this.transform = transform;
  }

  /** The first `count` rows of the history (fewer when it is shorter), reading only those not read yet. */
  take(count: number): Promise<readonly GitRevision[]> {
    const next = this.queue.then(async () => {
      while (this.rows.length < count && !this.stream.isExhausted) {
        const batch = await this.stream.read(count - this.rows.length);
        // Nothing more came: the history ended, or the stream was closed under us
        if (batch.length === 0) {
          break;
        }
        // A loop, not `push(...batch)`: a page of tens of thousands of rows would overflow the call stack
        for (const revision of batch) {
          this.rows.push(this.transform(revision));
        }
      }
      return this.rows.slice(0, count);
    });
    this.queue = next.catch(() => undefined);
    return next;
  }
}

export class RevisionService {
  private readonly repository: GitRepository;
  /** The signal of the most recent call; an older call's result is dropped if a newer one started. */
  private latestSignal: AbortSignal | undefined;
  private cache: RevisionCache | undefined;
  /** Open queries by `baseKey`, least recently used first (engines with `openRevisionStream` only). */
  private readonly streamed = new Map<string, StreamedQuery>();
  /** The graph of the `--skip`-paged query (engines without a stream). */
  private readonly pagedLayout = new IncrementalGraphLayout();
  /**
   * Each revision's trimmed copy (`previewBodies`), made once: a row sent again is then the very same
   * object, which is what makes comparing it with the base page (`countSameLeadingRows`) instant.
   */
  private readonly previews = new WeakMap<GitRevision, GitRevision>();
  /** Only incremental callers set it, so one-off reads (dialogs, pickers) never displace the grid's base. */
  private lastSent: SentPage | undefined;
  /**
   * HEAD's commit, resolved once per change instead of once per page (`rev-parse` ran for every "load more" and every
   * refresh). The promise itself is cached, so callers that start together share one process. Cleared by every
   * history-affecting event: HEAD can only move through a ref or the HEAD file, and those always raise a `watcher` or
   * `operation` event. A working-tree save or a config change cannot move it.
   */
  private headCache: Promise<ObjectId | undefined> | undefined;
  /** Resolves the first time a page is returned: the commit-graph write waits for it (see `scheduleCommitGraph`). */
  private markFirstPageServed: () => void = () => undefined;
  private readonly firstPage: Promise<void> = new Promise<void>((resolve) => {
    this.markFirstPageServed = resolve;
  });
  private sentCount = 0;
  /**
   * Prefix of this service's tokens. A caller may hold a token from another repository's service (it
   * switched repositories) or from an earlier process (a reloaded host): such a token must never name
   * one of our pages, or the rows reused from it would be another history's.
   */
  private readonly tokenPrefix = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}-`;

  constructor(repository: GitRepository, bus?: RepoChangedBus) {
    this.repository = repository;
    // Anything that could change the commit list (an operation, an external watcher tick, even a
    // plain focus refresh) invalidates the cache — reusing it is only safe when the *only*
    // difference between two calls is a bigger `maxCount` and nothing else happened in between.
    bus?.onChanged((event) => {
      // Working-tree/index edits and config changes never move a commit or a ref: keep the rows already read
      if (isHistoryAffecting(event.reason)) {
        this.cache = undefined;
        this.headCache = undefined;
        this.closeStreams();
      }
    });
  }

  /**
   * Resolves the first time `getRevisions` returns a page for this session (never, if none is asked). Background work
   * that would compete with that first read, like writing the commit-graph, starts after it.
   */
  firstPageServed(): Promise<void> {
    return this.firstPage;
  }

  /**
   * Stops every `git log` still open and forgets the rows read. The service stays usable: the next `getRevisions`
   * opens a stream again. A background repository tab calls this after a while (docs/plan/04-performance R5-01).
   */
  releaseStreams(): void {
    this.cache = undefined;
    this.closeStreams();
    // The last page sent to the grid held the same rows (up to the whole loaded history): forgetting it is what lets them go.
    // The next incremental call finds no base and gets its page whole, once (docs/issues/desktop-resource-use-long-run.md)
    this.lastSent = undefined;
  }

  /** Stops every `git log` still open (the repository was closed). */
  dispose(): void {
    this.releaseStreams();
  }

  /**
   * Reads revisions for `filter` and lays out the graph. "Latest request wins": if a newer call
   * starts before this one's stream finishes, this call's result is discarded (never returned).
   */
  async getRevisions(filter: RevisionFilter, signal?: AbortSignal, incremental?: IncrementalPageOptions): Promise<RevisionPage | undefined> {
    const mySignal = signal;
    this.latestSignal = mySignal;
    const { maxCount, ...baseOptions } = buildLogOptionsFromFilter(filter);
    // A preview query (the grid's) and a full one (a dialog's) never share a stream: one keeps trimmed rows, the other whole ones
    const isPreview = filter.previewBodies === true;
    const baseKey = JSON.stringify({ ...baseOptions, preview: isPreview });
    const cached = this.cache?.baseKey === baseKey ? this.cache : undefined;
    // The checked-out commit's line gets the graph's first column (`GraphLayoutOptions.priorityId`).
    // Resolved alongside the log read rather than after it: one git process less on the critical path.
    const headPromise = this.getHead();
    // Awaited below; this only keeps a failure that lands while the log is still being read from being
    // reported as unhandled (the `await` still rethrows it)
    headPromise.catch(() => undefined);

    let revisions: readonly GitRevision[];
    let layout = this.pagedLayout;
    if (this.repository.openRevisionStream !== undefined && maxCount !== undefined) {
      const query = await this.readStreamed(baseKey, baseOptions, maxCount, isPreview);
      revisions = query.revisions;
      layout = query.layout;
      if (this.latestSignal !== mySignal) {
        return undefined;
      }
    } else if (cached !== undefined && maxCount !== undefined && cached.revisions.length >= maxCount) {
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

    // The streamed path keeps its own rows (`StreamedQuery`)
    if (this.repository.openRevisionStream === undefined || maxCount === undefined) {
      this.cache = { baseKey, revisions };
    }
    const headId = await headPromise;
    if (this.latestSignal !== mySignal) {
      return undefined;
    }
    // Only the rows this page adds are laid out; the rest keep the rows (the same objects) laid out before
    const graph = layout.layout(revisions, { priorityId: headId });
    // A streamed preview query already holds trimmed rows. The other paths keep full messages in their cache and
    // trim what is sent back, when the caller asks
    const isStreamed = this.repository.openRevisionStream !== undefined && maxCount !== undefined;
    const sent = isPreview && !isStreamed ? revisions.map((revision) => this.previewOf(revision)) : revisions;
    const page: RevisionPage = headId === undefined ? { revisions: sent, graph } : { revisions: sent, graph, headId };
    this.markFirstPageServed();
    if (incremental === undefined) {
      return page;
    }
    return this.toIncrementalPage(page, incremental.base);
  }

  /**
   * `page` as the rows that differ from `base`. Rows are compared by content, not by where they came
   * from: a refresh after a repository event re-reads the history from scratch, yet usually yields the
   * very same rows, which then need not be sent again. Anything differing (a new commit on top shifts
   * every row; a lane that moved) ends the reused stretch, and everything from there on is sent.
   */
  private toIncrementalPage(page: RevisionPage, base: RevisionPageBase | undefined): RevisionPage {
    const previous = this.lastSent;
    this.sentCount += 1;
    const token = `${this.tokenPrefix}${this.sentCount}`;
    this.lastSent = { token, revisions: page.revisions, graph: page.graph };
    // No base, or not the page we last sent (another caller's, or one we no longer hold): send it whole
    if (base === undefined || previous === undefined || previous.token !== base.token) {
      return { ...page, token };
    }
    const reused = countSameLeadingRows(previous, page, Math.min(base.count, previous.revisions.length));
    if (reused === 0) {
      return { ...page, token };
    }
    return { ...page, revisions: page.revisions.slice(reused), graph: page.graph.slice(reused), token, reused };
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

  /**
   * The first `maxCount` rows of the query from its open `git log`, opening one if needed. A read that a
   * repository event cut short (its stream was closed and dropped meanwhile) is read again from a fresh
   * stream, so a caller never gets a page truncated by an unrelated refresh.
   */
  private async readStreamed(baseKey: string, options: LogOptions, maxCount: number, isPreview: boolean): Promise<{ readonly revisions: readonly GitRevision[]; readonly layout: IncrementalGraphLayout }> {
    let result = { revisions: [] as readonly GitRevision[], layout: this.pagedLayout };
    for (let attempt = 0; attempt < 3; attempt += 1) {
      const query = this.openQuery(baseKey, options, isPreview);
      try {
        result = { revisions: await query.take(maxCount), layout: query.layout };
      } catch (error) {
        // A failed git (an unborn branch, a bad revision) leaves nothing to continue from
        this.dropQuery(baseKey, query);
        throw error;
      }
      if (this.streamed.get(baseKey) === query) {
        return result;
      }
    }
    return result;
  }

  private previewOf(revision: GitRevision): GitRevision {
    let preview = this.previews.get(revision);
    if (preview === undefined) {
      preview = previewRevisionBody(revision);
      this.previews.set(revision, preview);
    }
    return preview;
  }

  private openQuery(baseKey: string, options: LogOptions, isPreview: boolean): StreamedQuery {
    const existing = this.streamed.get(baseKey);
    if (existing !== undefined) {
      // Most recently used goes last
      this.streamed.delete(baseKey);
      this.streamed.set(baseKey, existing);
      return existing;
    }
    const stream = this.repository.openRevisionStream?.(options);
    // Only reached for an engine that streams (see `getRevisions`)
    if (stream === undefined) {
      throw new Error("This engine cannot stream its history.");
    }
    const query = new StreamedQuery(stream, isPreview ? (revision) => this.previewOf(revision) : undefined);
    this.streamed.set(baseKey, query);
    // Beyond the limit the least recently used query's git is stopped
    for (const [key, old] of this.streamed) {
      if (this.streamed.size <= MAX_OPEN_QUERIES) {
        break;
      }
      this.dropQuery(key, old);
    }
    return query;
  }

  private dropQuery(baseKey: string, query: StreamedQuery): void {
    query.stream.close();
    if (this.streamed.get(baseKey) === query) {
      this.streamed.delete(baseKey);
    }
  }

  private closeStreams(): void {
    for (const query of this.streamed.values()) {
      query.stream.close();
    }
    this.streamed.clear();
  }

  /** HEAD's commit id, from the cache while no history change happened since it was resolved. */
  private getHead(): Promise<ObjectId | undefined> {
    if (this.headCache === undefined) {
      const pending = this.resolveHead();
      this.headCache = pending;
      // A failed resolution must not be remembered: the next call tries again
      pending.catch(() => {
        if (this.headCache === pending) {
          this.headCache = undefined;
        }
      });
    }
    return this.headCache;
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

/** How many leading rows (revision and layout) of `page` are the same as `previous`'s, looking at most `limit` deep. */
function countSameLeadingRows(previous: SentPage, page: RevisionPage, limit: number): number {
  const end = Math.min(limit, page.revisions.length, page.graph.length);
  let index = 0;
  while (index < end && isSameData(previous.revisions[index], page.revisions[index]) && isSameData(previous.graph[index], page.graph[index])) {
    index += 1;
  }
  return index;
}
