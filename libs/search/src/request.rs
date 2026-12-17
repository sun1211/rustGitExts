//! Search requests arrive from a UI process across a trust boundary, so a host never hands them to the search service as
//! received: this builds a well-formed `SearchRequest` from whatever arrived, with every field coerced and bounded
//! (ADR 0019, "Security"). Ported: $SRC `features/search/request.ts`.

use crate::limits::{
    SEARCH_DEFAULT_RESULTS, SEARCH_INDEX_WINDOW, SEARCH_MAX_QUERY_LENGTH, SEARCH_MAX_RESULTS,
};
use crate::util::truncate_utf16;
use gx_git_model::{SearchIndexStatus, SearchRequest, SearchResponse, SearchScope};
use serde_json::Value;

/// A `SearchRequest` made from untrusted `input`: unknown fields are dropped and every value is coerced to its type and
/// bounds.
pub fn normalize_search_request(input: &Value) -> SearchRequest {
    // 1. Anything but a plain object reads as an empty one.
    let raw = input.as_object();
    let field = |name: &str| raw.and_then(|object| object.get(name));
    let query = field("query").and_then(Value::as_str).unwrap_or("");
    // 2. A number that is not finite or not a number at all falls back to the default page size.
    let wanted = match field("limit").and_then(Value::as_f64) {
        Some(limit) if limit.is_finite() => limit.floor(),
        _ => f64::from(SEARCH_DEFAULT_RESULTS),
    };
    SearchRequest {
        // One character past the limit stays, so the parser can still tell the text was cut and say so.
        query: truncate_utf16(query, SEARCH_MAX_QUERY_LENGTH + 1).to_string(),
        scope: if field("scope").and_then(Value::as_str) == Some("all-branches") {
            SearchScope::AllBranches
        } else {
            SearchScope::CurrentBranch
        },
        match_case: field("matchCase") == Some(&Value::Bool(true)),
        whole_word: field("wholeWord") == Some(&Value::Bool(true)),
        semantic: field("semantic") == Some(&Value::Bool(true)),
        limit: Some(wanted.clamp(1.0, f64::from(SEARCH_MAX_RESULTS)) as u32),
    }
}

/// The answer for a search that produced nothing (the repository has no session, or a newer search took over).
pub fn empty_search_response(window_limit: u32) -> SearchResponse {
    SearchResponse {
        hits: Vec::new(),
        pool_size: 0,
        status: SearchIndexStatus {
            indexed_commits: 0,
            window_limit,
            is_window_truncated: false,
            semantic_model_id: None,
            semantic_coverage: 0.0,
        },
        notices: Vec::new(),
    }
}

/// [`empty_search_response`] with the default index window.
pub fn empty_search_response_default() -> SearchResponse {
    empty_search_response(SEARCH_INDEX_WINDOW)
}
