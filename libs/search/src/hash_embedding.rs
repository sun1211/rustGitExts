//! The built-in, offline embedding provider (ADR 0019). It needs no model download and sends nothing anywhere. Each
//! text becomes a fixed-size vector from three kinds of features, hashed into buckets: its words, the character
//! trigrams of its words (typos, inflections) and the *concepts* of its words from the commit lexicon. Ported: $SRC
//! `features/search/hash-embedding.ts`. This is "semantic-lite", not a neural model.
//!
//! The vector must not depend on the runtime: hashes run over UTF-16 code units (like `charCodeAt`) and the float
//! arithmetic follows JS (`f64` math, `f32` storage).

use crate::concepts::concepts_of;
use crate::limits::SEARCH_DOC_TEXT_MAX_CHARS;
use crate::tokenizer::tokenize;
use crate::util::{js_log, truncate_utf16};
use crate::vector::normalize;
use std::collections::HashMap;

/// Names this model and its feature recipe; bump the suffix whenever `embed_text` changes.
pub const HASH_EMBEDDING_MODEL_ID: &str = "local:hash-concept-v1";
/// Vector size: 256 buckets keeps 20k commits near 20 MB while hash collisions stay faint noise.
pub const HASH_EMBEDDING_DIMENSIONS: usize = 256;

/// Weight of a whole word, of a concept and of one word's trigrams (shared out among them) in the vector.
const WORD_WEIGHT: f64 = 1.0;
const CONCEPT_WEIGHT: f64 = 2.0;
const TRIGRAM_TOTAL_WEIGHT: f64 = 0.6;

/// FNV-1a over UTF-16 code units.
fn hash_units(units: impl Iterator<Item = u16>) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for unit in units {
        hash ^= u32::from(unit);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

/// Adds `weight` to the bucket of the feature hashed from `units`; a second hash bit picks the sign so collisions
/// average out instead of piling up.
fn add_feature(vector: &mut [f32], units: impl Iterator<Item = u16>, weight: f64) {
    let hash = hash_units(units);
    let bucket = (hash as usize) % vector.len();
    let sign = if hash.wrapping_mul(0x9e37_79b1) >> 31 == 0 {
        1.0
    } else {
        -1.0
    };
    // `vector[bucket] = (vector[bucket] ?? 0) + sign * weight`: the sum is a JS number, stored as f32.
    vector[bucket] = (f64::from(vector[bucket]) + sign * weight) as f32;
}

/// A feature name (`w:`, `c:` or `g:` prefix) followed by `text` as UTF-16 units.
fn prefixed<'a>(prefix: &'a str, text: &'a [u16]) -> impl Iterator<Item = u16> + 'a {
    prefix.encode_utf16().chain(text.iter().copied())
}

/// The overlapping 3-unit windows of `^word$` (the markers make word starts and ends distinct features).
fn trigrams_of(word: &[u16]) -> Vec<Vec<u16>> {
    let mut padded: Vec<u16> = vec![u16::from(b'^')];
    padded.extend_from_slice(word);
    padded.push(u16::from(b'$'));
    padded.windows(3).map(<[u16]>::to_vec).collect()
}

/// A hash fragment of a commit id: its trigrams are noise, so it only contributes its whole word.
fn is_hash_fragment(term: &str) -> bool {
    (7..=64).contains(&term.len())
        && term
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// One unit-length vector for `text` (all zeros for text without any word, which then matches nothing).
pub fn embed_text(text: &str) -> Vec<f32> {
    let mut vector = vec![0.0f32; HASH_EMBEDDING_DIMENSIONS];
    // 1. Repeats count less than the first occurrence: sublinear term frequency. First-seen order matters because
    //    the float sums below depend on the order of additions.
    let mut order: Vec<String> = Vec::new();
    let mut counts: HashMap<String, u32> = HashMap::new();
    for term in tokenize(text) {
        match counts.get_mut(&term) {
            Some(count) => *count += 1,
            None => {
                counts.insert(term.clone(), 1);
                order.push(term);
            }
        }
    }
    for term in order {
        let count = counts.get(&term).copied().unwrap_or(1);
        let frequency = 1.0 + js_log(f64::from(count));
        let units: Vec<u16> = term.encode_utf16().collect();
        // 2. The word itself.
        add_feature(&mut vector, prefixed("w:", &units), WORD_WEIGHT * frequency);
        // 3. Its concepts: the semantic part.
        for concept in concepts_of(&term) {
            let concept_units: Vec<u16> = concept.encode_utf16().collect();
            add_feature(
                &mut vector,
                prefixed("c:", &concept_units),
                CONCEPT_WEIGHT * frequency,
            );
        }
        // 4. Its trigrams, sharing a fixed total so a long word does not outweigh a short one.
        if units.len() >= 4 && !is_hash_fragment(&term) {
            let grams = trigrams_of(&units);
            let weight = (TRIGRAM_TOTAL_WEIGHT * frequency) / (grams.len() as f64).sqrt();
            for gram in &grams {
                add_feature(&mut vector, prefixed("g:", gram), weight);
            }
        }
    }
    normalize(&mut vector);
    vector
}

/// The built-in provider: synchronous work, no state.
#[derive(Clone, Copy, Debug, Default)]
pub struct HashingEmbeddingProvider;

impl HashingEmbeddingProvider {
    /// Names the model: a different id makes stored vectors invalid.
    pub const ID: &'static str = HASH_EMBEDDING_MODEL_ID;
    /// Vector length.
    pub const DIMENSIONS: usize = HASH_EMBEDDING_DIMENSIONS;
    /// Longest text (UTF-16 units) one call carries.
    pub const MAX_INPUT_CHARS: usize = SEARCH_DOC_TEXT_MAX_CHARS;
    /// The texts never leave this machine.
    pub const LEAVES_DEVICE: bool = false;
    /// Unrelated texts score near 0 (sparse signed features), while every relevant hit of the labelled corpus scored at
    /// least 0.21. 0.15 only has to cut hash-collision noise.
    pub const MIN_SIMILARITY: f64 = 0.15;

    /// One unit-length vector per text, in the same order; each text is cut to `MAX_INPUT_CHARS` first.
    pub fn embed(&self, texts: &[&str]) -> Vec<Vec<f32>> {
        texts
            .iter()
            .map(|text| embed_text(truncate_utf16(text, Self::MAX_INPUT_CHARS)))
            .collect()
    }
}
