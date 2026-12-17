//! The semantic signal's store: unit-length vectors and an exact (flat) nearest-neighbour scan. A flat scan can never
//! lose recall silently (ADR 0019). Ported: $SRC `features/search/vector.ts`.
//!
//! Numbers follow JS: components are `f32` (a `Float32Array`), every sum and product runs in `f64` and is rounded to
//! `f32` only when stored.

use crate::util::cmp_utf16;
use std::cmp::Ordering;
use std::collections::HashMap;

/// One scored candidate, in the document ordinal the index was fed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VectorHit {
    pub ordinal: u32,
    /// Cosine similarity (a dot product, because every stored vector has unit length).
    pub score: f64,
}

/// Dot product of two equally long vectors (the shorter length when they differ, missing entries count 0).
pub fn dot(a: &[f32], b: &[f32]) -> f64 {
    let mut sum = 0.0;
    for index in 0..a.len() {
        sum +=
            f64::from(a.get(index).copied().unwrap_or(0.0)) * f64::from(b.get(index).copied().unwrap_or(0.0));
    }
    sum
}

/// Scales `vector` to unit length in place; an all-zero vector stays zero (it matches nothing).
pub fn normalize(vector: &mut [f32]) {
    let mut squares = 0.0;
    for value in vector.iter() {
        squares += f64::from(*value) * f64::from(*value);
    }
    let length = squares.sqrt();
    if length == 0.0 {
        return;
    }
    for value in vector.iter_mut() {
        *value = (f64::from(*value) / length) as f32;
    }
}

/// A vector of the wrong dimension was offered to a [`VectorIndex`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DimensionMismatch {
    pub expected: usize,
    pub actual: usize,
}

impl std::fmt::Display for DimensionMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Expected a {}-dimensional vector, got {}.",
            self.expected, self.actual
        )
    }
}

/// Vectors by document ordinal, all of one dimension.
#[derive(Debug)]
pub struct VectorIndex {
    vectors: HashMap<u32, Vec<f32>>,
    dimensions: usize,
}

impl VectorIndex {
    /// An empty index of `dimensions`-long vectors.
    pub fn new(dimensions: usize) -> Self {
        Self {
            vectors: HashMap::new(),
            dimensions,
        }
    }

    /// The vector length this index accepts.
    pub fn dimensions(&self) -> usize {
        self.dimensions
    }

    /// Vectors stored.
    pub fn size(&self) -> usize {
        self.vectors.len()
    }

    /// Whether `ordinal` has a vector.
    pub fn has(&self, ordinal: u32) -> bool {
        self.vectors.contains_key(&ordinal)
    }

    /// Stores `vector` for `ordinal`; a vector of another dimension is refused (it would corrupt every dot product).
    pub fn set(&mut self, ordinal: u32, vector: Vec<f32>) -> Result<(), DimensionMismatch> {
        if vector.len() != self.dimensions {
            return Err(DimensionMismatch {
                expected: self.dimensions,
                actual: vector.len(),
            });
        }
        self.vectors.insert(ordinal, vector);
        Ok(())
    }

    /// The vector stored for `ordinal` (for renumbering the index when it is compacted).
    pub fn get(&self, ordinal: u32) -> Option<&[f32]> {
        self.vectors.get(&ordinal).map(Vec::as_slice)
    }

    /// Forgets the vector of `ordinal`.
    pub fn remove(&mut self, ordinal: u32) {
        self.vectors.remove(&ordinal);
    }

    /// The `limit` stored vectors most similar to `query` whose similarity is at least `min_score`, best first, ties
    /// broken by `tie_break`. `accepts` filters before ranking, like the lexical signal.
    pub fn nearest(
        &self,
        query: &[f32],
        limit: usize,
        min_score: f64,
        accepts: &dyn Fn(u32) -> bool,
        tie_break: &dyn Fn(u32) -> String,
    ) -> Vec<VectorHit> {
        // 1. A query of another dimension (a provider was swapped) cannot be compared with these vectors.
        if query.len() != self.dimensions {
            return Vec::new();
        }
        // 2. Visit in ordinal order so equal scores with equal keys keep a fixed order.
        let mut ordinals: Vec<u32> = self.vectors.keys().copied().collect();
        ordinals.sort_unstable();
        let mut hits = Vec::new();
        for ordinal in ordinals {
            if !accepts(ordinal) {
                continue;
            }
            let Some(vector) = self.vectors.get(&ordinal) else {
                continue;
            };
            let score = dot(query, vector);
            // 3. Below the provider's noise floor, "most similar" would just be the least unrelated.
            if score >= min_score {
                hits.push(VectorHit { ordinal, score });
            }
        }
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
