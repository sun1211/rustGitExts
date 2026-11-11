# Hybrid Search Reference: Theory, pghybrid Study, and GitExt Implementation Guide

Reference document for implementing hybrid search (keyword + semantic) in GitExt.

**Provenance**
- Web search returned nothing in the research session. The theory section is established IR knowledge, not freshly sourced.
- The pghybrid and crag-hybrid-retriever files named in section 11 were read in full. pghybrid's package source (`Config`, `build_query`, adapters, `explain`, `doctor`) was NOT read, because it could not be located through the API.
- The GitExt section is based only on the architecture text the user pasted. No repo files were read.
- Items marked *(unverified)* are estimates to confirm in a spike.

---

## 1. Hybrid search fundamentals

### 1.1 Why combine keyword and semantic search

| | Keyword (lexical, BM25) | Semantic (dense vectors) |
|---|---|---|
| Matches on | Exact tokens (after normalization) | Meaning, via embedding similarity |
| Strong at | IDs, error codes, SHAs, names, acronyms, numeric thresholds | Paraphrase, synonyms, natural-language questions, cross-language |
| Weak at | Vocabulary mismatch ("car" vs "automobile") | Rare or exact tokens, which embeddings blur |
| Explainability | High (matching terms are visible) | Low |
| Cost | Cheap inverted index | Embedding model plus ANN or flat index |

Hybrid search runs both retrievers on one query and merges the results. Each covers the other's blind spot.

pghybrid's worked example: the query "renewal notice period" should find a clause saying "sixty days written notice prior to the anniversary date". That clause is second on both the vector and keyword lists and first on neither. Fusion puts it first.

### 1.2 Generic pipeline

```mermaid
flowchart TD
  Q["User query"] --> P["Query prep: parse, tokenize, embed"]
  P --> S["Sparse retriever<br/>BM25 / tsvector / FTS5"]
  P --> D["Dense retriever<br/>embedding + flat/ANN index"]
  S -->|"top-N"| F["Fusion<br/>RRF / weighted / DBSF"]
  D -->|"top-N"| F
  F --> R["Optional rerank<br/>cross-encoder / LLM judge"]
  R --> K["Final top-K"]
```

1. **Sparse retrieval.**
   - BM25: `score = sum idf(t) * tf*(k1+1) / (tf + k1*(1 - b + b*len/avgLen))`, typical `k1=1.2`, `b=0.75`.
   - `idf = ln(1 + (N - n + 0.5)/(n + 0.5))`.
2. **Dense retrieval.** The query and chunks are embedded with the same model. Candidates come back by cosine, dot-product or L2 distance.
3. **Candidate pool.** Each retriever returns its own top-N (typically 20-100). N must be larger than the final K.
4. **Fusion.** See 1.3.
5. **Rerank (optional).** A cross-encoder scores (query, passage) pairs. Accurate but slow, so it only runs on the shortlist.

### 1.3 Fusion strategies

**Reciprocal Rank Fusion (RRF), the default choice**
```
score(d) = sum over signals of  weight_s / (k + rank_s(d))        k = 60, rank is 1-based
```
- Uses ranks, which share a scale by construction, so there is no score-normalization problem.
- `k=60` comes from Cormack, Clarke & Buettcher (2009). It flattens the gap between the top few ranks.
- It is a union: a document found by one signal still scores.

**Weighted score fusion (use with care)**
```
score = alpha * sim_dense + (1 - alpha) * bm25
```
- Cosine is bounded and tightly clustered, for example 0.62-0.81 across the top 50. BM25 and `ts_rank_cd` are unbounded.
- So `0.7/0.3` does NOT mean 70% semantic and 30% keyword. pghybrid's `explain` measured a configured 70/30 as an effective 75/25 under weighted fusion and 72/28 under RRF on a toy corpus. Its README says the gap is wider on real embeddings.
- If you use it, min-max or z-score normalize each signal per query first.

**Reranking.** Reranking `limit` rows cannot improve recall. It only reorders what retrieval already found, so candidate width is the lever.

### 1.4 Common pitfalls

| Pitfall | Effect | Fix |
|---|---|---|
| Keyword parser ANDs terms | Long questions match nothing, so hybrid silently becomes vector-only | OR the terms and let ranking give precision |
| Filter applied after fusion | Ask for 10, get 4 | Apply the filter inside both candidate retrievals |
| Inner join of candidate sets | Only the intersection can win | Union (FULL OUTER JOIN) |
| Exclusion applied to one signal only | The other signal returns the excluded item and RRF ranks it near the top | Apply the exclusion to all signals |
| No tiebreaker | Candidates at the cutoff vary between identical runs | Sort by (score, id) |
| Candidate pool grows with page offset | Paging reorders and drops rows (pghybrid measured 71 distinct rows over 8 pages of 10, instead of 80) | Fix the pool size across pages |
| Under-tuned ANN index | Silent recall loss (pghybrid measured 12% recall with IVFFlat probes=1) | Measure recall against exact search |
| Text-config mismatch between index and query | Fewer terms match, no error | Record the config and verify it |
| Different chunking per retriever | Ranks are not comparable | Index the same chunks |
| Wrong ANN operator class | Planner ignores the index and falls back to a sequential scan | Match the opclass to the operator |

---

## 2. pghybrid study

Repo: https://github.com/pavangupta352/pghybrid (Python and TypeScript, MIT). Created 2026-08-31, 3 stars, 0 forks, last updated 2026-09-18.

**Risk note:** it is young and has a single maintainer. The author explicitly supports copying `sql/hybrid_search.sql` and `sql/migration.sql` instead of installing the package. Prefer that.

### 2.1 What it is
- A query builder plus diagnostics for hybrid search on plain Postgres with pgvector only. No ParadeDB, Elasticsearch or vector DB needed.
- It generates one SQL statement and hands it to your driver. It never opens a connection and never calls an embedding model.
- Vector search (pgvector, HNSW) and full-text search (tsvector, ts_rank_cd) are fused with RRF.
- Positioning: "search you can actually install." It is NOT claimed to rank better than ParadeDB pg_search. Real BM25 is better than ts_rank_cd, but it is not available on RDS, Aurora, Cloud SQL, Azure, Supabase or new Neon projects.

### 2.2 Query architecture

```mermaid
flowchart TD
  A["$1 embedding / $2 text / $3 candidates / $4 page size"] --> TQ["text_query<br/>ORed lexemes to tsquery"]
  A --> VC["vector_candidates<br/>HNSW, cosine, top N, rank()"]
  TQ --> TC["text_candidates<br/>GIN, fts @@ tsq, ts_rank_cd, top N, rank()"]
  VC --> J["FULL OUTER JOIN on id<br/>score = sum of w/(k+rank)"]
  TC --> J
  J --> OUT["JOIN back to table<br/>ts_headline on final page only<br/>ORDER BY score DESC, id LIMIT $4"]
```

### 2.3 Design decisions (from the README and SQL)

1. **RRF over weighted sums**, for the reasons in 1.3.
2. **OR the keyword terms.**
   - Built with `string_agg(quote_literal(lexeme), ' | ')` over `to_tsvector('english', query)`.
   - It rejects rewriting `&` to `|` inside a parsed tsquery, because `a & !b` becomes `a | !b` and matches every document that merely lacks b.
   - Quoted phrases keep working.
3. **FULL OUTER JOIN**, because an inner join reduces hybrid to an intersection.
4. **Filters inside both candidate CTEs.**
5. **Exclusions (-term) become predicates in both CTEs.**
   - They are not part of the tsquery.
   - A query of only exclusions drops the keyword half rather than inverting it.
6. **Rank after limit.**
   - `rank()` sits in an outer select over the already-limited rows. Measured 0.85 ms vs 1.19 ms on 100k rows.
   - The inner ORDER BY has a tiebreaker (id). ts_rank_cd produced only 3 distinct values across 3,399 matching rows in their benchmark corpus.
7. **ts_headline only on the final page**, since it re-parses the text.
8. **Fixed candidate pool and pagination.**
   - candidate_limit does not grow with offset.
   - Paging past the pool raises an error instead of returning an empty page.
9. **Security.**
   - Identifiers go through quote_ident and values are bind parameters.
   - language, query_parser and rank_function cannot be bound, so they are validated against a strict shape or closed set.
   - ts_headline output is HTML-escaped by default, because Postgres does not strip `<img onerror=...>`.

### 2.4 Schema and indexes (sql/migration.sql)

```sql
CREATE EXTENSION IF NOT EXISTS vector;

ALTER TABLE chunks ADD COLUMN IF NOT EXISTS fts tsvector
  GENERATED ALWAYS AS (to_tsvector('english', coalesce(content, ''))) STORED;

CREATE INDEX IF NOT EXISTS chunks_fts_idx ON chunks USING gin (fts);

CREATE INDEX IF NOT EXISTS chunks_embedding_idx
  ON chunks USING hnsw (embedding vector_cosine_ops);   -- m=16, ef_construction=64 (pgvector defaults)

ANALYZE chunks;
```

| Detail | Why it matters |
|---|---|
| Use the 2-arg `to_tsvector('english', ...)` | The 1-arg form is STABLE, and a generated column requires IMMUTABLE (`ERROR: generation expression is not immutable`) |
| Operator class must match the query operator | vector_cosine_ops with `<=>`, vector_l2_ops with `<->`, vector_ip_ops with `<#>`. A mismatch gives no error and a seq scan |
| GIN, not GiST | Searched far more often than written |
| halfvec expression index | Halves index size and build time. `vector` indexes up to 2,000 dims and `halfvec` up to 4,000, so use it for 3,072-dim models. Needs pgvector 0.7+. The query must cast the same way |
| CREATE INDEX CONCURRENTLY | For live tables. Cannot run inside a transaction |
| hnsw.iterative_scan = relaxed_order and hnsw.max_scan_tuples | pgvector 0.8+. Fixes filtered search returning too few rows. Set per session or transaction |
| Language config | Query-time config must match the column's. A mismatch does not error. Use 'simple' for identifiers, codes and mixed-language text |

### 2.5 The reference SQL (sql/hybrid_search.sql, condensed)

Parameters: $1 embedding, $2 text, $3 candidates per signal, $4 page size.

```sql
WITH
text_query AS (
  SELECT (SELECT string_agg(quote_literal(lexeme), ' | ')
          FROM unnest(to_tsvector('english', $2)))::tsquery AS tsq
),
vector_candidates AS (
  SELECT id, distance, rank() OVER (ORDER BY distance) AS rank
  FROM (
    SELECT id, embedding <=> $1::vector AS distance
    FROM chunks
    WHERE embedding IS NOT NULL
      -- AND tenant_id = $5            -- filters go HERE, not later
    ORDER BY distance, id
    LIMIT $3
  ) c
),
text_candidates AS (
  SELECT id, score, rank() OVER (ORDER BY score DESC) AS rank
  FROM (
    SELECT id, ts_rank_cd(fts, tsq) AS score
    FROM chunks, text_query
    WHERE fts @@ tsq
      -- AND tenant_id = $5            -- same filter, repeated
    ORDER BY score DESC, id
    LIMIT $3
  ) c
),
scored AS (
  SELECT COALESCE(v.id, t.id) AS id,
         v.rank AS vector_rank, v.distance AS vector_distance,
         t.rank AS text_rank,   t.score    AS text_score,
         COALESCE(1.0/(60 + v.rank), 0) AS vector_contribution,
         COALESCE(1.0/(60 + t.rank), 0) AS text_contribution
  FROM vector_candidates v
  FULL OUTER JOIN text_candidates t ON v.id = t.id
),
fused AS (SELECT *, vector_contribution + text_contribution AS fused_score FROM scored)
SELECT f.id, f.fused_score AS score, f.vector_rank, f.text_rank, c.title, c.content,
       ts_headline('english', c.content, (SELECT tsq FROM text_query),
                   'StartSel=<mark>, StopSel=</mark>, MaxFragments=2, MinWords=8, MaxWords=30') AS highlight
FROM fused f JOIN chunks c ON c.id = f.id
ORDER BY score DESC, f.id
LIMIT $4;
```

Recency decay (optional) multiplies fused_score by `exp(-ln(2) * extract(epoch from (now() - created_at)) / (half_life_days * 86400))`. It reranks the pool and does not retrieve.

### 2.6 Supabase RPC variant (adds weights)

pghybrid's own Supabase guide wraps the same query in `hybrid_search(query_text, query_embedding, match_count, candidates, rrf_k)`. The version below adds w_vector, w_text and a tenant filter. **The weights and tenant filter are an adaptation**, using the `weight/(k+rank)` form the README describes. The original hardcodes equal weights.

```sql
create or replace function hybrid_search(
  query_text text, query_embedding vector(1536),
  p_tenant bigint default null, match_count int default 10,
  candidates int default 50, rrf_k int default 60,
  w_vector float8 default 1.0, w_text float8 default 1.0
) returns table (id bigint, content text, score float8, vector_rank bigint, text_rank bigint)
language sql stable as $$
  with text_query as (
    select (select string_agg(quote_literal(lexeme), ' | ')
            from unnest(to_tsvector('english', query_text)))::tsquery as tsq
  ),
  vector_candidates as (
    select id, rank() over (order by distance) as rank from (
      select d.id, d.embedding <=> query_embedding as distance
      from chunks d
      where d.embedding is not null and (p_tenant is null or d.tenant_id = p_tenant)
      order by distance, d.id limit candidates) c
  ),
  text_candidates as (
    select id, rank() over (order by score desc) as rank from (
      select d.id, ts_rank_cd(d.fts, q.tsq) as score
      from chunks d, text_query q
      where d.fts @@ q.tsq and (p_tenant is null or d.tenant_id = p_tenant)
      order by score desc, d.id limit candidates) c
  )
  select d.id, d.content,
         coalesce(w_vector/(rrf_k+v.rank),0) + coalesce(w_text/(rrf_k+t.rank),0),
         v.rank, t.rank
  from vector_candidates v
  full outer join text_candidates t on v.id = t.id
  join chunks d on d.id = coalesce(v.id, t.id)
  order by 3 desc, d.id
  limit match_count;
$$;
```

Caveat: `(p_tenant is null or ...)` can stop the planner using the HNSW index for the filtered case. Check with EXPLAIN and generate separate SQL per path if it hurts. Row Level Security: keep the function `security invoker`. Never `security definer`.

### 2.7 Configuration surface (package)

table, text_column, vector_column, id_column, tsvector_column (omit for inline computation with no GIN index), language, text_match (any or all), fusion (rrf or weighted), k=60, weights, candidate_limit=50, max_query_terms=200 (past about 4,200 ORed terms Postgres hits a stack-depth limit), metric, vector_type (vector or halfvec), recency, paramstyle, filter_columns (allow-list), escape_highlight, extra_columns (cannot collide with the result's reserved names).

### 2.8 Tooling

- **pghybrid init** inspects a table, reads the existing tsvector config and writes a migration with an HNSW index sized for the row count.
- **pghybrid explain**
  - Shows per result: vector rank and distance, text rank and score, each signal's contribution, and a near-miss band just below the cutoff.
  - Reports the effective weight split.
  - `--find "text"` classifies a missing chunk as: not in the table (ingestion problem), indexed but outranked, or found.
- **pghybrid doctor** is read-only by default. It checks measured recall@k against exact search (with a probes / ef_search sweep), seq-scan fallbacks, filtered-recall collapse, a non-unique id_column (multiplies rows), a tsvector whose config does not match, and a hand-maintained tsvector that has drifted.

### 2.9 Their benchmark (indicative only)

100k rows x 384 dims, top 10, Postgres 17, pgvector 0.8.6, random embeddings (worst case for ANN). Server-side p50:

| Mode | Server p50 |
|---|---|
| vector only | 0.49 ms |
| keyword only | 3.73 ms |
| hybrid | 4.49 ms |

The author flags an unexplained wall-clock anomaly for keyword-only. Re-run scripts/benchmark.py on your own hardware.

### 2.10 Where pghybrid is weak
- ts_rank_cd is not BM25. Test it, or use ParadeDB pg_search if your host allows.
- No typo tolerance, and phrase support is limited to what tsquery gives. pg_trgm or a search engine would be needed.
- No built-in reranker (deliberate).
- The stored tsvector adds a table rewrite and storage. The HNSW build is memory-hungry.
- Young project with a single maintainer.

---

## 3. Reference implementations

### 3.1 In-memory Python (BM25 + dense + RRF)

```python
from rank_bm25 import BM25Okapi
from sentence_transformers import SentenceTransformer
import numpy as np

docs = [...]                                    # chunks
bm25 = BM25Okapi([d.lower().split() for d in docs])
model = SentenceTransformer("all-MiniLM-L6-v2")
D = model.encode(docs, normalize_embeddings=True)

def hybrid(query, n=50, k=10, rrf_k=60, w_sparse=1.0, w_dense=1.0):
    s = bm25.get_scores(query.lower().split())
    sparse_rank = np.argsort(-s)[:n]
    q = model.encode(query, normalize_embeddings=True)
    dense_rank = np.argsort(-(D @ q))[:n]
    fused = {}
    for r, i in enumerate(sparse_rank, 1):
        fused[i] = fused.get(i, 0) + w_sparse / (rrf_k + r)
    for r, i in enumerate(dense_rank, 1):
        fused[i] = fused.get(i, 0) + w_dense / (rrf_k + r)
    top = sorted(fused, key=fused.get, reverse=True)[:k]
    return [(docs[i], fused[i]) for i in top]
```

### 3.2 Reranking on top of hybrid (from pghybrid's README)

```python
results = search.search(query, embedding=vector, limit=50)      # retrieve wide
pairs = [(query, r.get("content")) for r in results]
scores = cross_encoder.predict(pairs)
top = [r for _, r in sorted(zip(scores, results), key=lambda p: -p[0])][:10]
```

### 3.3 LangChain retriever pattern (pghybrid examples/langchain_retriever.py)

A retriever receives only a query string, but hybrid needs text and a vector. So the retriever owns the embedding step, and it puts vector_rank, text_rank and matched_by into each Document's metadata. Keep that metadata, because it is the first thing needed when a chain returns the wrong context.

### 3.4 Other GitHub repos found

| Repo | Stack | Notable (README read only for crag-hybrid-retriever; others: description only) |
|---|---|---|
| https://github.com/samimhamza/crag-hybrid-retriever | Python | BM25Okapi + dense, RRF (k=60), FlashRank ONNX cross-encoder, Corrective-RAG loop (CORRECT / AMBIGUOUS / INCORRECT grading with query rewrite). Ships Precision@K, Recall@K, MRR, NDCG@K |
| https://github.com/Dicklesworthstone/frankensearch | Rust | Two-tier local search: fast Model2Vec tier then MiniLM refinement. Pure-Rust BM25 + RRF, SIMD f16 index |
| https://github.com/AgentPostmortem/Tenantq | Python, Qdrant | Multi-tenant dense+sparse RRF, HNSW tuning, Recall@K and p95 benchmarks |
| https://github.com/im-anishraj/Hybrid-Search-RAG-Engine | Python | FAISS + BM25 + RRF API |
| https://github.com/GauravFrr/RankFuse | Python | BM25 + dense + RRF, optional cross-encoder or LLM-judge rerank |
| https://github.com/tyagiprerna0808/hybrid-retrieval | Python | Dense + BM25 + RRF, metadata filtering, pluggable embedder and reranker |
| https://github.com/kbipul/hybrid-search-ts | TypeScript | In-browser BM25 + MiniLM + RRF (relevant to web and mobile constraints) |
| https://github.com/formation-res/querylight-ts | TypeScript | BM25, sparse and dense, RRF for static sites |
| https://github.com/BruceMong/pg-hybrid-rrf | (named in pghybrid README) | First to state the scale-mismatch argument, per pghybrid |

Most have very few stars. Treat them as learning material, not production dependencies.

### 3.5 Mapping the pattern to other engines

| Concept | Elasticsearch/OpenSearch | Qdrant/Weaviate | In-app (Python/JS) |
|---|---|---|---|
| Sparse | inverted index, BM25 match | sparse vector or BM25 | rank_bm25, MiniSearch, Lunr |
| Dense | knn / dense_vector | dense HNSW | FAISS, hnswlib, flat scan |
| Top-N each | two sub-searches or an rrf retriever | prefetch + fusion query | two ranked lists |
| RRF | native in newer versions | native | about 10 lines |
| Filter | on both sub-queries | on each prefetch | pre-filter ids |

Exact native-RRF syntax per engine was not verified. Check current docs.

---

## 4. Applying hybrid search to GitExt

### 4.1 Search targets

| # | Target | Today (per architecture doc) | Lexical | Semantic | Priority |
|---|---|---|---|---|---|
| 1 | Commit search | RevisionFilter, git log --grep/-S/-G/--author (exact, unranked) | BM25 over message, author, paths | embedding of subject + body | High |
| 2 | File search (searchfile verb) | ls-tree / ls-files | path tokens + fuzzy | path/symbol embeddings (later) | Medium |
| 3 | Content search (getGrepFile) | git grep | BM25 over chunks | chunk embeddings | Later |
| 4 | Command palette (commands, settings keys, hotkeys, scripts) | none | token + fuzzy | embeddings of command metadata | Medium, cheap |
| 5 | Branch/tag quick filter | left-panel filter | fuzzy | not needed | Skip |

Build #1 and #4 first. #4 is small and exercises the whole pipeline.

### 4.2 pghybrid principles mapped to GitExt

| Lesson | In GitExt |
|---|---|
| Rank-based fusion, top-N each | features/search/fusion.ts (pure), weighted RRF over N signals |
| Union, never intersection | A commit found by one signal still competes |
| OR the terms | In-core BM25 treats query terms as OR and ranks for precision |
| Filters inside every retriever | Resolve the features/revision-filter model to allowedIds, then every retriever searches only that set |
| Exclusions apply to all signals | -wip removes ids from both lexical and semantic candidates |
| Deterministic tiebreak | Sort by (score desc, sha asc) |
| Fixed candidate pool | candidateLimit fixed per query session |
| Config must match index | IndexManifest records tokenizer version, model id and dimensions. A mismatch forces a rebuild |
| Per-signal ranks in results | SearchHit carries exactRank, lexicalRank, vectorRank, matchedBy |
| explain and doctor | Search Explain view and index health check |
| HTML-escape highlights | Commit text is untrusted; escape before rendering |
| 'simple' config for IDs and codes | Identifier-aware tokenizer with no stemming |

Do NOT port: the SQL, tsvector/GIN, pgvector, ts_rank_cd, or the pghybrid package. GitExt has no database. It has git plus a local index.

### 4.3 Placement in @gitext/core (ADR 0002 layers)

```
packages/core/src/
  domain/models/      SearchQuery, SearchScope, SearchDoc, SearchHit, SignalRank
  features/search/    pure: runs on Node, browser, Hermes
    query-parser.ts    'author:x path:src/ -wip "retry logic"' -> {text, filter, exclusions}
    tokenizer.ts       identifier-aware, no stemming
    bm25.ts            inverted index + scoring
    vector.ts          flat cosine over Float32Array / Int8Array
    fusion.ts          weighted RRF over N signals
    chunking.ts        commit -> doc (blob -> chunks later)
    index-planner.ts   diff of rev-list vs manifest
    explain.ts         per-signal rank, contribution, near-miss
  interfaces/         EmbeddingProvider, SearchIndexStore (new)
  services/           SearchService, IndexingService (new)
  stores/             createSearchStore (index status only)
```

Import direction is unchanged: stores -> services -> features -> git -> domain.

### 4.4 New interfaces

```ts
export interface EmbeddingProvider {
  readonly id: string                // "local:minilm-l6-v2" | "remote:openai-text-embedding-3-small"
  readonly dimensions: number
  readonly maxInputChars: number
  readonly leavesDevice: boolean     // drives consent UI and policy
  embed(texts: readonly string[], signal?: AbortSignal): Promise<readonly Float32Array[]>
}

export interface SearchIndexStore {
  readManifest(repoId: string): Promise<IndexManifest | undefined>
  upsertDocs(repoId: string, docs: readonly IndexedDoc[]): Promise<void>   // keyed by sha
  postings(repoId: string, term: string): Promise<readonly Posting[]>
  vectors(repoId: string, ids?: ReadonlySet<string>): AsyncIterable<VecBatch>
  prune(repoId: string, liveIds: ReadonlySet<string>): Promise<void>
}

export interface IndexManifest {
  schemaVersion: number
  tokenizerVersion: number
  embeddingModelId?: string
  dimensions?: number                 // mismatch => semantic part rebuilt
  objectFormat: "sha1" | "sha256"
  indexedThrough: readonly string[]   // tip shas covered
  docCount: number
}

export type SearchFeature = "exact" | "lexical" | "semantic" | "content" | "explain"
export type SearchCapabilities = Readonly<Record<SearchFeature, "full" | "partial" | "none">>
```

Search is deliberately NOT an EngineFeature. It is independent of the git engine. The only coupling is that indexing reads through GitRepository.readRevisions, so it works on both cli and isogit engines.

| Interface | Desktop | Agent | Web | Mobile |
|---|---|---|---|---|
| SearchIndexStore | Files in userData/cache/search/<repo>/ (option: SQLite FTS5 + sqlite-vec in main) | ~/.gitext/cache/ | IndexedDB / OPFS | Files (MMKV is too small) |
| EmbeddingProvider | Local ONNX in utilityProcess (preferred) or remote | same | agent or remote | agent or remote; no local model in v1 |
| Capabilities | lexical full; semantic full if a provider is set | same | via agent | lexical full; semantic none unless agent or remote |

Every adapter must pass a SearchIndexStore contract suite (ADR 0005).

### 4.5 What is indexed (commits)

One SearchDoc per commit, keyed by ObjectId:

```
text   = subject + "\n" + body
meta   = author, committer, dates, parent count, ref names
paths  = changed file paths (log --name-only -z, optional, capped)
vector = embed(subject + body [+ top-N path basenames])
```

**Tokenizer rules**
- Lowercase and split on non-alphanumerics.
- Also split camelCase and snake_case, and keep the original compound token too.
- Keep hex runs of 7+ characters whole, so SHA fragments match.
- Keep issue keys such as GX-1234 whole.
- No stemming, no stop words. Commit text mixes languages, code and IDs.
- Version it with tokenizerVersion. A change forces a lexical rebuild.

```ts
export function tokenize(input: string): string[] {
  const out = new Set<string>()
  for (const raw of input.split(/[^\p{L}\p{N}_-]+/u)) {
    if (!raw) continue
    const lower = raw.toLowerCase()
    out.add(lower)                                   // keep compound
    const parts = raw
      .replace(/([a-z0-9])([A-Z])/g, "$1 $2")       // camelCase
      .split(/[\s_-]+/)
      .map(p => p.toLowerCase())
      .filter(Boolean)
    if (parts.length > 1) parts.forEach(p => out.add(p))
  }
  return [...out]
}
```
This is a starting sketch, not a tested implementation. Write fixture tests for SHAs, issue keys, CJK text and paths.

**Why the index is cheap to keep fresh**
- A sha's content never changes. Incremental update is `git rev-list <tips> --not <indexedThrough>` plus a read of only those commits.
- Rebased or deleted commits drop out of the live set. prune() removes them lazily.
- Blobs (later) are keyed by blob hash from `ls-files --stage`, so identical blobs on different branches are indexed once.

**Indexing must not disturb the app**
- Read-only calls only (changesRepoState = false), so it never fires RepoChangedBus and cannot loop.
- Use --no-optional-locks, like the status monitor.
- Idle priority and batches of about 500. Cancellable via AbortSignal. Pauses while an OperationService mutation runs.
- Runs in the utilityProcess on desktop and on the agent for web and mobile.

### 4.6 Fusion core (pure, in features/search/fusion.ts)

```ts
export interface Signal {
  name: "exact" | "lexical" | "semantic"
  weight: number
  ranked: readonly string[]            // ids, best first
}

export function fuse(signals: readonly Signal[], k = 60, limit = 20) {
  const acc = new Map<string, { score: number; ranks: Partial<Record<Signal["name"], number>> }>()
  for (const s of signals) {
    s.ranked.forEach((id, i) => {
      const e = acc.get(id) ?? { score: 0, ranks: {} }
      e.score += s.weight / (k + i + 1)             // 1-based rank
      e.ranks[s.name] = i + 1
      acc.set(id, e)                                // union
    })
  }
  return [...acc.entries()]
    .sort((a, b) => b[1].score - a[1].score || (a[0] < b[0] ? -1 : 1))
    .slice(0, limit)
}
```

**Exact signal**
- A full or partial SHA, a ref name or a tag is a deterministic hit. Give it a heavy weight or short-circuit it to rank 1.
- Use tryResolvePartialCommitId and the refs list from GitRepository.

**Filter handling**
- Resolve the RevisionFilter to allowedIds with a streamed rev-list.
- If the set is huge (no filter on 100k commits), skip it. Oversample top-N and drop non-matching ids.
- If the set is tiny, scan it directly.
- Never filter after fusion.

**Weights**
- Start at equal weights. Tune only against the labelled query set (section 8).

### 4.7 Semantic specifics

- The query is embedded in the service, not the UI, so the provider can live on the agent.
- Storage: 100,000 commits x 384 dims x 4 bytes = 153.6 MB in float32 (about 38 MB as int8).
- Use a flat scan first, to avoid ANN-recall bugs. About 38M multiply-adds per query at that size is plausibly tens of ms *(unverified)*.
- Opt-in per repo, with a progress indicator. Lexical works immediately. Search never blocks on embedding progress. Report partial coverage in the UI ("semantic: 42% indexed").
- Default index window, e.g. the last 20k commits or since a date. Measure the cost of embedding 100k commits on CPU *(unverified)*.

### 4.8 Settings, hotkeys, contracts

- New keys under Search.*: SemanticEnabled, EmbeddingProvider, RemoteEndpoint, CandidateLimit, IndexWindow, Weights.
  - These are NOT original Contract keys. Mark them as GitExt extensions in the schema.
  - Check whether the original app tolerates unknown keys if a user shares a settings file *(unverified)*.
- Remote endpoint tokens go in SecureStore, scoped per host.
- Hotkeys: add Search.Open (Mod+K) and Search.Commits (Mod+Shift+F) command ids in features/hotkeys.
- CLI verbs are a Contract. Do not add one. Use deep links for web and mobile (gitext://search?q=...).
- Preserve existing behavior. The current filter box and quick search stay exact (git log). Hybrid is a new surface (palette and a "Smart" toggle), not a silent replacement.

### 4.9 Security and privacy (extends architect section 10)

| Risk | Control |
|---|---|
| Commit text or code leaves the machine via a remote embedding API | leavesDevice flag. Off by default, per-repo opt-in with consent, plus a "local only" policy. The agent never sends unless its owner enabled it |
| Secrets inside commits or blobs sent for embedding | Size cap, skip binaries and ignored paths, optional secret-pattern scrubber. Never log texts or vectors |
| Index files contain repo content | User-only permissions, a "Delete search index" action, cache location documented |
| Agent exposure | Search stays in the typed service API (ADR 0007). No query-to-argv passthrough |
| Untrusted text in highlights | HTML-escape (DOM) or use ranges and spans (Monaco, RN) |
| Query injection into git | Reuse ArgumentBuilder. Reject option-looking values where a ref or path is expected |
| DoS | Cap on query terms (pghybrid uses 200), a query length limit, cancellation on new input |

### 4.10 Observability and quality

- **Search Explain view** (sibling of Git Command Log): the three ranks, raw lexical score and cosine, RRF contributions, and a near-miss band. A "find" mode answers not indexed, outranked or found.
- **Index health:** coverage per signal, manifest vs current tokenizer or model mismatch, orphaned ids, and recall@10 against brute force if HNSW is ever added.
- **Performance budgets (proposed):** lexical under 50 ms on 100k commits, and palette keystroke-to-results under 150 ms with the semantic leg in parallel *(both unverified)*. Indexing must not hurt spike S1's 60 fps scroll.

### 4.11 Roadmap integration

| Phase | Search work |
|---|---|
| 1 | features/search pure modules, SearchIndexStore contract suite, fixtures |
| 2 | Exact + lexical commit search, indexer in utilityProcess, palette, Explain view |
| 6 | Semantic toggle with local provider, consent UI, health check |
| 7 | Same services on the agent. Web uses them via the protocol |
| 8 | Mobile: lexical local or agent. Semantic via agent only |
| later | Content and file search with blob-keyed chunks |

**Spike S5 (add to architect section 14.3):** local embedding model in the Electron utilityProcess on macOS and Windows. Measure throughput, index size and flat-scan latency on 100k commits. Exit criterion (proposed): hybrid beats lexical-only on the labelled set, with no impact on S1's scroll.

**Proposed ADR 0015:** hybrid search is composed in core from exact, lexical and semantic signals, fused by rank. Embeddings are opt-in and provider-pluggable. Persistence sits behind SearchIndexStore. Original filter semantics are preserved.

---

## 5. Mermaid sequence diagrams

### SD-1: Generic hybrid query on Postgres (pghybrid model)

```mermaid
sequenceDiagram
  autonumber
  actor U as User
  participant App as Application
  participant Emb as Embedding model
  participant PG as Postgres (pgvector + FTS)

  U->>App: search "renewal notice period"
  App->>Emb: embed(query)
  Emb-->>App: query vector
  App->>PG: hybrid SQL ($1 vector, $2 text, $3 N, $4 K)
  activate PG
  PG->>PG: text_query - OR the lexemes into a tsquery
  par vector branch
    PG->>PG: vector_candidates - HNSW top N, filter inside, rank()
  and text branch
    PG->>PG: text_candidates - GIN top N, same filter, rank()
  end
  PG->>PG: FULL OUTER JOIN, score = sum of w/(60+rank)
  PG->>PG: join back, ts_headline on final page only
  PG-->>App: rows with score, vector_rank, text_rank
  deactivate PG
  App-->>U: results with matched_by badges
```

### SD-2: GitExt hybrid commit search (desktop)

```mermaid
sequenceDiagram
  autonumber
  actor U as User
  participant UI as Search UI (renderer)
  participant SS as SearchService
  participant G as GitRepository
  participant L as Lexical index (BM25)
  participant EP as EmbeddingProvider
  participant V as Vector index (flat)

  U->>UI: types "retry logic author:ana -wip"
  UI->>SS: search(query, scope)
  Note over SS: abort previous search, latest request wins
  SS->>SS: parse into text, filter, exclusions
  par exact signal
    SS->>G: resolve partial sha, refs, tags
    G-->>SS: exact ids
  and filter set
    SS->>G: streamed rev-list with filter flags
    G-->>SS: allowedIds
  end
  par lexical signal
    SS->>L: topN(tokens ORed, allowedIds, exclusions)
    L-->>SS: ranked ids
  and semantic signal
    SS->>EP: embed(query text)
    EP-->>SS: query vector
    SS->>V: topN(vector, allowedIds, exclusions)
    V-->>SS: ranked ids
  end
  SS->>SS: fuse(exact, lexical, semantic) by rank, tiebreak by sha
  SS->>G: load display fields for the top page of ids
  G-->>SS: subject, author, date, refs
  SS-->>UI: SearchHit list with ranks, matchedBy, escaped highlights
  UI-->>U: results and signal badges
```

### SD-3: Filter and exclusion handling (inside every signal)

```mermaid
sequenceDiagram
  autonumber
  participant SS as SearchService
  participant RF as revision-filter
  participant G as GitRepository
  participant L as Lexical
  participant V as Vector

  SS->>RF: build filter (branches, path, author, date range)
  RF-->>SS: filter model
  SS->>G: rev-list with filter flags (streamed)
  G-->>SS: allowedIds
  alt allowedIds is small
    SS->>L: scan allowedIds directly
    SS->>V: scan allowedIds directly
  else allowedIds is huge or no filter
    SS->>L: oversampled topN
    SS->>V: oversampled topN
    SS->>SS: drop ids not in allowed set
  end
  SS->>SS: remove exclusion matches from BOTH candidate lists
  Note over SS: never filter after fusion, or you get 6 hits when 20 were asked for
  SS->>SS: fuse
```

### SD-4: Incremental indexing

```mermaid
sequenceDiagram
  autonumber
  participant Idx as IndexingService
  participant St as SearchIndexStore
  participant G as GitRepository
  participant EP as EmbeddingProvider
  participant Bus as RepoChangedBus
  participant Ops as OperationService

  Bus-->>Idx: repoChanged or idle tick
  Idx->>St: readManifest(repoId)
  St-->>Idx: manifest (tokenizerVersion, model, indexedThrough)
  alt manifest mismatch (tokenizer or model changed)
    Idx->>St: mark affected signal for rebuild
  end
  Idx->>G: getRefs (live tips)
  G-->>Idx: tips
  Idx->>G: rev-list tips --not indexedThrough (read-only, no optional locks)
  G-->>Idx: new commit ids
  loop batches of about 500
    opt a mutation is running
      Idx->>Ops: wait until idle
    end
    Idx->>G: read commit batch (message, author, paths)
    G-->>Idx: commits
    Idx->>Idx: tokenize, build postings
    Idx->>St: upsertDocs(lexical)
    opt semantic enabled and provider ready
      Idx->>EP: embed(batch texts)
      EP-->>Idx: vectors
      Idx->>St: upsertDocs(vectors)
    end
  end
  Idx->>St: prune(live ids) lazily
  Idx->>St: write manifest (new indexedThrough, docCount)
  Note over Idx,Bus: indexing is read-only, so it never fires repoChanged
```

### SD-5: Semantic opt-in and consent

```mermaid
sequenceDiagram
  autonumber
  actor U as User
  participant UI as Settings UI
  participant SetS as SettingsService
  participant Idx as IndexingService
  participant EP as EmbeddingProvider

  U->>UI: enable semantic search for this repo
  UI->>SetS: read Search.EmbeddingProvider
  SetS-->>UI: provider id, leavesDevice flag
  alt provider.leavesDevice is true
    UI-->>U: consent dialog (commit text will be sent to endpoint)
    U-->>UI: accept or decline
    opt declined
      UI-->>U: stay lexical only
    end
  end
  UI->>SetS: save Search.SemanticEnabled, IndexWindow
  SetS->>Idx: start semantic backfill (window)
  loop until window covered
    Idx->>EP: embed(batch)
    EP-->>Idx: vectors
    Idx-->>UI: progress (coverage percent)
  end
  UI-->>U: semantic active, coverage shown in the status line
```

### SD-6: Agent mode (web and mobile search over the protocol)

```mermaid
sequenceDiagram
  autonumber
  actor U as User
  participant C as Client (web or mobile)
  participant P as protocol (WebSocket JSON-RPC)
  participant A as Agent (apps/server)
  participant SS as SearchService
  participant G as GitRepository (cli)

  U->>C: search text
  C->>P: search.query {repoId, query, scope}
  P->>A: typed call (no raw argv)
  A->>A: validate input, check repository root sandbox
  A->>SS: search(query, scope)
  SS->>G: filter set, exact lookup
  SS->>SS: lexical, semantic, fuse
  SS-->>A: SearchHit list
  A-->>P: result frame
  P-->>C: hits with ranks and escaped highlights
  C->>C: read SearchCapabilities, hide semantic toggle if none
  C-->>U: render results
```

### SD-7: Search Explain and "find"

```mermaid
sequenceDiagram
  autonumber
  actor Dev as Developer
  participant UI as Explain view
  participant SS as SearchService
  participant Ex as explain.ts
  participant St as SearchIndexStore
  participant G as GitRepository

  Dev->>UI: explain query, find "fix retry backoff"
  UI->>SS: explain(query, limit, nearMiss, find)
  SS->>SS: run the normal search with a wider window
  SS->>Ex: build report from per-signal ranks and raw scores
  Ex-->>UI: rows with exact, lexical, vector ranks and contributions, plus near-miss band
  alt find text provided
    SS->>St: is a doc containing the text indexed
    alt not indexed
      SS->>G: confirm the commit exists
      SS-->>UI: not indexed, check coverage or index window
    else indexed but below the window
      SS-->>UI: outranked at position N, widen near-miss
    else returned
      SS-->>UI: found at position N with signal ranks
    end
  end
  UI-->>Dev: report
```

### SD-8: Command palette search

```mermaid
sequenceDiagram
  autonumber
  actor U as User
  participant Pal as Palette UI
  participant SS as SearchService
  participant Reg as Command metadata (hotkeys, scripts, settings schema)
  participant EP as EmbeddingProvider

  U->>Pal: Mod+K then types "undo last commit"
  Pal->>SS: searchCommands(query)
  SS->>Reg: list command docs (id, title, description, keywords)
  par lexical
    SS->>SS: BM25 plus fuzzy over titles and keywords
  and semantic (optional)
    SS->>EP: embed(query)
    SS->>SS: cosine over cached command vectors
  end
  SS->>SS: fuse and tiebreak by command id
  SS-->>Pal: ranked commands with their hotkeys
  U->>Pal: pick a command
  Pal->>SS: execute command intent through the owning service
```

### SD-9: Index health check and rebuild

```mermaid
sequenceDiagram
  autonumber
  actor U as User
  participant UI as Settings UI
  participant H as Index health (doctor)
  participant St as SearchIndexStore
  participant G as GitRepository
  participant Idx as IndexingService

  U->>UI: run index health check
  UI->>H: check(repoId)
  H->>St: readManifest
  St-->>H: manifest
  H->>H: compare tokenizerVersion, model id, dimensions
  H->>G: getRefs and sample commit ids
  G-->>H: live ids
  H->>St: coverage per signal, orphaned ids
  opt recall check (only if ANN is added)
    H->>St: sample stored vectors
    H->>H: compare ANN result with brute-force result
  end
  H-->>UI: findings with severity and suggested fix
  opt user accepts rebuild
    UI->>Idx: rebuild affected signal
    Idx-->>UI: progress
  end
```

### SD-10: Latest-request-wins and stable pagination

```mermaid
sequenceDiagram
  autonumber
  actor U as User
  participant UI as Search UI
  participant SS as SearchService

  U->>UI: types "ret"
  UI->>SS: search("ret") request 1
  U->>UI: types "retry"
  UI->>SS: search("retry") request 2
  SS->>SS: abort request 1 (AbortSignal)
  SS-->>UI: results for request 2 (pool fixed at candidateLimit)
  U->>UI: scroll to page 2
  UI->>SS: page(session, offset 20)
  Note over SS: reuse the SAME fused pool, never regrow N per page
  alt offset beyond the pool
    SS-->>UI: error: raise candidateLimit (not an empty page)
  else inside the pool
    SS-->>UI: next page, stable order
  end
```

### Component view

```mermaid
flowchart LR
  subgraph Apps
    D["apps/desktop"]
    W["apps/web"]
    M["apps/mobile"]
    S["apps/server (agent)"]
  end
  subgraph Core["@gitext/core"]
    SVC["SearchService + IndexingService"]
    FS["features/search<br/>parser, tokenizer, bm25, vector, fusion, explain"]
    IF["interfaces<br/>EmbeddingProvider, SearchIndexStore"]
    GR["GitRepository (cli / isogit)"]
  end
  D --> SVC
  S --> SVC
  W -. "protocol" .-> S
  M -. "protocol" .-> S
  SVC --> FS
  SVC --> IF
  SVC --> GR
```

---

## 6. Implementation checklist

**Phase 1 (core, pure)**
- [ ] Domain types: SearchQuery, SearchDoc, SearchHit, SignalRank, IndexManifest.
- [ ] query-parser.ts with fixtures for author:, path:, quoted phrases, -exclusion and exclusion-only queries.
- [ ] tokenizer.ts with fixtures: SHAs, issue keys, camelCase, snake_case, CJK, paths.
- [ ] bm25.ts with OR semantics, parameters k1 and b, and a deterministic tiebreak.
- [ ] fusion.ts with a unit test that a single-signal hit still ranks, and a tiebreak test.
- [ ] SearchIndexStore interface and contract suite.
- [ ] Core compiles with lib ES2022, no Node or DOM types, and tests pass on Node, Hermes and browser.

**Phase 2 (desktop MVP)**
- [ ] IndexingService incremental via rev-list --not, read-only, with --no-optional-locks.
- [ ] Runs in the utilityProcess, pauses during mutations, cancels via AbortSignal.
- [ ] SearchService with exact + lexical, filter-to-allowedIds, latest-wins and a fixed pool.
- [ ] Palette (Mod+K) and commit search UI with signal badges and escaped highlights.
- [ ] Explain view with find mode.
- [ ] Labelled query set and CI metrics (section 8).

**Phase 6 (semantic)**
- [ ] EmbeddingProvider implementations (local ONNX, remote) with the leavesDevice flag.
- [ ] Consent UI and Search.* settings (marked as GitExt extensions).
- [ ] Flat-scan vector index with int8 quantization. Measure latency.
- [ ] Health check and manifest-mismatch rebuild.

**Definition of done for each signal**
- [ ] Contract suite passes on every adapter.
- [ ] Hybrid is at least as good as lexical-only and semantic-only on Recall@10, MRR and nDCG@10 on the labelled set.
- [ ] No regression in the existing filter and quick search.
- [ ] No search or index activity fires repoChanged.

---

## 7. Gotcha list (carry-over from pghybrid)

- [ ] Ids unique (SHA is, but verify under sha256 object format).
- [ ] Tokenizer and embedding model versions are recorded and enforced.
- [ ] Terms are ORed, not ANDed.
- [ ] Union fusion, never intersection.
- [ ] Filters and exclusions apply to every signal.
- [ ] Tiebreaker on every ordering.
- [ ] Candidate pool fixed across pages.
- [ ] Highlights escaped.
- [ ] Query and stored vectors use the same model, dimension and normalization.
- [ ] Remote embedding is opt-in with consent, and its payload is capped and scrubbed.
- [ ] Index is stored with user-only permissions and is deletable.

---

## 8. Evaluation plan

1. Build 30-100 (query -> expected sha) pairs from GitExt's own history and store them as a fixture under core/fixtures/search/.
2. In CI, report Recall@10, MRR and nDCG@10 for lexical-only, semantic-only and hybrid.
3. Gate: hybrid must win or tie on every metric. If not, treat it as a pipeline bug.
4. Tune in this order: tokenizer, candidate pool size (50 -> 100 -> 200), signal weights (using Explain's effective-weight view), optional reranker, optional recency decay.
5. Measure latency (lexical, palette, indexing throughput) and compare to the proposed budgets *(unverified until S5)*.

---

## 9. Open decisions

1. Ship semantic search in v1, or lexical + exact first? Recommendation: lexical + exact first, since it already beats git log --grep and carries no privacy surface.
2. Local vs remote embeddings. Local keeps repos private but adds a model to the install. The GPL-3.0 licence decision also affects which model licences can be bundled.
3. Pure-JS index vs SQLite FTS5 on desktop. Start pure-JS for portability. Add FTS5 only if S5 shows it is too slow.
4. Granularity: commit-level first. File and diff-level indexing cost more with uncertain gain.
5. Whether Search.* keys survive a round trip through the original app's settings loader *(unverified)*.

---

## 10. Not verified

- pghybrid package source (Config validation, build_query, adapters, explain, doctor), tests and CI. All claims about package internals come from its README and SQL files.
- GitExt repo files: only the pasted architecture text was available.
- Native-RRF syntax of Elasticsearch, OpenSearch, Qdrant and Weaviate.
- Every latency, throughput and size estimate marked *(unverified)*.
- Current web sources. Web search returned no results.

---

## 11. Sources

- pghybrid: https://github.com/pavangupta352/pghybrid (README; sql/hybrid_search.sql; sql/migration.sql; examples/langchain_retriever.py; docs/guides/supabase.md; docs/guides/neon-pg-search-removed.md)
- crag-hybrid-retriever: https://github.com/samimhamza/crag-hybrid-retriever (README)
- RRF paper cited by pghybrid: Cormack, Clarke & Buettcher (2009), https://dl.acm.org/doi/10.1145/1571941.1572114
- pgvector: https://github.com/pgvector/pgvector (cited by pghybrid for iterative index scans)
- ParadeDB pg_search: https://github.com/paradedb/paradedb (cited by pghybrid as prior art)
- VIO User Manual, Knowledge Base section: /user-manual/?section=knowledge#knowledge (documents Vector Search as semantic; no mention of BM25 or fusion)
- GitExt architecture: the document the user pasted.
