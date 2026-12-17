//! An in-memory inverted index with Okapi BM25 scoring: the lexical signal of hybrid search (ADR 0019). Query terms
//! are OR-ed (a document matching any of them is a candidate) and ranking provides the precision, so a long
//! natural-language question still finds something instead of nothing. Ported: $SRC `features/search/bm25.ts`.

use crate::limits::{SEARCH_PREFIX_EXPANSION_LIMIT, SEARCH_PREFIX_MIN_LENGTH};
use crate::util::{cmp_utf16, js_log, utf16_len};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};

/// Standard BM25 parameters: term-frequency saturation and length normalisation.
const BM25_K1: f64 = 1.2;
const BM25_B: f64 = 0.75;

/// A query term and how much it counts: an exact word weighs more than a prefix expansion of it.
#[derive(Clone, Debug, PartialEq)]
pub struct WeightedTerm {
    pub term: String,
    pub weight: f64,
}

/// One scored candidate, in the document ordinal the index was fed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bm25Hit {
    pub ordinal: u32,
    pub score: f64,
}

/// Inverted index over documents addressed by a dense integer ordinal.
#[derive(Debug, Default)]
pub struct Bm25Index {
    /// term -> (ordinal -> term frequency); ordinals ascend, which fixes the order equal scores keep.
    postings: HashMap<String, BTreeMap<u32, f64>>,
    /// ordinal -> the terms it contributed, so removing it can clean the postings.
    doc_terms: HashMap<u32, Vec<String>>,
    /// ordinal -> document length (sum of its term frequencies).
    doc_lengths: HashMap<u32, f64>,
    total_length: f64,
}

impl Bm25Index {
    /// An empty index.
    pub fn new() -> Self {
        Self::default()
    }

    /// Documents currently in the index.
    pub fn size(&self) -> usize {
        self.doc_lengths.len()
    }

    /// Adds (or replaces) the document `ordinal` with its term frequencies.
    pub fn add<V: Copy + Into<f64>>(&mut self, ordinal: u32, frequencies: &BTreeMap<String, V>) {
        // 1. A re-added ordinal must not leave its old postings behind.
        self.remove(ordinal);
        let mut length = 0.0;
        for (term, frequency) in frequencies {
            let frequency: f64 = (*frequency).into();
            self.postings
                .entry(term.clone())
                .or_default()
                .insert(ordinal, frequency);
            length += frequency;
        }
        self.doc_terms
            .insert(ordinal, frequencies.keys().cloned().collect());
        self.doc_lengths.insert(ordinal, length);
        self.total_length += length;
    }

    /// Drops the document `ordinal`, if present.
    pub fn remove(&mut self, ordinal: u32) {
        let Some(terms) = self.doc_terms.remove(&ordinal) else {
            return;
        };
        for term in terms {
            if let Some(posting) = self.postings.get_mut(&term) {
                posting.remove(&ordinal);
                // 1. An empty posting list would keep a dead word in the vocabulary (and in prefix expansion).
                if posting.is_empty() {
                    self.postings.remove(&term);
                }
            }
        }
        self.total_length -= self.doc_lengths.remove(&ordinal).unwrap_or(0.0);
    }

    /// How many documents contain `term`.
    pub fn document_frequency(&self, term: &str) -> usize {
        self.postings.get(term).map_or(0, BTreeMap::len)
    }

    /// The vocabulary words that start with `prefix` (but are not `prefix` itself), most common first: what a
    /// half-typed word may become. Bounded by `SEARCH_PREFIX_EXPANSION_LIMIT`.
    pub fn expand_prefix(&self, prefix: &str) -> Vec<String> {
        // 1. Short prefixes match too much of the vocabulary to say anything.
        if utf16_len(prefix) < SEARCH_PREFIX_MIN_LENGTH {
            return Vec::new();
        }
        let prefix_len = utf16_len(prefix);
        let mut matches: Vec<(&String, usize)> = self
            .postings
            .iter()
            .filter(|(term, _)| utf16_len(term) > prefix_len && term.starts_with(prefix))
            .map(|(term, posting)| (term, posting.len()))
            .collect();
        // 2. Most common first, alphabetical among equals: the same query always expands the same way.
        matches.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| cmp_utf16(a.0, b.0)));
        matches
            .into_iter()
            .take(SEARCH_PREFIX_EXPANSION_LIMIT)
            .map(|(term, _)| term.clone())
            .collect()
    }

    /// Scores every document that holds at least one of `terms` (OR), best first, ties broken by `tie_break`.
    /// `accepts` is the filter every signal applies *before* ranking, so a filtered-out document never takes a
    /// candidate slot.
    pub fn search(
        &self,
        terms: &[WeightedTerm],
        limit: usize,
        accepts: &dyn Fn(u32) -> bool,
        tie_break: &dyn Fn(u32) -> String,
    ) -> Vec<Bm25Hit> {
        let document_count = self.doc_lengths.len();
        if document_count == 0 || terms.is_empty() {
            return Vec::new();
        }
        let n = document_count as f64;
        // `x || 1` in `$SRC`: an average of 0 (or NaN) falls back to 1.
        let average = self.total_length / n;
        let average_length = if average == 0.0 || average.is_nan() {
            1.0
        } else {
            average
        };
        // Scores in first-touched order (a stable sort keeps that order for equal scores and keys).
        let mut order: Vec<u32> = Vec::new();
        let mut scores: HashMap<u32, f64> = HashMap::new();
        for WeightedTerm { term, weight } in terms {
            let Some(posting) = self.postings.get(term) else {
                continue;
            };
            // 1. idf = ln(1 + (N - n + 0.5) / (n + 0.5)): rare words count more, and it never goes negative.
            let size = posting.len() as f64;
            let idf = js_log(1.0 + (n - size + 0.5) / (size + 0.5));
            for (ordinal, frequency) in posting {
                if !accepts(*ordinal) {
                    continue;
                }
                let length = self.doc_lengths.get(ordinal).copied().unwrap_or(0.0);
                let norm = frequency + BM25_K1 * (1.0 - BM25_B + (BM25_B * length) / average_length);
                let gain = weight * idf * ((frequency * (BM25_K1 + 1.0)) / norm);
                match scores.get_mut(ordinal) {
                    Some(score) => *score += gain,
                    None => {
                        order.push(*ordinal);
                        scores.insert(*ordinal, gain);
                    }
                }
            }
        }
        let mut hits: Vec<Bm25Hit> = order
            .into_iter()
            .map(|ordinal| Bm25Hit {
                ordinal,
                score: scores.get(&ordinal).copied().unwrap_or(0.0),
            })
            .collect();
        // 2. Deterministic order: score, then the caller's stable key (the commit id).
        hits.sort_by(|a, b| {
            if b.score != a.score {
                return b.score.partial_cmp(&a.score).unwrap_or(Ordering::Equal);
            }
            cmp_utf16(&tie_break(a.ordinal), &tie_break(b.ordinal))
        });
        hits.truncate(limit);
        hits
    }
}
