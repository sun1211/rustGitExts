# ADR 0019: Hybrid commit search (exact + keyword + semantic)

**Status:** Proposed (owner flips to `accepted`). **Branch:** `feature/search-improve`.

## Context

Commit search today is `git log --grep/--author/-G` (the toolbar filter, exact and unranked) and a client-side
"Find in list" that matches the subject or author substring over the rows already loaded. Neither ranks, neither
reaches commits outside the loaded window, and neither finds a commit that says the same thing in other words
("undo previous work" for `Revert "add quick filter bar"`).

Hybrid search runs several retrievers on one query and fuses their rankings. Keyword search is strong on
identifiers, SHAs and issue keys and weak on paraphrase; semantic search is the reverse. The design follows the
reference study in `docs/researchs` (pghybrid and standard IR practice), adapted to GitExt, which has no
database: just git and a local, in-memory index.

## Decision

- **D1 A new surface, not a replacement.** Smart Search is its own panel (desktop: Cmd/Ctrl+K and a button in
  the Find bar; VS Code: `GitExt: Search Commits`, `Ctrl/Cmd+Alt+G /`, and the same button). The toolbar filter
  and "Find in list" keep their exact semantics and tests. Cmd/Ctrl+K is not an original hotkey command (that
  list is a contract), so desktop handles it outside the keymap and yields to any user binding of the chord.
- **D2 Three signals, fused by rank (union).** `exact` (a typed SHA prefix or a ref name), `lexical` (BM25 over
  subject ×3, author ×2, body ×1, query words OR-ed, with prefix expansion of half-typed words) and `semantic`
  (cosine similarity of embeddings, flat scan). Weighted reciprocal rank fusion, `k = 60`, weights 4 / 1 / 1. A
  commit one signal found still ranks. A tie in the fused score goes to the signal listed first (exact, then
  keyword), then to the id, so results are deterministic.
- **D3 Filters and exclusions apply inside every signal**, before ranking, never after fusion: `author:`,
  `committer:`, `since:`, `until:` (inclusive days), `path:` (git's own pathspec through `rev-list`), `"phrases"`
  (must appear literally) and `-exclusions`. A query of only exclusions returns nothing (with a notice) rather
  than "everything else"; a query of only operators lists the newest matching commits.
- **D4 Match case and Whole word are plain string scans, not regular expressions.** The needle is user input and
  a regex built from it could hang the Electron main process or the extension host (ReDoS). No Regex toggle is
  offered; regular expressions stay available through the existing toolbar filter, which delegates to git.
- **D5 Semantic is opt-in per request and provider-pluggable.** `EmbeddingProvider` is a new capability
  interface in `@gitext/core/interfaces` (id, dimensions, `leavesDevice`, `minSimilarity`, `embed`). Vectors are
  computed only when semantic search is first used, then kept current incrementally. A provider that fails costs
  the semantic signal (a notice), never the search.
- **D6 The built-in provider is offline "semantic-lite", and says so.** `HashingEmbeddingProvider`
  (`local:hash-concept-v1`) hashes three feature kinds into 256 dimensions: whole words, character trigrams, and
  *concepts* from a small commit-domain lexicon (`undo` ~ `revert`, `bug` ~ `fix`, `retry` ~ `backoff`). It relates
  words the lexicon knows and words that look alike. It is **not** a neural model and will miss paraphrases
  outside the lexicon. A neural provider (local ONNX in a worker, or a remote API) plugs in through the same
  interface; none is bundled, so nothing leaves the device.
- **D7 An in-memory index per scope, refreshed incrementally.** Scopes are *current branch* (`HEAD`) and *all
  branches*. The index holds the newest `SEARCH_INDEX_WINDOW` (20,000) commits, built lazily on the first search
  with one streamed `git log`. After a history change (never a working-tree-only change) only the new ids are
  read, with `git log --no-walk=unsorted <ids>` in chunks of 200, and commits that left the history are pruned; a
  change larger than 1,500 commits re-streams the window. Searching is read-only and never fires
  `RepoChangedBus`. There is no on-disk index in this version (see Consequences).
- **D8 Search is not an engine feature.** `SearchService` reads through `GitRepository` (`execute`,
  `readRevisions`, `getRefs`), so it works on any engine, and lives in `RepositorySession.search`.
- **D9 Untrusted requests are rebuilt.** Both hosts (Electron main, VS Code extension host) pass the renderer's
  or webview's request through `normalizeSearchRequest` (core) before `SearchService` sees it.
- **D10 Results are data, never markup.** Hits carry highlight *ranges*, and UIs build `<mark>` nodes from them;
  commit text is never inserted as HTML.
- **D11 One shared repository scanner.** Separately, this branch replaces two copies of the "find repositories
  below a folder" walk with one in `@gitext/node` (breadth-first, concurrent, bounded by named limits, symlink-
  and cycle-safe, reporting which limit ended a scan), and makes "Open" on a parent folder work in VS Code too.
  Recorded here because it shipped with this branch; it carries no architectural decision beyond "one scanner".

## Limits (named, convention §11.6)

`SEARCH_INDEX_WINDOW` 20,000 commits · `SEARCH_CANDIDATE_LIMIT` 200 per signal · `SEARCH_MAX_RESULTS` 200 ·
`SEARCH_MAX_QUERY_LENGTH` 500 · `SEARCH_MAX_QUERY_TERMS` 32 · `SEARCH_DOC_TEXT_MAX_CHARS` 4,000 ·
`SEARCH_PREFIX_EXPANSION_LIMIT` 40 · `SEARCH_INCREMENTAL_MAX_MISSING` 1,500. Measured on a synthetic 20,000-commit
history (long message bodies, a pessimistic case): index build ≈ 0.6 s, a lexical query ≈ 18 ms, a hybrid query
≈ 24 ms, first semantic use (embedding all commits) ≈ 0.7 s, heap growth ≈ 100 MB for that synthetic history.
Typical commit messages have far fewer distinct words, so real indexes should be smaller; that is an estimate,
not a measurement.

## Privacy

Nothing leaves the device with the built-in provider. `EmbeddingProvider.leavesDevice` exists so that an app
injecting a remote provider must own the consent UI; core never enables one by itself. Search never logs query
text or commit content (convention §13).

## Consequences

- **Evaluation.** `packages/core/test/features/search/relevance.test.ts` is a gate: on a labelled query set
  (identifier, paraphrase and mixed queries over a synthetic history), hybrid must win or tie lexical-only and
  semantic-only on Recall@10, MRR and nDCG@10. Current result: hybrid recall@10 1.00 / MRR 0.883, lexical-only
  0.67 / 0.667, semantic-only 1.00 / 0.839. The set is small and synthetic; build a larger one from real history
  before tuning weights or comparing a neural provider.
- **Tuning evidence.** The concept weight (2) and similarity floor (0.15) of the built-in provider were chosen
  from measured similarity distributions on that set; query-side stop-word removal and the signal-order
  tie-break were added because the gate exposed junk keyword rankings and exact RRF ties.
- **No persistence yet.** The index is rebuilt on first use after the app starts (about a second for 20,000
  commits). A `SearchIndexStore` interface with a contract suite (the reference design's Phase 1) is the next
  step if that cold start matters; it was left out rather than ship an interface nothing implements.
- **No typo tolerance.** Prefix expansion handles half-typed words, not misspelt ones.
- **Hermes.** The tokenizer uses Unicode property escapes (`\p{L}`); lookbehind is avoided. The Hermes
  compatibility job (not yet in this repository) must confirm `\p{…}` support.
- **Not done.** A separate "Explain" view (per-hit rank, score and contribution are in each result's badge
  tooltip instead), command-palette search, file/content search, and a settings page for the semantic provider.
- **Contract impact.** None: no original setting key, hotkey command or CLI verb changed. The service protocol
  gained `searchCommits` (desktop) and the VS Code service contract gained `searchCommits` plus a `search`
  browse request; both are additive.
