/**
 * `SearchService` (ADR 0019): hybrid commit search. One query runs up to three retrievers over an
 * in-memory index of the repository's recent commits and fuses their rankings:
 *
 *   exact    a typed SHA (prefix) or a ref name → that commit, ahead of everything else
 *   lexical  BM25 over subject, message and author, with prefix expansion (`ret` → `retry`)
 *   semantic cosine similarity of embeddings (opt-in per request)
 *
 * The index is built lazily on the first search and kept fresh incrementally: a repository change
 * only reads the commits it added. Searching is read-only (it never fires `RepoChangedBus`) and never
 * changes the existing filter / find flows: this is an additional surface.
 */
import type { GitRevision } from "../domain/models/revision.js";
import type { SearchHit, SearchIndexStatus, SearchNotice, SearchRequest, SearchResponse, SearchScope, SearchSignal } from "../domain/models/search.js";
import { isValidObjectIdHex, type ObjectId } from "../domain/primitives.js";
import type { GitRepository } from "../engines/git-repository.js";
import type { GitRef } from "../domain/models/refs.js";
import { commands } from "../git/commands/index.js";
import {
  Bm25Index,
  HashingEmbeddingProvider,
  SEARCH_BATCH_SIZE,
  SEARCH_CANDIDATE_LIMIT,
  SEARCH_COMPACT_HOLE_RATIO,
  SEARCH_YIELD_EVERY,
  SEARCH_DEFAULT_RESULTS,
  SEARCH_EXACT_WEIGHT,
  SEARCH_INCREMENTAL_CHUNK,
  SEARCH_INCREMENTAL_MAX_MISSING,
  SEARCH_INDEX_WINDOW,
  SEARCH_MAX_RESULTS,
  SEARCH_SHA_MAX_MATCHES,
  SEARCH_SHA_MIN_LENGTH,
  SEARCH_SHA_SHORT_MIN_LENGTH,
  VectorIndex,
  containsLiteral,
  cutSnippet,
  embeddingTextOf,
  fuseSignals,
  highlightRanges,
  needlesOf,
  parseSearchQuery,
  removeStopWords,
  termFrequencies,
  toSearchDoc,
  tokenize,
  type FusedItem,
  type LiteralOptions,
  type ParsedQuery,
  type SearchDoc,
  type WeightedTerm,
} from "../features/search/index.js";
import type { EmbeddingProvider } from "../interfaces/embedding-provider.js";
import { isHistoryAffecting, type RepoChangedBus } from "./repo-changed-bus.js";
import type { Unsubscribe } from "./event-bus.js";

export interface SearchServiceOptions {
  /** Repository events; any change to history or refs makes the index refresh on the next search. */
  readonly bus?: RepoChangedBus;
  /** The semantic provider; defaults to the built-in offline one (`HashingEmbeddingProvider`). */
  readonly embeddings?: EmbeddingProvider;
  /** Overrides `SEARCH_INDEX_WINDOW` (tests use a tiny window). */
  readonly indexWindow?: number;
}

/** Lets queued work (input, timers, IPC) run before the next slice of an index build. */
const yieldToEventLoop = (): Promise<void> => new Promise((resolve) => setTimeout(resolve, 0));

/** Weight of a prefix expansion relative to the word as typed: `ret` → `retry` counts, but less than `ret` itself. */
const PREFIX_TERM_WEIGHT = 0.4;

/** The index of one scope: documents, their BM25 postings and (once asked for) their vectors. */
interface ScopeIndex {
  /** ordinal → document; `undefined` where a commit left the history. Ordinals are not reused until the index is compacted. */
  readonly docs: (SearchDoc | undefined)[];
  readonly ordinalById: Map<string, number>;
  readonly bm25: Bm25Index;
  vectors: VectorIndex | undefined;
  vectorModelId: string | undefined;
  /** The embedding run in progress, shared by concurrent searches so no commit is embedded twice. */
  vectorBuild: Promise<void> | undefined;
  /** The `generation` this index reflects. */
  builtGeneration: number;
  /** The history is longer than the window. */
  isTruncated: boolean;
}

export class SearchService {
  private readonly repository: GitRepository;
  private readonly embeddings: EmbeddingProvider;
  private readonly window: number;
  private readonly unsubscribe: Unsubscribe | undefined;
  private readonly indexes = new Map<SearchScope, ScopeIndex>();
  private readonly builds = new Map<SearchScope, Promise<ScopeIndex>>();
  /** Bumped on every history/refs change; an index built at an older generation is refreshed before use. */
  private generation = 0;
  private refsCache: { readonly generation: number; readonly refs: readonly GitRef[] } | undefined;
  /** The signal of the most recent search; an older search's result is dropped when a newer one started. */
  private latestSignal: AbortSignal | undefined;
  private isDisposed = false;

  constructor(repository: GitRepository, options: SearchServiceOptions = {}) {
    this.repository = repository;
    this.embeddings = options.embeddings ?? new HashingEmbeddingProvider();
    this.window = options.indexWindow ?? SEARCH_INDEX_WINDOW;
    // Working-tree, index and config changes never change the commit list, so they keep the index (like RevisionService)
    this.unsubscribe = options.bus?.onChanged((event) => {
      if (isHistoryAffecting(event.reason)) {
        this.generation += 1;
        this.refsCache = undefined;
      }
    });
  }

  /**
   * Drops the index and the cached refs but keeps the service usable (docs/plan/04-performance R5-01): the next search
   * builds the index again, lazily. Unlike `dispose` it keeps the bus subscription and does not end the service, so a
   * repository tab that has been in the background for a while gives its memory back (up to 20,000 documents, and
   * their vectors once semantic search was used) and still searches when the user comes back.
   */
  releaseIndex(): void {
    this.indexes.clear();
    this.builds.clear();
    this.refsCache = undefined;
    // A build still in flight finishes into an index nobody asked for: bumping the generation makes it a stale one
    this.generation += 1;
  }

  /** Releases the index memory and stops listening (the repository was closed). */
  dispose(): void {
    this.isDisposed = true;
    this.unsubscribe?.();
    this.indexes.clear();
    this.builds.clear();
  }

  /**
   * Searches the commits of `request.scope`. Resolves `undefined` when a newer search started meanwhile
   * ("latest request wins", convention §11.3), so a slow search never overwrites a newer one's results.
   */
  async search(request: SearchRequest, signal?: AbortSignal): Promise<SearchResponse | undefined> {
    this.latestSignal = signal;
    const mySignal = signal;
    const notices: SearchNotice[] = [];
    // 1. Parse the text and clamp the page size to the named limits
    const parsed = parseSearchQuery(request.query);
    notices.push(...parsed.notices);
    const limit = Math.max(1, Math.min(SEARCH_MAX_RESULTS, Math.floor(request.limit ?? SEARCH_DEFAULT_RESULTS)));
    const options: LiteralOptions = { matchCase: request.matchCase, wholeWord: request.wholeWord };

    // 2. Nothing to look for and nothing to filter by: answer without touching git or the index
    if (parsed.hasNoText && !parsed.hasFilters) {
      return { hits: [], poolSize: 0, status: this.statusOf(this.indexes.get(request.scope)), notices };
    }

    // 3. The index of this scope, refreshed when the repository changed since it was built
    const index = await this.ensureIndex(request.scope, signal);
    if (this.latestSignal !== mySignal) {
      return undefined;
    }

    // 4. The filter every signal applies before ranking (convention: filters inside each retriever)
    const pathIds = await this.resolvePathFilter(request.scope, parsed);
    if (this.latestSignal !== mySignal) {
      return undefined;
    }
    const accepts = this.buildAcceptor(index, parsed, pathIds, options);

    // 5. A query of only operators lists the newest commits that pass them; there is no ranking to fuse
    if (parsed.hasNoText) {
      const hits = this.listFiltered(index, accepts, limit);
      return { hits: hits.items, poolSize: hits.total, status: this.statusOf(index), notices: this.withWindowNotice(index, notices) };
    }

    // 6. The signals, each over the same accepted set and the same fixed candidate pool
    const inputs: { signal: SearchSignal; weight: number; ranked: { id: string; score: number }[] }[] = [];
    const tieBreak = (ordinal: number): string => index.docs[ordinal]?.id ?? "";
    const exact = await this.exactCandidates(index, parsed, accepts);
    if (exact.length > 0) {
      inputs.push({ signal: "exact", weight: SEARCH_EXACT_WEIGHT, ranked: exact });
    }
    const lexical = this.lexicalCandidates(index, parsed, request, options, accepts, tieBreak);
    if (lexical.length > 0) {
      inputs.push({ signal: "lexical", weight: 1, ranked: lexical });
    }
    if (request.semantic) {
      const semantic = await this.semanticCandidates(index, parsed, accepts, tieBreak, signal, notices);
      if (semantic.length > 0) {
        inputs.push({ signal: "semantic", weight: 1, ranked: semantic });
      }
    }
    if (this.latestSignal !== mySignal) {
      return undefined;
    }

    // 7. Fuse by rank (a union, ties by id) and turn the top of the list into hits
    const fused = fuseSignals(inputs);
    const needles = this.highlightNeedles(parsed);
    const hits: SearchHit[] = [];
    for (const item of fused.slice(0, limit)) {
      const hit = this.toHit(index, item, needles, options);
      if (hit !== undefined) {
        hits.push(hit);
      }
    }
    return { hits, poolSize: fused.length, status: this.statusOf(index), notices: this.withWindowNotice(index, notices) };
  }

  // ---------------------------------------------------------------------------------------------
  // Index lifecycle
  // ---------------------------------------------------------------------------------------------

  /** The scope's index, built or refreshed first when missing or older than the last repository change. */
  private async ensureIndex(scope: SearchScope, signal: AbortSignal | undefined): Promise<ScopeIndex> {
    const existing = this.indexes.get(scope);
    // Fresh: nothing changed since it was built
    if (existing !== undefined && existing.builtGeneration === this.generation) {
      return existing;
    }
    // Concurrent searches share one build instead of each reading the history
    let build = this.builds.get(scope);
    if (build === undefined) {
      build = this.refresh(scope).finally(() => {
        this.builds.delete(scope);
      });
      this.builds.set(scope, build);
    }
    return this.waitFor(build, signal);
  }

  /** `promise`, or a rejection as soon as `signal` aborts (the build itself keeps going for the next search). */
  private waitFor<T>(promise: Promise<T>, signal: AbortSignal | undefined): Promise<T> {
    if (signal === undefined) {
      return promise;
    }
    return new Promise<T>((resolve, reject) => {
      if (signal.aborted) {
        reject(signal.reason);
        return;
      }
      const onAbort = (): void => reject(signal.reason);
      signal.addEventListener("abort", onAbort);
      promise.then(
        (value) => {
          signal.removeEventListener("abort", onAbort);
          resolve(value);
        },
        (error: unknown) => {
          signal.removeEventListener("abort", onAbort);
          reject(error);
        },
      );
    });
  }

  /** Brings the scope's index up to date with the repository and returns it. */
  private async refresh(scope: SearchScope): Promise<ScopeIndex> {
    // Generation first: a change that lands while we read must leave the index marked stale
    const generation = this.generation;
    const previous = this.indexes.get(scope);
    // `HEAD` alone fails on rev-list in some states; both forms are explicit revisions
    const scopeArgs = scope === "all-branches" ? ["--all"] : ["HEAD"];

    // 1. The ids the index must hold now: one cheap `rev-list`, one commit past the window to detect truncation
    const live = await this.readLiveIds(scopeArgs, this.window + 1);
    const isTruncated = live.length > this.window;
    const liveIds = live.slice(0, this.window);
    const liveSet = new Set(liveIds);

    // 2. Few new commits: read just those. First build, or a big change (a pull): stream the whole window afresh
    const missing = previous === undefined ? liveIds : liveIds.filter((id) => !previous.ordinalById.has(id));
    let index: ScopeIndex;
    if (liveIds.length === 0) {
      // Nothing to read: an unborn branch or an empty repository. `git log` would fail there (exit 128), and
      // there is nothing in it to index anyway; step 3 clears whatever an earlier build held
      index = previous ?? this.createIndex();
    } else if (previous === undefined || missing.length > SEARCH_INCREMENTAL_MAX_MISSING) {
      index = this.createIndex();
      await this.readWindow(index, scopeArgs);
    } else {
      index = previous;
      await this.readMissing(index, missing);
    }

    // 3. Commits that left the history (a rebase, a deleted branch) leave the index too
    for (const [id, ordinal] of [...index.ordinalById]) {
      if (!liveSet.has(id)) {
        this.removeDoc(index, id, ordinal);
      }
    }
    // Many holes (a long session with rebases): renumber the live documents, so the arrays and postings stop growing
    if (this.shouldCompact(index)) {
      index = await this.compact(index);
    }
    index.isTruncated = isTruncated;
    index.builtGeneration = generation;
    // The service may have been disposed while the history was read: do not resurrect its memory
    if (!this.isDisposed) {
      this.indexes.set(scope, index);
    }
    return index;
  }

  /** More than a quarter of the ordinals are holes, and no embedding run is using them (it holds ordinals). */
  private shouldCompact(index: ScopeIndex): boolean {
    const holes = index.docs.length - index.ordinalById.size;
    return index.docs.length > 0 && holes / index.docs.length > SEARCH_COMPACT_HOLE_RATIO && index.vectorBuild === undefined;
  }

  /**
   * A new index holding only the live documents, renumbered from 0: BM25 postings rebuilt from the documents' own
   * text (no git read), vectors moved to their new ordinals. Results cannot change: BM25 statistics depend only on the
   * live documents, and hits are ids, not ordinals. A NEW object, so a search that is running keeps the old, consistent
   * index; it also yields to the event loop every `SEARCH_YIELD_EVERY` documents.
   */
  private async compact(index: ScopeIndex): Promise<ScopeIndex> {
    const compacted = this.createIndex();
    compacted.vectorModelId = index.vectorModelId;
    compacted.vectors = index.vectors === undefined ? undefined : new VectorIndex(index.vectors.dimensions);
    let sinceYield = 0;
    for (const [oldOrdinal, doc] of index.docs.entries()) {
      if (doc === undefined) {
        continue;
      }
      const ordinal = compacted.docs.length;
      compacted.docs.push(doc);
      compacted.ordinalById.set(doc.id, ordinal);
      compacted.bm25.add(ordinal, termFrequencies(doc));
      const vector = index.vectors?.get(oldOrdinal);
      if (vector !== undefined) {
        compacted.vectors?.set(ordinal, vector);
      }
      sinceYield += 1;
      if (sinceYield >= SEARCH_YIELD_EVERY) {
        sinceYield = 0;
        await yieldToEventLoop();
      }
    }
    return compacted;
  }

  private createIndex(): ScopeIndex {
    return {
      docs: [],
      ordinalById: new Map(),
      bm25: new Bm25Index(),
      vectors: undefined,
      vectorModelId: undefined,
      vectorBuild: undefined,
      builtGeneration: -1,
      isTruncated: false,
    };
  }

  /** The commit ids `git rev-list` yields for `scopeArgs`, newest first, at most `maxCount`. */
  private async readLiveIds(scopeArgs: readonly string[], maxCount: number): Promise<string[]> {
    const result = await this.repository.execute(commands.revListIds({ extraArgs: scopeArgs, maxCount }));
    // An unborn branch or an empty repository makes rev-list fail: that is "no commits", not an error
    if (result.kind !== "succeeded") {
      return [];
    }
    return result.stdout.split("\n").filter((line) => isValidObjectIdHex(line));
  }

  /** Streams the newest `window` commits of the scope into `index` (one `git log`, however long the history). */
  private async readWindow(index: ScopeIndex, scopeArgs: readonly string[]): Promise<void> {
    for await (const batch of this.repository.readRevisions({ extraArgs: scopeArgs, maxCount: this.window })) {
      await this.addBatch(index, batch);
    }
  }

  /** Reads exactly the commits `ids` (`git log --no-walk`), a few hundred per call so the argv stays short. */
  private async readMissing(index: ScopeIndex, ids: readonly string[]): Promise<void> {
    for (let start = 0; start < ids.length; start += SEARCH_INCREMENTAL_CHUNK) {
      const chunk = ids.slice(start, start + SEARCH_INCREMENTAL_CHUNK);
      // --no-walk=unsorted: just these commits, not their ancestors
      for await (const batch of this.repository.readRevisions({ extraArgs: ["--no-walk=unsorted", ...chunk] })) {
        await this.addBatch(index, batch);
      }
    }
  }

  /**
   * Adds each commit of `batch` that the index does not hold yet, yielding to the event loop every
   * `SEARCH_YIELD_EVERY` documents: this runs on the Electron main thread, which also routes input, and a 500-commit
   * batch tokenized in one go is a stall the user can feel.
   */
  private async addBatch(index: ScopeIndex, batch: readonly GitRevision[]): Promise<void> {
    let sinceYield = 0;
    for (const revision of batch) {
      // A commit reachable twice (two refs) is one document
      if (index.ordinalById.has(revision.objectId)) {
        continue;
      }
      const doc = toSearchDoc(revision);
      if (doc === undefined) {
        continue;
      }
      const ordinal = index.docs.length;
      index.docs.push(doc);
      index.ordinalById.set(doc.id, ordinal);
      index.bm25.add(ordinal, termFrequencies(doc));
      sinceYield += 1;
      if (sinceYield >= SEARCH_YIELD_EVERY) {
        sinceYield = 0;
        await yieldToEventLoop();
      }
    }
  }

  private removeDoc(index: ScopeIndex, id: string, ordinal: number): void {
    index.docs[ordinal] = undefined;
    index.ordinalById.delete(id);
    index.bm25.remove(ordinal);
    index.vectors?.remove(ordinal);
  }

  // ---------------------------------------------------------------------------------------------
  // Filters (applied inside every signal)
  // ---------------------------------------------------------------------------------------------

  /**
   * The ids git says touch `path:` (a pathspec), or `undefined` when the query has no path operator.
   * Git owns pathspec semantics, so they are not re-implemented over the index.
   */
  private async resolvePathFilter(scope: SearchScope, parsed: ParsedQuery): Promise<ReadonlySet<string> | undefined> {
    if (parsed.filters.paths.length === 0) {
      return undefined;
    }
    const scopeArgs = scope === "all-branches" ? ["--all"] : ["HEAD"];
    const result = await this.repository.execute(commands.revListIds({ extraArgs: scopeArgs, maxCount: this.window, paths: parsed.filters.paths }));
    if (result.kind !== "succeeded") {
      return new Set();
    }
    return new Set(result.stdout.split("\n").filter((line) => isValidObjectIdHex(line)));
  }

  /**
   * The predicate "may this document appear at all": the operators, the quoted phrases and the
   * exclusions. Every signal asks it before ranking, so a rejected commit never takes a candidate slot.
   */
  private buildAcceptor(index: ScopeIndex, parsed: ParsedQuery, pathIds: ReadonlySet<string> | undefined, options: LiteralOptions): (ordinal: number) => boolean {
    const { authors, committers, sinceUnix, untilUnix } = parsed.filters;
    return (ordinal: number): boolean => {
      const doc = index.docs[ordinal];
      if (doc === undefined) {
        return false;
      }
      // Path operator: git's answer
      if (pathIds !== undefined && !pathIds.has(doc.id)) {
        return false;
      }
      // Date operators bound the author time
      if (sinceUnix !== undefined && doc.unixTime < sinceUnix) {
        return false;
      }
      if (untilUnix !== undefined && doc.unixTime > untilUnix) {
        return false;
      }
      // Person operators: every value must match name or e-mail, ignoring case
      if (!authors.every((value) => matchesPerson(doc.author, doc.authorEmail, value))) {
        return false;
      }
      if (!committers.every((value) => matchesPerson(doc.committer, doc.committerEmail, value))) {
        return false;
      }
      // A quoted phrase is required, literally, under the Match case / Whole word toggles
      if (!parsed.phrases.every((phrase) => containsLiteral(doc.haystack, phrase, options))) {
        return false;
      }
      // An exclusion drops the commit from every signal, so the other one cannot bring it back
      return !parsed.exclusions.some((exclusion) => containsLiteral(doc.haystack, exclusion, options));
    };
  }

  /** The newest accepted commits, for a query that has operators but no words (no ranking exists). */
  private listFiltered(index: ScopeIndex, accepts: (ordinal: number) => boolean, limit: number): { readonly items: SearchHit[]; readonly total: number } {
    const accepted: SearchDoc[] = [];
    index.docs.forEach((doc, ordinal) => {
      if (doc !== undefined && accepts(ordinal)) {
        accepted.push(doc);
      }
    });
    // Newest first; the id keeps the order stable among commits made in the same second
    accepted.sort((a, b) => b.unixTime - a.unixTime || (a.id < b.id ? -1 : 1));
    const items = accepted.slice(0, limit).map((doc) => ({
      objectId: doc.id,
      subject: doc.subject,
      author: doc.author,
      unixTime: doc.unixTime,
      score: 0,
      matchedBy: [] as readonly SearchSignal[],
      signals: {},
      subjectRanges: [],
      snippet: undefined,
    }));
    return { items, total: accepted.length };
  }

  // ---------------------------------------------------------------------------------------------
  // Signals
  // ---------------------------------------------------------------------------------------------

  /** A typed SHA prefix or ref name, resolved to the commits it names (a deterministic hit, not a ranking). */
  private async exactCandidates(index: ScopeIndex, parsed: ParsedQuery, accepts: (ordinal: number) => boolean): Promise<{ id: string; score: number }[]> {
    const found = new Map<string, number>();
    const isOnlyWord = parsed.words.length === 1 && parsed.phrases.length === 0;
    for (const word of parsed.words) {
      // 1. A hex word is a SHA prefix: 7+ characters always, 4–6 only when it is the whole query
      const lower = word.toLowerCase();
      const isHex = /^[0-9a-f]+$/.test(lower);
      const minimum = isOnlyWord ? SEARCH_SHA_SHORT_MIN_LENGTH : SEARCH_SHA_MIN_LENGTH;
      if (isHex && lower.length >= minimum && lower.length <= 64) {
        const matches = [...index.ordinalById].filter(([id]) => id.startsWith(lower));
        // Too many commits share the prefix: it is a word that happens to be hex, not a lookup
        if (matches.length <= SEARCH_SHA_MAX_MATCHES) {
          for (const [id, ordinal] of matches) {
            if (accepts(ordinal)) {
              found.set(id, 1);
            }
          }
        }
      }
      // 2. A ref name is looked up as typed: git ref names are case-sensitive
      const refTarget = await this.resolveRef(word);
      const refOrdinal = refTarget === undefined ? undefined : index.ordinalById.get(refTarget);
      if (refTarget !== undefined && refOrdinal !== undefined && accepts(refOrdinal)) {
        found.set(refTarget, 1);
      }
    }
    // By id, not by locale: the same order on every machine and every run
    return [...found].map(([id, score]) => ({ id, score })).sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  }

  /** The commit a branch, remote branch or tag called `name` points to (a tag's peeled commit), or `undefined`. */
  private async resolveRef(name: string): Promise<string | undefined> {
    // Refs are cached until the next repository change: this runs for every word of every keystroke
    if (this.refsCache === undefined || this.refsCache.generation !== this.generation) {
      let refs: readonly GitRef[] = [];
      try {
        refs = await this.repository.getRefs();
      } catch {
        // Ref names only feed the exact signal; failing to list them must not fail the search itself
      }
      this.refsCache = { generation: this.generation, refs };
    }
    let target: ObjectId | undefined;
    for (const ref of this.refsCache.refs) {
      if (ref.name !== name || (ref.kind !== "head" && ref.kind !== "remote" && ref.kind !== "tag")) {
        continue;
      }
      // An annotated tag lists its tag object and, as a second entry, the commit it points at: prefer the commit
      if (target === undefined || ref.isDereference) {
        target = ref.objectId;
      }
    }
    return target;
  }

  /** BM25 over the query's words (OR), with prefix expansion, then the literal check the toggles ask for. */
  private lexicalCandidates(
    index: ScopeIndex,
    parsed: ParsedQuery,
    request: SearchRequest,
    options: LiteralOptions,
    accepts: (ordinal: number) => boolean,
    tieBreak: (ordinal: number) => string,
  ): { id: string; score: number }[] {
    const terms = this.lexicalTerms(index, parsed, request.wholeWord);
    if (terms.length === 0) {
      return [];
    }
    // Match case / Whole word turn "shares an index term" into "contains the word as typed"
    const needsLiteral = options.matchCase || options.wholeWord;
    // Function words ("the", "after") are not looked for: every commit would "match" them
    const needles = removeStopWords(parsed.words).flatMap(needlesOf).concat(parsed.phrases);
    const accepted = (ordinal: number): boolean => {
      if (!accepts(ordinal)) {
        return false;
      }
      const doc = index.docs[ordinal];
      return !needsLiteral || (doc !== undefined && needles.some((needle) => containsLiteral(doc.haystack, needle, options)));
    };
    const hits = index.bm25.search(terms, SEARCH_CANDIDATE_LIMIT, accepted, tieBreak);
    return hits.flatMap((hit) => {
      const id = index.docs[hit.ordinal]?.id;
      return id === undefined ? [] : [{ id, score: hit.score }];
    });
  }

  /** The weighted index terms of the query: each word's terms, plus (unless "whole word") what a prefix may expand to. */
  private lexicalTerms(index: ScopeIndex, parsed: ParsedQuery, wholeWord: boolean): WeightedTerm[] {
    const weights = new Map<string, number>();
    const put = (term: string, weight: number): void => {
      weights.set(term, Math.max(weights.get(term) ?? 0, weight));
    };
    for (const text of [...removeStopWords(parsed.words), ...parsed.phrases]) {
      const tokens = tokenize(text);
      for (const token of tokens) {
        put(token, 1);
      }
      // Only the word as typed is expanded: its identifier parts would pull in the whole vocabulary
      const typed = tokens[0];
      if (!wholeWord && typed !== undefined) {
        for (const expansion of index.bm25.expandPrefix(typed)) {
          put(expansion, PREFIX_TERM_WEIGHT);
        }
      }
    }
    return [...weights].map(([term, weight]) => ({ term, weight }));
  }

  /** Cosine similarity of the query's vector to the commits' vectors, computing missing vectors first. */
  private async semanticCandidates(
    index: ScopeIndex,
    parsed: ParsedQuery,
    accepts: (ordinal: number) => boolean,
    tieBreak: (ordinal: number) => string,
    signal: AbortSignal | undefined,
    notices: SearchNotice[],
  ): Promise<{ id: string; score: number }[]> {
    try {
      // 1. Vectors exist only once semantic search is first used (opt-in), then stay current incrementally
      await this.ensureVectors(index, signal);
      const queryText = [...parsed.words, ...parsed.phrases].join(" ").slice(0, this.embeddings.maxInputChars);
      const [queryVector] = await this.embeddings.embed([queryText], signal);
      if (queryVector === undefined || index.vectors === undefined) {
        return [];
      }
      // 2. Flat scan over the accepted commits, above the model's own noise floor
      const hits = index.vectors.nearest(queryVector, SEARCH_CANDIDATE_LIMIT, this.embeddings.minSimilarity, accepts, tieBreak);
      return hits.flatMap((hit) => {
        const id = index.docs[hit.ordinal]?.id;
        return id === undefined ? [] : [{ id, score: hit.score }];
      });
    } catch (error) {
      // A cancelled search stays cancelled; any other failure only costs the semantic signal, not the search
      if (signal?.aborted === true) {
        throw error;
      }
      notices.push({ kind: "semantic-unavailable" });
      return [];
    }
  }

  /** Embeds every indexed commit that has no vector yet, `SEARCH_BATCH_SIZE` at a time. */
  private ensureVectors(index: ScopeIndex, signal: AbortSignal | undefined): Promise<void> {
    // A run already in progress is joined, so concurrent searches never embed the same commit twice
    if (index.vectorBuild !== undefined) {
      return this.waitFor(index.vectorBuild, signal);
    }
    const build = this.embedMissing(index).finally(() => {
      index.vectorBuild = undefined;
    });
    index.vectorBuild = build;
    return this.waitFor(build, signal);
  }

  private async embedMissing(index: ScopeIndex): Promise<void> {
    const provider = this.embeddings;
    // Vectors of another model (or dimension) are meaningless next to this provider's query vector
    if (index.vectors === undefined || index.vectorModelId !== provider.id) {
      index.vectors = new VectorIndex(provider.dimensions);
      index.vectorModelId = provider.id;
    }
    const vectors = index.vectors;
    const pending: number[] = [];
    index.docs.forEach((doc, ordinal) => {
      if (doc !== undefined && !vectors.has(ordinal)) {
        pending.push(ordinal);
      }
    });
    // Slices of `SEARCH_YIELD_EVERY` (within `SEARCH_BATCH_SIZE`): hashing 500 texts of up to 4,000 characters is a
    // stretch of main-thread time, so each slice is followed by a yield to the event loop
    const sliceSize = Math.min(SEARCH_YIELD_EVERY, SEARCH_BATCH_SIZE);
    for (let start = 0; start < pending.length; start += sliceSize) {
      if (start > 0) {
        await yieldToEventLoop();
      }
      const ordinals = pending.slice(start, start + sliceSize);
      const texts = ordinals.map((ordinal) => {
        const doc = index.docs[ordinal];
        return doc === undefined ? "" : embeddingTextOf(doc).slice(0, provider.maxInputChars);
      });
      const embedded = await provider.embed(texts);
      // A provider that returns fewer vectors than texts would misalign every later commit
      if (embedded.length !== ordinals.length) {
        throw new RangeError("The embedding provider returned a different number of vectors than texts.");
      }
      ordinals.forEach((ordinal, position) => {
        const vector = embedded[position];
        // A commit removed while this batch was embedding must not get a vector
        if (vector !== undefined && index.docs[ordinal] !== undefined) {
          vectors.set(ordinal, vector);
        }
      });
    }
  }

  // ---------------------------------------------------------------------------------------------
  // Result building
  // ---------------------------------------------------------------------------------------------

  /** The strings highlighted in a result: the words (and their identifier parts) and the phrases, as typed. */
  private highlightNeedles(parsed: ParsedQuery): string[] {
    // Highlighting every "the" would paint half the line; the content words are what the user is after
    return [...new Set([...removeStopWords(parsed.words).flatMap(needlesOf), ...parsed.phrases])];
  }

  private toHit(index: ScopeIndex, item: FusedItem, needles: readonly string[], options: LiteralOptions): SearchHit | undefined {
    const ordinal = index.ordinalById.get(item.id);
    const doc = ordinal === undefined ? undefined : index.docs[ordinal];
    // The commit left the history between ranking and now
    if (doc === undefined) {
      return undefined;
    }
    const subjectRanges = highlightRanges(doc.subject, needles, options);
    // Signals ordered by what they added: the first one is "why this is here"
    const matchedBy = (Object.entries(item.signals) as [SearchSignal, { contribution: number }][])
      .sort((a, b) => b[1].contribution - a[1].contribution)
      .map(([signal]) => signal);
    return {
      objectId: doc.id,
      subject: doc.subject,
      author: doc.author,
      unixTime: doc.unixTime,
      score: item.score,
      matchedBy,
      signals: item.signals,
      subjectRanges,
      snippet: subjectRanges.length > 0 ? undefined : this.bodySnippet(doc, needles, options),
    };
  }

  /** The first body line holding a match, cut to a readable window; `undefined` when only the subject could match. */
  private bodySnippet(doc: SearchDoc, needles: readonly string[], options: LiteralOptions): SearchHit["snippet"] {
    // Line 0 is the subject, already shown as the row's title
    for (const line of doc.message.split("\n").slice(1)) {
      // Ranges are computed on the trimmed line, so they index the text the snippet really holds
      const trimmed = line.trimStart();
      const ranges = highlightRanges(trimmed, needles, options);
      if (ranges.length > 0) {
        return cutSnippet(trimmed, ranges);
      }
    }
    return undefined;
  }

  private statusOf(index: ScopeIndex | undefined): SearchIndexStatus {
    if (index === undefined) {
      return { indexedCommits: 0, windowLimit: this.window, isWindowTruncated: false, semanticModelId: undefined, semanticCoverage: 0 };
    }
    const indexed = index.ordinalById.size;
    return {
      indexedCommits: indexed,
      windowLimit: this.window,
      isWindowTruncated: index.isTruncated,
      semanticModelId: index.vectorModelId,
      semanticCoverage: indexed === 0 || index.vectors === undefined ? 0 : Math.min(1, index.vectors.size / indexed),
    };
  }

  private withWindowNotice(index: ScopeIndex, notices: readonly SearchNotice[]): readonly SearchNotice[] {
    return index.isTruncated ? [...notices, { kind: "window-truncated" }] : notices;
  }
}

/** Case-insensitive substring match of `value` against a person's name or e-mail. */
function matchesPerson(name: string | undefined, email: string | undefined, value: string): boolean {
  const needle = value.toLowerCase();
  return (name ?? "").toLowerCase().includes(needle) || (email ?? "").toLowerCase().includes(needle);
}
