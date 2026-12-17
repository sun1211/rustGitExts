/**
 * Exports `$SRC` search results to `fixtures/search/cases.json` (P2-05).
 * Run from `packages/core`:  pnpm exec vite-node ../../fixtures/search/export.ts
 * Sections: tokens, stops, concepts, embeds (f32 vectors), bm25 (random corpora + edits + queries), vectors, fusions,
 * literals (findLiteralRanges/contains/needles/highlight/cutSnippet), parses (UTC), requests, docs, ranking (labelled
 * corpus through BM25 + hash embedding + fusion, the way SearchService composes them).
 */
process.env["TZ"] = "UTC"; // `since:` / `until:` are local midnights; pin the zone so the fixture is reproducible.
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { Bm25Index, type WeightedTerm } from "../../packages/core/src/features/search/bm25.js";
import { conceptsOf } from "../../packages/core/src/features/search/commit-concepts.js";
import { fuseSignals, type FusionInput } from "../../packages/core/src/features/search/fusion.js";
import { HashingEmbeddingProvider, embedText } from "../../packages/core/src/features/search/hash-embedding.js";
import { containsLiteral, cutSnippet, findLiteralRanges, highlightRanges, mergeRanges, needlesOf } from "../../packages/core/src/features/search/literal-match.js";
import { parseSearchQuery } from "../../packages/core/src/features/search/query-parser.js";
import { emptySearchResponse, normalizeSearchRequest } from "../../packages/core/src/features/search/request.js";
import { embeddingTextOf, termFrequencies, toSearchDoc } from "../../packages/core/src/features/search/search-doc.js";
import { isStopWord, removeStopWords } from "../../packages/core/src/features/search/stop-words.js";
import { countTerms, splitIdentifierParts, tokenize, uniqueTerms } from "../../packages/core/src/features/search/tokenizer.js";
import { VectorIndex, normalize } from "../../packages/core/src/features/search/vector.js";
import { makeFakeRevision } from "../../packages/core/src/testing/index.js";
import { SEARCH_CORPUS, SEARCH_QUERIES } from "../../packages/core/test/fixtures/search/commits.js";

const here = dirname(fileURLToPath(import.meta.url));

function prng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const random = prng(2026);
const int = (n: number): number => Math.floor(random() * n);
const pick = <T>(items: readonly T[]): T => items[int(items.length)] as T;

// ---- text generation -------------------------------------------------------------------------------------------
const PIECES = [
  "retry", "Retry", "retryPolicy", "RetryPolicy", "retry_policy", "HTTPServer", "parseHTTPResponse", "GX-1234", "gx-9", "cherry-pick", "--force", "_private_", "a1B2c3d4", "deadbeef", "DEADBEEF1234567", "1f2e3d4c5b6a79881f2e3d4c5b6a79881f2e3d4c",
  "fix", "fixes", "fixed", "fixing", "retries", "retried", "removing", "bug", "undo", "revert", "the", "After", "to", "be", "OR", "not", "src/app/main.ts", "a.b.c", "x_y", "A_B", "a_b",
  "Réparer", "bogue", "ÉCOLE", "İstanbul", "ǅungla", "ΣΊΣΥΦΟΣ", "ß", "straße", "ﬁnal", "検索機能", "検索", "add検索", "한국어", "ひらがな", "カタカナ", "漢字Kanji", "😀", "x😀y", "𝒳retry", "école", "naïve", "ß ǆ",
  "42", "3.14", "v2", "ABC123def", "camelCaseWord", "XMLHttpRequest", "iOS", "macOS", "x", "a", "I", "_", "-", "--", "...", "!!!", "(retry)", "[a]", "\u00a0", "\ttab", "x\ny",
];
const SEPARATORS = [" ", " ", " ", "  ", "\n", ", ", ". ", " - ", "/", "\t"];
function text(maxPieces: number): string {
  const count = int(maxPieces + 1);
  let out = "";
  for (let i = 0; i < count; i += 1) {
    out += pick(PIECES) + pick(SEPARATORS);
  }
  return out;
}
/** Text that never ends in a lone surrogate or splits a pair at a cut (all our generators use whole characters). */
const texts: string[] = [...PIECES, ""];
for (let i = 0; i < 400; i += 1) {
  texts.push(text(6));
}

// ---- tokens ---------------------------------------------------------------------------------------------------
const tokens = texts.map((input) => ({
  text: input,
  tokens: tokenize(input),
  unique: uniqueTerms(input),
  counts: [...countTerms(tokenize(input))].sort((a, b) => (a[0] < b[0] ? -1 : 1)),
  parts: splitIdentifierParts(input),
}));

// ---- stop words -------------------------------------------------------------------------------------------------
const STOP_SAMPLE = ["a", "A", "The", "AFTER", "retry", "yours", "your", "youre", "i", "I", "itself", "", "über", "THE", "wouldn't", "would"];
const stops = {
  words: STOP_SAMPLE.map((word) => ({ word, stop: isStopWord(word) })),
  lists: Array.from({ length: 120 }, () => {
    const words = Array.from({ length: int(6) }, () => pick(STOP_SAMPLE.concat(["fix", "crash", "to", "be", "or", "not"])));
    return { words, result: removeStopWords(words) };
  }),
};

// ---- concepts ---------------------------------------------------------------------------------------------------
const conceptWords = new Set<string>(["zebra", "", "s", "es", "ies", "ied", "ed", "ing", "fixing", "fixed", "fixes", "retried", "removing", "stopped", "bugs", "classes", "tries", "tried", "wi", "added", "adding", "undone"]);
for (const input of texts) {
  for (const term of tokenize(input)) {
    conceptWords.add(term);
  }
}
for (const word of ["fix", "bug", "add", "remove", "update", "retry", "revert", "merge", "ui", "style", "config", "default", "index", "cache", "read", "write", "log", "test", "version", "ship", "view", "window", "focus", "filter", "find", "match"]) {
  for (const suffix of ["", "s", "es", "ed", "d", "ing", "ies", "ied", "y"]) {
    conceptWords.add(word + suffix);
    conceptWords.add(word.slice(0, -1) + suffix);
  }
}
const concepts = [...conceptWords].map((word) => ({ word, concepts: [...conceptsOf(word)] }));

// ---- embeddings -------------------------------------------------------------------------------------------------
const embedTexts = [...texts.slice(0, 160), "fix the crash", "undo", "revert", "retries", "retry", "!!!", "x ".repeat(300), "retry retry retry retry fix fix", ...SEARCH_CORPUS.map((c) => c.subject)];
const embeds = embedTexts.map((input) => ({ text: input, vector: Array.from(embedText(input)) }));
const provider = new HashingEmbeddingProvider();
const longText = `retry ${"x ".repeat(provider.maxInputChars)} zebra`;
const providerEmbeds = (await provider.embed([longText])).map((vector) => ({ text: longText, vector: Array.from(vector) }));

// ---- bm25 ---------------------------------------------------------------------------------------------------------
const VOCAB = ["retry", "retries", "retrying", "return", "policy", "polish", "fix", "fixes", "fixing", "crash", "crashes", "the", "a", "network", "netw", "networking", "x", "y", "zed", "zebra", "gx-1", "gx-2", "😀", "𝒳abc", "\uffeeabcd", "abcde", "abcdef", "abcdefg"];
const pad = (ordinal: number): string => String(ordinal).padStart(4, "0");
const bm25Cases = Array.from({ length: 60 }, () => {
  const docCount = int(30) + 1;
  const docs: [string, number][][] = Array.from({ length: docCount }, () => {
    const terms = new Map<string, number>();
    for (let i = 0; i < int(10) + 1; i += 1) {
      terms.set(pick(VOCAB), (int(4) + 1) * pick([1, 1, 2, 3]));
    }
    return [...terms];
  });
  // Edits after the initial load: removals, re-adds under the same ordinal, removals of unknown ordinals.
  const edits = Array.from({ length: int(8) }, () => (random() < 0.5 ? { op: "remove", ordinal: int(docCount + 3) } : { op: "add", ordinal: int(docCount + 3), terms: [[pick(VOCAB), int(3) + 1]] as [string, number][] }));
  const index = new Bm25Index();
  const add = (ordinal: number, terms: [string, number][]): void => index.add(ordinal, new Map(terms));
  docs.forEach((terms, ordinal) => add(ordinal, terms));
  for (const edit of edits) {
    if (edit.op === "remove") {
      index.remove(edit.ordinal);
    } else {
      add(edit.ordinal, edit.terms ?? []);
    }
  }
  const searches = Array.from({ length: 6 }, () => {
    const terms: WeightedTerm[] = Array.from({ length: int(5) }, () => ({ term: pick(VOCAB), weight: pick([1, 0.4, 2, 0.1]) }));
    const limit = pick([1, 3, 10, 200]);
    const modulus = pick([1, 2, 3]);
    const remainder = int(modulus);
    const reverse = flagOf();
    const accepts = (ordinal: number): boolean => modulus === 1 || ordinal % modulus !== remainder;
    const tieBreak = (ordinal: number): string => (reverse ? String(99 - ordinal).padStart(4, "0") : pad(ordinal));
    return { terms, limit, modulus, remainder, reverse, hits: index.search(terms, limit, accepts, tieBreak) };
  });
  const prefixes = ["retr", "ret", "retry", "net", "netw", "fix", "polic", "abcd", "𝒳a", "\uffee", "😀", ""].map((prefix) => ({ prefix, expansions: index.expandPrefix(prefix) }));
  return { docs, edits, size: index.size, frequencies: VOCAB.map((term) => [term, index.documentFrequency(term)]), searches, prefixes };
});
function flagOf(): boolean {
  return random() < 0.5;
}
// A vocabulary wider than the expansion cap, to see the cut.
const wide = new Bm25Index();
Array.from({ length: 70 }, (_, i) => wide.add(i, new Map([[`prefix${i % 7 === 0 ? "" : "x"}${i}`, 1 + (i % 3)]])));
const bm25Wide = { size: wide.size, expansions: wide.expandPrefix("prefix") };

// ---- vectors ------------------------------------------------------------------------------------------------------
const vectorCases = Array.from({ length: 40 }, () => {
  const dims = pick([1, 2, 4, 8]);
  const count = int(20) + 1;
  const vectors = Array.from({ length: count }, () => Array.from({ length: dims }, () => (random() < 0.15 ? 0 : random() * 2 - 1)));
  const index = new VectorIndex(dims);
  vectors.forEach((vector, ordinal) => index.set(ordinal, normalize(new Float32Array(vector))));
  const queries = Array.from({ length: 4 }, () => {
    const query = Array.from({ length: pick([dims, dims, dims + 1]) }, () => random() * 2 - 1);
    const limit = pick([1, 5, 50]);
    const minScore = pick([-1, 0, 0.3, 0.9]);
    const modulus = pick([1, 2, 3]);
    const accepts = (ordinal: number): boolean => modulus === 1 || ordinal % modulus !== 0;
    const queryVector = query.length === dims ? normalize(new Float32Array(query)) : new Float32Array(query);
    return { query: Array.from(queryVector), limit, minScore, modulus, hits: index.nearest(queryVector, limit, minScore, accepts, (o) => pad(o)) };
  });
  return { dims, vectors: vectors.map((vector) => Array.from(normalize(new Float32Array(vector)))), queries };
});

// ---- fusion -------------------------------------------------------------------------------------------------------
const IDS = ["a", "b", "c", "d", "e", "f", "g", "😀x", "\uffeex", "aa", "A"];
const fusions = Array.from({ length: 150 }, () => {
  const signals = (["exact", "lexical", "semantic"] as const).filter(() => random() < 0.8);
  const inputs: FusionInput[] = signals.map((signal) => ({ signal, weight: pick([1, 4, 0.5, 2]), ranked: Array.from({ length: int(8) }, (_, i) => ({ id: pick(IDS), score: 10 - i + (random() < 0.5 ? 0.5 : 0) })) }));
  const k = pick([60, 60, 1, 10]);
  return { inputs, k, fused: fuseSignals(inputs, k) };
});

// ---- literals -----------------------------------------------------------------------------------------------------
const NEEDLES = ["retry", "Retry", "a", "aa", "ab", "x", "İ", "i", "İstanbul", "ß", "ss", "😀", "𝒳", "retryPolicy", "Policy", "é", "É", "ǆ", "ǅ", " ", ".", "ΣΊ", "σ", "ς", "_", "1", "A_B", "a_b", "検索", "ﬁ", "fi", "", "ab ", "ǅ "];
const literalTexts = [...texts.slice(0, 120), "Retry, retry, RETRY", "İstanbul retry", "aaa", "retry_policy", "(retry) now", "İİİ retry İ", "Σ ΣΣ ς σ", "x😀retry😀y", "😀😀😀"];
// `$SRC` never sees an astral letter just BEFORE a needle in whole-word mode (it reads the lone low surrogate); the port
// reads the whole pair, so those cases are left out of the replay.
const hasAstralWord = (value: string): boolean => /[\u{10000}-\u{10FFFF}]/u.test(value) && /[\p{L}\p{N}]/u.test([...value].filter((c) => c.codePointAt(0)! > 0xffff).join(""));
const literals = literalTexts.flatMap((input) =>
  Array.from({ length: 4 }, () => {
    // Half of the needles are pieces of the text itself, so matches (and whole-word edges) really occur.
    const chars = [...input];
    const from = int(Math.max(1, chars.length));
    const needle = random() < 0.5 && chars.length > 0 ? chars.slice(from, from + 1 + int(6)).join("") : pick(NEEDLES);
    const options = { matchCase: flagOf(), wholeWord: flagOf() };
    return { text: input, needle, options, ranges: findLiteralRanges(input, needle, options), contains: containsLiteral(input, needle, options) };
  }).filter((entry) => !(entry.options.wholeWord && hasAstralWord(entry.text))),
);
const needleCases = PIECES.concat(["a_policy", "retryPolicy", "plain", "x_y_z", "😀_ab"]).map((word) => ({ word, needles: needlesOf(word) }));
const rangeSets = Array.from({ length: 60 }, () => {
  const ranges = Array.from({ length: int(6) }, () => {
    const start = int(20);
    return { start, end: start + int(6) };
  });
  return { ranges, merged: mergeRanges(ranges) };
});
const highlights = literalTexts.slice(0, 80).map((input) => {
  const needles = Array.from({ length: int(3) + 1 }, () => pick(NEEDLES));
  const options = { matchCase: flagOf(), wholeWord: flagOf() };
  return { text: input, needles, options, ranges: highlightRanges(input, needles, options) };
}).filter((entry) => !(entry.options.wholeWord && hasAstralWord(entry.text)));
const snippetLines = [
  "retry here",
  `${"x".repeat(300)}retry${"y".repeat(300)}`,
  `retry${"y".repeat(400)}`,
  `${"é".repeat(170)}retry`,
  "x".repeat(160),
  "x".repeat(161),
  `${"x".repeat(100)}retry${"y".repeat(100)}`,
  `${"x".repeat(150)}retry`,
  "",
];
const snippets = snippetLines.flatMap((line) => {
  const found = findLiteralRanges(line, "retry", { matchCase: false, wholeWord: false });
  return [found, [], found.slice(0, 1), [{ start: 0, end: 3 }, { start: 155, end: 158 }]].map((ranges) => ({ line, ranges, cut: cutSnippet(line, ranges) }));
});

// ---- query parser -------------------------------------------------------------------------------------------------
const QUERY_PIECES = ["retry", "logic", "author:ana", "author:", "AUTHOR:Ana", 'committer:"Bo Li"', "path:src/net", "path:../x", "path:/etc", "path:C:\\x", "path:a/../b", "since:2026-01-10", "until:2026-01-12", "after:2026-02-28", "before:2026-02-31", "since:yesterday", "since:0099-01-01", "since:2026-13-01", "since:2026-00-10", "since:2026-1-1", "until:2024-02-29", "until:2023-02-29",
  '"exponential backoff"', '"half open', '""', '" "', "-wip", '-"do not merge"', "-", "- b", "fix:", "fix: crash", "feat:parser", "re-add", "a", "-a", "--x", "ü", "😀", "x😀y", "\u00a0", "\t", "  ", "key:val", "Author:x", "date:2026-01-01", "path:", 'author:"x y"', '-author:ana', "ſince:2026-01-01"];
const parses = Array.from({ length: 400 }, () => {
  const raw = Array.from({ length: int(8) }, () => pick(QUERY_PIECES)).join(pick([" ", " ", "  ", "\n"]));
  return { raw, parsed: parseSearchQuery(raw) };
});
const longWords = Array.from({ length: 45 }, (_, i) => `w${i}`).join(" ");
const longPhrases = Array.from({ length: 40 }, (_, i) => `"p ${i}"`).join(" ");
for (const raw of [longWords, `${longWords} -wip`, longPhrases, `${longPhrases} ${longWords}`, "a".repeat(650), `${"é".repeat(700)}`, `${"word ".repeat(120)}`, "-wip -fixup", "author:ana -wip", "   ", ""]) {
  parses.push({ raw, parsed: parseSearchQuery(raw) });
}

// ---- requests -----------------------------------------------------------------------------------------------------
const requestInputs: unknown[] = [
  { query: "retry", scope: "all-branches", matchCase: true, wholeWord: true, semantic: true, limit: 10 },
  undefined, null, 42, "retry", [], true, {},
  { query: 123, scope: "everywhere", matchCase: "yes", wholeWord: 1, semantic: "true" },
  { limit: 1e9 }, { limit: -5 }, { limit: 7.9 }, { limit: 0 }, { limit: 0.5 }, { limit: -0.5 }, { limit: "10" }, { limit: null }, { limit: 1e300 }, { limit: 200 }, { limit: 201 }, { limit: 1 },
  { query: "a".repeat(5_000) }, { query: "a".repeat(501) }, { query: "a".repeat(500) }, { query: "é".repeat(600) },
  { query: "x", extra: "<script>" }, { scope: "current-branch" }, { scope: "all-branches" }, { matchCase: true }, { semantic: false },
  { query: `${"a".repeat(499)}😀` }, { query: `${"a".repeat(497)}😀😀` },
];
const requests = requestInputs.map((input) => {
  const wire = input === undefined ? { missing: true } : { value: JSON.parse(JSON.stringify(input)) };
  return { input: wire, request: normalizeSearchRequest("value" in wire ? wire.value : undefined), json: input === undefined ? null : undefined };
});
const emptyResponses = [undefined, 20_000, 5, 0].map((limit) => ({ limit: limit ?? null, response: JSON.parse(JSON.stringify(limit === undefined ? emptySearchResponse() : emptySearchResponse(limit))) }));

// ---- docs -----------------------------------------------------------------------------------------------------------
const docCases = Array.from({ length: 80 }, (_, i) => {
  const subject = text(3).trim() || "subject";
  const body = random() < 0.6 ? `${text(6)}\n\n${text(6)}` : undefined;
  const revision = makeFakeRevision(i + 1, { subject, body, author: pick(["Ana  Silva", "Bo Li", "Ünïcode Ñame", "", "A\tB"]), time: int(1_700_000_000) });
  const doc = toSearchDoc(revision);
  return { revision: JSON.parse(JSON.stringify(revision)), doc: JSON.parse(JSON.stringify(doc)), frequencies: doc === undefined ? null : [...termFrequencies(doc)].sort((a, b) => (a[0] < b[0] ? -1 : 1)), embeddingText: doc === undefined ? null : embeddingTextOf(doc) };
});
const hugeRevision = makeFakeRevision(999, { subject: "subject", body: "x".repeat(12_000) });
docCases.push({ revision: JSON.parse(JSON.stringify(hugeRevision)), doc: JSON.parse(JSON.stringify(toSearchDoc(hugeRevision))), frequencies: null, embeddingText: null });
const artificialRows = ["1", "2", "3"].map((digit) => ({ ...makeFakeRevision(1, { subject: "uncommitted" }), objectId: digit.repeat(40) as never }));
const artificial = artificialRows.map((row) => ({ revision: row, doc: toSearchDoc(row) ?? null }));

// ---- ranking: the labelled corpus through BM25 + hash embedding + fusion ----------------------------------------------
const revisions = SEARCH_CORPUS.map((spec, index) => makeFakeRevision(index + 1, spec));
const docs = revisions.map((revision) => toSearchDoc(revision)!);
const bm25 = new Bm25Index();
const vectors = new VectorIndex(256);
docs.forEach((doc, ordinal) => {
  bm25.add(ordinal, termFrequencies(doc));
  vectors.set(ordinal, embedText(embeddingTextOf(doc)));
});
const idOf = (ordinal: number): string => docs[ordinal]!.id;
const ranking = SEARCH_QUERIES.map((labelled) => {
  const parsed = parseSearchQuery(labelled.query);
  // The lexical terms exactly as SearchService composes them (prefix expansion at weight 0.4, not whole-word).
  const weights = new Map<string, number>();
  const put = (term: string, weight: number): void => void weights.set(term, Math.max(weights.get(term) ?? 0, weight));
  for (const piece of [...removeStopWords(parsed.words), ...parsed.phrases]) {
    const pieceTokens = tokenize(piece);
    pieceTokens.forEach((token) => put(token, 1));
    const typed = pieceTokens[0];
    if (typed !== undefined) {
      bm25.expandPrefix(typed).forEach((expansion) => put(expansion, 0.4));
    }
  }
  const terms = [...weights].map(([term, weight]) => ({ term, weight }));
  const lexical = bm25.search(terms, 200, () => true, idOf).map((hit) => ({ id: idOf(hit.ordinal), score: hit.score }));
  const queryVector = embedText([...parsed.words, ...parsed.phrases].join(" ").slice(0, provider.maxInputChars));
  const semantic = vectors.nearest(queryVector, 200, provider.minSimilarity, () => true, idOf).map((hit) => ({ id: idOf(hit.ordinal), score: hit.score }));
  const fused = fuseSignals([
    { signal: "lexical", weight: 1, ranked: lexical },
    { signal: "semantic", weight: 1, ranked: semantic },
  ]);
  return { query: labelled.query, expected: labelled.expectedSubject, lexical, semantic, fused };
});

const out = { tokens, stops, concepts, embeds, providerEmbeds, bm25Cases, bm25Wide, vectorCases, fusions, literals, needleCases, rangeSets, highlights, snippets, parses, requests, emptyResponses, docCases, artificial: JSON.parse(JSON.stringify(artificial)), revisions: JSON.parse(JSON.stringify(revisions)), ranking, conceptCount: undefined };
writeFileSync(join(here, "cases.json"), `${JSON.stringify(out)}\n`);
console.log(`tokens=${tokens.length} concepts=${concepts.length} embeds=${embeds.length} bm25=${bm25Cases.length} vectors=${vectorCases.length} fusions=${fusions.length} literals=${literals.length} parses=${parses.length} requests=${requests.length} docs=${docCases.length} ranking=${ranking.length}`);
