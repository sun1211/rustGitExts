//! L1 library search: the hybrid commit-search building blocks (ADR 0019): tokenizer, stop words, BM25, hash
//! embedding with a concept lexicon, vector scan, reciprocal rank fusion, literal matching, the query parser, search
//! documents and request normalisation. Ported: $SRC packages/core/src/features/search/*. Pure: it never reads a
//! repository; the search service (P3-05) feeds it commits.

mod bm25;
mod concepts;
mod fusion;
mod hash_embedding;
mod limits;
mod literal_match;
mod query_parser;
mod request;
mod search_doc;
mod stop_words;
mod tokenizer;
mod util;
mod vector;

pub use bm25::{Bm25Hit, Bm25Index, WeightedTerm};
pub use concepts::{concept_count, concepts_of};
pub use fusion::{fuse_signals, fuse_signals_default, FusedItem, FusionInput, RankedCandidate};
pub use hash_embedding::{
    embed_text, HashingEmbeddingProvider, HASH_EMBEDDING_DIMENSIONS, HASH_EMBEDDING_MODEL_ID,
};
pub use limits::*;
pub use literal_match::{
    contains_literal, cut_snippet, find_literal_ranges, highlight_ranges, merge_ranges, needles_of,
    CutSnippet, LiteralOptions,
};
pub use query_parser::{
    local_day_start, parse_search_query, parse_search_query_with, ParsedFilters, ParsedQuery,
};
pub use request::{empty_search_response, empty_search_response_default, normalize_search_request};
pub use search_doc::{embedding_text_of, term_frequencies, to_search_doc, SearchDoc};
pub use stop_words::{is_stop_word, remove_stop_words};
pub use tokenizer::{count_terms, split_identifier_parts, tokenize, unique_terms, TOKENIZER_VERSION};
pub use vector::{dot, normalize, DimensionMismatch, VectorHit, VectorIndex};
