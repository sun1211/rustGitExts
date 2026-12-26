//! What the index keeps of one commit (ADR 0019): the display fields a result row needs, the text the literal checks
//! read, and the weighted term counts BM25 ranks. A commit's content never changes, so a `SearchDoc` stays valid for as
//! long as its id is reachable. Ported: $SRC `features/search/search-doc.ts`.

use crate::limits::SEARCH_DOC_TEXT_MAX_CHARS;
use crate::tokenizer::tokenize;
use crate::util::{is_js_space, js_trim, truncate_utf16};
use gx_git_model::{GitRevision, ObjectId};
use std::collections::BTreeMap;

/// The indexed form of a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchDoc {
    pub id: ObjectId,
    pub subject: String,
    pub author: Option<String>,
    pub author_email: Option<String>,
    pub committer: Option<String>,
    pub committer_email: Option<String>,
    /// Author time, Unix seconds.
    pub unix_time: i64,
    /// The whole message (subject first), cut to `SEARCH_DOC_TEXT_MAX_CHARS`; what snippets are taken from.
    pub message: String,
    /// Message and author name with runs of whitespace collapsed: what a phrase or an exclusion is looked up in.
    pub haystack: String,
}

/// BM25 field boosts: a word in the subject says more about a commit than one deep in its body.
const SUBJECT_BOOST: f64 = 3.0;
const AUTHOR_BOOST: f64 = 2.0;
const BODY_BOOST: f64 = 1.0;

/// Collapses every run of JS whitespace into one space.
fn collapse_whitespace(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_space = false;
    for c in text.chars() {
        if is_js_space(c) {
            if !in_space {
                out.push(' ');
            }
            in_space = true;
        } else {
            out.push(c);
            in_space = false;
        }
    }
    out
}

/// The doc for `revision`, or `None` for the artificial working-tree / index rows, which are not commits.
pub fn to_search_doc(revision: &GitRevision) -> Option<SearchDoc> {
    if revision.is_artificial() {
        return None;
    }
    // A single-line message has no stored body: the subject is the whole message.
    let message = truncate_utf16(
        revision.body.as_deref().unwrap_or(&revision.subject),
        SEARCH_DOC_TEXT_MAX_CHARS,
    )
    .to_string();
    let author_name = revision.author.as_deref().unwrap_or("");
    let haystack = js_trim(&collapse_whitespace(&format!("{message} {author_name}"))).to_string();
    Some(SearchDoc {
        id: revision.object_id.clone(),
        subject: revision.subject.clone(),
        author: revision.author.as_deref().map(str::to_owned),
        author_email: revision.author_email.as_deref().map(str::to_owned),
        committer: revision.committer.as_deref().map(str::to_owned),
        committer_email: revision.committer_email.as_deref().map(str::to_owned),
        unix_time: revision.author_unix_time,
        message,
        haystack,
    })
}

/// The weighted term frequencies BM25 indexes for `doc`: subject x3, author x2, rest of the message x1.
pub fn term_frequencies(doc: &SearchDoc) -> BTreeMap<String, f64> {
    let mut frequencies: BTreeMap<String, f64> = BTreeMap::new();
    let mut add = |text: &str, boost: f64| {
        for term in tokenize(text) {
            *frequencies.entry(term).or_insert(0.0) += boost;
        }
    };
    add(&doc.subject, SUBJECT_BOOST);
    add(doc.author.as_deref().unwrap_or(""), AUTHOR_BOOST);
    // The message starts with the subject, which is already counted at its own boost.
    let rest = doc
        .message
        .strip_prefix(doc.subject.as_str())
        .unwrap_or(&doc.message);
    add(rest, BODY_BOOST);
    frequencies
}

/// The text a vector is made from: subject and body, without the author (a name says nothing about the change).
pub fn embedding_text_of(doc: &SearchDoc) -> &str {
    &doc.message
}
