//! Hybrid commit search models (ADR 0019). Ported: $SRC packages/core/src/domain/models/search.ts.

use crate::primitives::ObjectId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One retriever of the hybrid pipeline: a deterministic id/ref hit, BM25 keywords, or embedding similarity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SearchSignal {
    Exact,
    Lexical,
    Semantic,
}

/// Which history is searched: what `HEAD` reaches, or every branch, tag and remote-tracking ref.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SearchScope {
    CurrentBranch,
    AllBranches,
}

/// What a UI asks for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchRequest {
    /// Raw query text with the operators `author:` `committer:` `path:` `since:` `until:`, phrases, `-exclusions`.
    pub query: String,
    pub scope: SearchScope,
    /// A keyword only counts as a literal match when its letter case is identical.
    pub match_case: bool,
    /// A keyword only counts as a literal match as a whole word.
    pub whole_word: bool,
    /// Also rank commits by meaning (embedding similarity).
    pub semantic: bool,
    /// How many hits to return; clamped to `SEARCH_MAX_RESULTS`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// A span of text as UTF-16 offsets (`end` exclusive), the unit the `$SRC` UI highlights with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextRange {
    pub start: u32,
    pub end: u32,
}

/// A message line that matched, cut to a readable window, with the matches inside it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchSnippet {
    pub text: String,
    pub ranges: Vec<TextRange>,
}

/// How one signal saw a hit.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SearchSignalDetail {
    /// 1-based position among the candidates of this signal.
    pub rank: u32,
    /// Raw retriever score: BM25 for lexical, cosine similarity for semantic, 1 for exact.
    pub score: f64,
    /// The reciprocal-rank-fusion share this signal gave the hit: `weight / (k + rank)`.
    pub contribution: f64,
}

/// One commit found by a search.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub object_id: ObjectId,
    pub subject: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// Author time, Unix seconds.
    pub unix_time: i64,
    /// The fused score; 0 for a filter-only query.
    pub score: f64,
    /// The signals that found the commit, best contributor first.
    pub matched_by: Vec<SearchSignal>,
    pub signals: BTreeMap<SearchSignal, SearchSignalDetail>,
    pub subject_ranges: Vec<TextRange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snippet: Option<SearchSnippet>,
}

/// Something about the query the UI should tell the user instead of silently ignoring.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SearchNoticeKind {
    QueryTruncated,
    TermsDropped,
    ExclusionsOnly,
    InvalidDate,
    InvalidPath,
    SemanticUnavailable,
    WindowTruncated,
}

/// One notice; `detail` is the offending operator or value, never repository content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchNotice {
    pub kind: SearchNoticeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// What the index covers right now.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchIndexStatus {
    pub indexed_commits: u32,
    /// The most commits one scope indexes (`SEARCH_INDEX_WINDOW`).
    pub window_limit: u32,
    /// The history is longer than the window: its oldest commits are not searchable.
    pub is_window_truncated: bool,
    /// Id of the embedding model whose vectors exist, or `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semantic_model_id: Option<String>,
    /// Share of the indexed commits that have a vector, 0..1.
    pub semantic_coverage: f64,
}

/// The answer to a [`SearchRequest`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub hits: Vec<SearchHit>,
    /// Distinct commits any signal proposed (before `limit` cut the list).
    pub pool_size: u32,
    pub status: SearchIndexStatus,
    pub notices: Vec<SearchNotice>,
}

#[cfg(test)]
mod tests {
    use super::*;

    // Edge: a request round-trips through JSON with $SRC field names and the optional limit omitted.
    #[test]
    fn request_json_round_trip() {
        let json =
            r#"{"query":"fix","scope":"all-branches","matchCase":false,"wholeWord":true,"semantic":false}"#;
        let req: SearchRequest = serde_json::from_str(json).unwrap();
        assert_eq!(req.scope, SearchScope::AllBranches);
        assert!(req.whole_word);
        assert_eq!(serde_json::to_string(&req).unwrap(), json);
    }
}
