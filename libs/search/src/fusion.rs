//! Weighted reciprocal rank fusion (ADR 0019): `score(d) = sum weight_s / (k + rank_s(d))`, `rank` 1-based. Ranks share
//! one scale by construction, so BM25 (unbounded) and cosine (clustered) need no normalisation. It is a union: a commit
//! one signal found still competes. Ported: $SRC `features/search/fusion.ts`.

use crate::limits::SEARCH_RRF_K;
use crate::util::cmp_utf16;
use gx_git_model::{SearchSignal, SearchSignalDetail};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};

/// One candidate of a retriever: an id and the retriever's raw score (kept only to explain the result).
#[derive(Clone, Debug, PartialEq)]
pub struct RankedCandidate {
    pub id: String,
    pub score: f64,
}

/// One retriever's ranked output.
#[derive(Clone, Debug, PartialEq)]
pub struct FusionInput {
    pub signal: SearchSignal,
    pub weight: f64,
    /// Candidates best first.
    pub ranked: Vec<RankedCandidate>,
}

/// One fused result.
#[derive(Clone, Debug, PartialEq)]
pub struct FusedItem {
    pub id: String,
    pub score: f64,
    pub signals: BTreeMap<SearchSignal, SearchSignalDetail>,
}

/// Fuses the signals into one list, best first. A tie in the fused score goes to the item the earlier-listed signal
/// ranked higher (callers list the most explainable signal first), then to the smaller id, so two runs over the same
/// input are identical and a tie at the cutoff never changes which items appear.
///
/// Why not just the id: rank (1, 2) in two signals and rank (2, 1) fuse to exactly the same score, and with an id
/// tie-break an unrelated commit could beat the one whose rare identifier the keyword signal ranked first.
pub fn fuse_signals(inputs: &[FusionInput], k: f64) -> Vec<FusedItem> {
    // Items in first-seen order (the order a stable sort keeps for full ties).
    let mut order: Vec<String> = Vec::new();
    let mut accumulated: HashMap<String, (f64, BTreeMap<SearchSignal, SearchSignalDetail>)> = HashMap::new();
    for input in inputs {
        for (position, candidate) in input.ranked.iter().enumerate() {
            let rank = position as u32 + 1;
            let contribution = input.weight / (k + f64::from(rank));
            if !accumulated.contains_key(&candidate.id) {
                order.push(candidate.id.clone());
                accumulated.insert(candidate.id.clone(), (0.0, BTreeMap::new()));
            }
            let Some(entry) = accumulated.get_mut(&candidate.id) else {
                continue;
            };
            // 1. The same id twice in one signal must not count twice: its first (best) rank wins.
            if entry.1.contains_key(&input.signal) {
                continue;
            }
            entry.0 += contribution;
            entry.1.insert(
                input.signal,
                SearchSignalDetail {
                    rank,
                    score: candidate.score,
                    contribution,
                },
            );
        }
    }
    let mut items: Vec<FusedItem> = order
        .into_iter()
        .filter_map(|id| {
            accumulated
                .remove(&id)
                .map(|(score, signals)| FusedItem { id, score, signals })
        })
        .collect();
    items.sort_by(|a, b| {
        if b.score != a.score {
            return b.score.partial_cmp(&a.score).unwrap_or(Ordering::Equal);
        }
        // 2. Same fused score: the first signal (in the caller's order) that ranked the two differently decides.
        for input in inputs {
            let rank_a = a.signals.get(&input.signal).map(|d| d.rank);
            let rank_b = b.signals.get(&input.signal).map(|d| d.rank);
            if rank_a != rank_b {
                // A missing rank is +infinity.
                return match (rank_a, rank_b) {
                    (Some(x), Some(y)) => x.cmp(&y),
                    (Some(_), None) => Ordering::Less,
                    _ => Ordering::Greater,
                };
            }
        }
        cmp_utf16(&a.id, &b.id)
    });
    items
}

/// [`fuse_signals`] with the standard constant `SEARCH_RRF_K`.
pub fn fuse_signals_default(inputs: &[FusionInput]) -> Vec<FusedItem> {
    fuse_signals(inputs, SEARCH_RRF_K)
}
