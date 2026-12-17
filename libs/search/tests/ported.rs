// Integration-test file: failing loudly is the intended behaviour, so the product-code lints against
// unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Ports of the `$SRC` `test/features/search/*.test.ts` cases (+ edge cases the plan asks for), one `search_<area>_`
//! prefix per source file. The `relevance` evaluation gate runs on the same pipeline composition `SearchService` uses
//! (the service itself is P3-05).

use chrono::TimeZone;
use gx_git_model::{parse_object_id, GitRevision, SearchNoticeKind, SearchScope, SearchSignal, TextRange};
use gx_search::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn always(_: u32) -> bool {
    true
}
fn by_ordinal(ordinal: u32) -> String {
    format!("{ordinal:04}")
}
fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_string()).collect()
}
fn range(start: u32, end: u32) -> TextRange {
    TextRange { start, end }
}

// ---------------------------------------------------------------------------------------------------- tokenizer

#[test]
fn search_tokenizer_lower_cases_words_and_splits_on_punctuation_and_paths() {
    assert_eq!(
        tokenize("Fix the Crash in src/app/main.ts!"),
        s(&["fix", "the", "crash", "in", "src", "app", "main", "ts"])
    );
}

#[test]
fn search_tokenizer_keeps_a_compound_identifier_and_yields_its_camel_case_parts() {
    assert_eq!(tokenize("retryPolicy"), s(&["retrypolicy", "retry", "policy"]));
}

#[test]
fn search_tokenizer_splits_an_acronym_followed_by_a_word_at_the_last_capital() {
    assert_eq!(tokenize("HTTPServer"), s(&["httpserver", "http", "server"]));
}

#[test]
fn search_tokenizer_keeps_snake_and_kebab_case_compounds_and_their_parts() {
    assert_eq!(tokenize("retry_policy"), s(&["retry_policy", "retry", "policy"]));
    assert_eq!(tokenize("cherry-pick"), s(&["cherry-pick", "cherry", "pick"]));
}

#[test]
fn search_tokenizer_keeps_an_issue_key_whole_and_yields_its_two_halves() {
    assert_eq!(tokenize("GX-1234"), s(&["gx-1234", "gx", "1234"]));
}

#[test]
fn search_tokenizer_keeps_a_hash_fragment_whole_even_with_a_camel_case_looking_boundary() {
    assert_eq!(tokenize("a1B2c3d4"), s(&["a1b2c3d4"]));
    assert!(split_identifier_parts("deadbeef").is_empty());
}

#[test]
fn search_tokenizer_drops_dashes_and_underscores_at_the_edges_of_a_word() {
    assert_eq!(
        tokenize("use --force and _private_"),
        s(&["use", "force", "and", "private"])
    );
}

#[test]
fn search_tokenizer_cuts_cjk_into_characters_and_pairs_and_keeps_latin_runs_whole() {
    let terms = tokenize("検索機能");
    for expected in ["検", "索", "機", "能", "検索", "索機", "機能"] {
        assert!(terms.contains(&expected.to_string()), "{expected}");
    }
    let mixed = tokenize("add検索");
    for expected in ["add", "検", "索", "検索"] {
        assert!(mixed.contains(&expected.to_string()), "{expected}");
    }
}

#[test]
fn search_tokenizer_keeps_accented_letters() {
    assert_eq!(tokenize("Réparer le bogue"), s(&["réparer", "le", "bogue"]));
}

#[test]
fn search_tokenizer_returns_nothing_for_text_without_words() {
    assert!(tokenize("  ... !!! ").is_empty());
    assert!(tokenize("").is_empty());
}

#[test]
fn search_tokenizer_unique_terms_keeps_first_seen_order() {
    assert_eq!(unique_terms("retry retry policy retry"), s(&["retry", "policy"]));
}

#[test]
fn search_tokenizer_count_terms_counts_repeats() {
    let counts = count_terms(&s(&["a", "b", "a"]));
    assert_eq!(
        counts,
        BTreeMap::from([("a".to_string(), 2), ("b".to_string(), 1)])
    );
}

#[test]
fn search_tokenizer_edge_astral_letters_digits_and_lone_marks() {
    // Edge: an astral letter is a letter (it must not split the word); a combining mark alone is a separator.
    assert_eq!(tokenize("𝒳retry"), s(&["𝒳retry"]));
    assert_eq!(tokenize("e\u{301}x"), s(&["e", "x"]));
    // Edge: a digit then a capital marks a boundary (`ABC123Def`), a version like `v2` stays whole.
    assert_eq!(tokenize("v2"), s(&["v2"]));
    assert_eq!(split_identifier_parts("xyz123Def"), s(&["xyz123", "Def"]));
    // Edge: an all-hex word is a hash and stays whole even with a boundary.
    assert!(split_identifier_parts("abc123Def").is_empty());
}

#[test]
fn search_tokenizer_version_is_named() {
    assert_eq!(TOKENIZER_VERSION, 1);
}

// -------------------------------------------------------------------------------------------------- stop words

#[test]
fn search_stop_words_recognise_function_words_regardless_of_case() {
    assert!(is_stop_word("the"));
    assert!(is_stop_word("After"));
    assert!(!is_stop_word("retry"));
}

#[test]
fn search_stop_words_drop_function_words_from_a_query() {
    assert_eq!(
        remove_stop_words(&s(&["reconnect", "after", "timeout"])),
        s(&["reconnect", "timeout"])
    );
}

#[test]
fn search_stop_words_keep_the_query_as_typed_when_only_function_words() {
    assert_eq!(
        remove_stop_words(&s(&["to", "be", "or", "not"])),
        s(&["to", "be", "or", "not"])
    );
}

#[test]
fn search_stop_words_return_an_empty_list_for_an_empty_query() {
    assert!(remove_stop_words(&[]).is_empty());
}

// ------------------------------------------------------------------------------------------------------- bm25

fn freq(terms: &[&str]) -> BTreeMap<String, f64> {
    let mut map = BTreeMap::new();
    for term in terms {
        *map.entry((*term).to_string()).or_insert(0.0) += 1.0;
    }
    map
}

fn build(docs: &[&[&str]]) -> Bm25Index {
    let mut index = Bm25Index::new();
    for (ordinal, terms) in docs.iter().enumerate() {
        index.add(ordinal as u32, &freq(terms));
    }
    index
}

fn term(text: &str, weight: f64) -> WeightedTerm {
    WeightedTerm {
        term: text.to_string(),
        weight,
    }
}

fn ordinals(hits: &[Bm25Hit]) -> Vec<u32> {
    hits.iter().map(|hit| hit.ordinal).collect()
}

#[test]
fn search_bm25_ors_the_query_terms() {
    let index = build(&[&["retry", "logic"], &["retry"], &["unrelated"]]);
    let hits = index.search(
        &[term("retry", 1.0), term("logic", 1.0)],
        10,
        &always,
        &by_ordinal,
    );
    assert_eq!(ordinals(&hits), [0, 1]);
}

#[test]
fn search_bm25_ranks_the_document_matching_more_and_rarer_terms_first() {
    let index = build(&[&["common", "rare"], &["common"], &["common"], &["common"]]);
    let hits = index.search(
        &[term("common", 1.0), term("rare", 1.0)],
        10,
        &always,
        &by_ordinal,
    );
    assert_eq!(hits[0].ordinal, 0);
}

#[test]
fn search_bm25_saturates_a_repeated_term() {
    let index = build(&[
        &["a"],
        &["a", "a"],
        &["a", "a", "a", "a", "a", "a", "a", "a"],
        &["b"],
    ]);
    let hits = index.search(&[term("a", 1.0)], 10, &always, &by_ordinal);
    let score = |ordinal: u32| {
        hits.iter()
            .find(|h| h.ordinal == ordinal)
            .map_or(0.0, |h| h.score)
    };
    assert!(score(1) > score(0));
    assert!(score(2) < score(0) * 8.0);
}

#[test]
fn search_bm25_prefers_the_shorter_document_for_the_same_term_count() {
    let index = build(&[
        &["x", "filler", "filler", "filler", "filler", "filler"],
        &["x"],
        &["y"],
    ]);
    let hits = index.search(&[term("x", 1.0)], 10, &always, &by_ordinal);
    assert_eq!(ordinals(&hits), [1, 0]);
}

#[test]
fn search_bm25_scales_a_terms_contribution_by_its_weight() {
    let index = build(&[&["alpha"], &["beta"], &["other"]]);
    let hits = index.search(&[term("alpha", 0.4), term("beta", 1.0)], 10, &always, &by_ordinal);
    assert_eq!(ordinals(&hits), [1, 0]);
}

#[test]
fn search_bm25_applies_the_acceptor_before_ranking() {
    let index = build(&[&["a"], &["a"], &["a"], &["a"]]);
    let hits = index.search(&[term("a", 1.0)], 2, &|ordinal| ordinal >= 2, &by_ordinal);
    assert_eq!(ordinals(&hits), [2, 3]);
}

#[test]
fn search_bm25_breaks_score_ties_with_the_callers_key() {
    let index = build(&[&["a"], &["a"], &["a"]]);
    let hits = index.search(&[term("a", 1.0)], 10, &always, &|ordinal| {
        (9 - ordinal).to_string()
    });
    assert_eq!(ordinals(&hits), [2, 1, 0]);
}

#[test]
fn search_bm25_stops_at_the_limit() {
    let index = build(&[&["a"], &["a"], &["a"]]);
    assert_eq!(index.search(&[term("a", 1.0)], 2, &always, &by_ordinal).len(), 2);
}

#[test]
fn search_bm25_returns_nothing_for_an_empty_index_empty_query_or_unknown_term() {
    assert!(Bm25Index::new()
        .search(&[term("a", 1.0)], 5, &always, &by_ordinal)
        .is_empty());
    assert!(build(&[&["a"]]).search(&[], 5, &always, &by_ordinal).is_empty());
    assert!(build(&[&["a"]])
        .search(&[term("zzz", 1.0)], 5, &always, &by_ordinal)
        .is_empty());
}

#[test]
fn search_bm25_forgets_a_removed_document_including_its_words() {
    let mut index = build(&[&["only"], &["other"]]);
    index.remove(0);
    assert_eq!(index.size(), 1);
    assert_eq!(index.document_frequency("only"), 0);
    assert!(index
        .search(&[term("only", 1.0)], 5, &always, &by_ordinal)
        .is_empty());
    assert!(index.expand_prefix("onl").is_empty());
}

#[test]
fn search_bm25_replaces_a_document_added_again_under_the_same_ordinal() {
    let mut index = build(&[&["old"]]);
    index.add(0, &freq(&["new"]));
    assert_eq!(index.document_frequency("old"), 0);
    assert_eq!(index.document_frequency("new"), 1);
    assert_eq!(index.size(), 1);
}

#[test]
fn search_bm25_removing_an_unknown_ordinal_is_harmless() {
    let mut index = build(&[&["a"]]);
    index.remove(42);
    assert_eq!(index.size(), 1);
}

#[test]
fn search_bm25_expands_a_prefix_most_common_first() {
    let index = build(&[&["retry"], &["retry"], &["retries"], &["retrying"], &["return"]]);
    assert_eq!(index.expand_prefix("retr"), s(&["retry", "retries", "retrying"]));
}

#[test]
fn search_bm25_does_not_expand_a_prefix_that_is_too_short() {
    let index = build(&[&["retry"], &["theme"], &["them"]]);
    assert!(index.expand_prefix("re").is_empty());
    assert!(index.expand_prefix("the").is_empty());
    assert_eq!(index.expand_prefix("retr"), s(&["retry"]));
}

#[test]
fn search_bm25_does_not_include_the_prefix_itself_and_caps_the_expansion() {
    assert!(build(&[&["retry"]]).expand_prefix("retry").is_empty());
    let words: Vec<String> = (0..SEARCH_PREFIX_EXPANSION_LIMIT + 20)
        .map(|i| format!("prefix{i}"))
        .collect();
    let mut index = Bm25Index::new();
    for (ordinal, word) in words.iter().enumerate() {
        index.add(ordinal as u32, &BTreeMap::from([(word.clone(), 1.0)]));
    }
    assert_eq!(index.expand_prefix("prefix").len(), SEARCH_PREFIX_EXPANSION_LIMIT);
}

#[test]
fn search_bm25_edge_weighted_integer_frequencies_and_astral_prefix_order() {
    // Edge: frequencies may be integers (the tokenizer's counts) and weighted (field boosts).
    let mut index = Bm25Index::new();
    index.add(0, &BTreeMap::from([("retry".to_string(), 3u32)]));
    assert_eq!(index.document_frequency("retry"), 1);
    // Edge: equal-frequency expansions sort by UTF-16 order (U+FFEE sorts after an astral letter in JS).
    let mut index = Bm25Index::new();
    index.add(
        0,
        &BTreeMap::from([("abcd\u{ffee}".to_string(), 1.0), ("abcd😀".to_string(), 1.0)]),
    );
    assert_eq!(index.expand_prefix("abcd"), s(&["abcd😀", "abcd\u{ffee}"]));
}

// --------------------------------------------------------------------------------------------------- vector

#[test]
fn search_vector_normalize_scales_a_vector_to_unit_length() {
    let mut vector = [3.0f32, 4.0];
    normalize(&mut vector);
    assert!((dot(&vector, &vector) - 1.0).abs() < 1e-6);
}

#[test]
fn search_vector_normalize_leaves_an_all_zero_vector_zero() {
    let mut vector = [0.0f32; 3];
    normalize(&mut vector);
    assert_eq!(vector, [0.0, 0.0, 0.0]);
}

fn unit(values: &[f32]) -> Vec<f32> {
    let mut vector = values.to_vec();
    normalize(&mut vector);
    vector
}

fn vector_index() -> VectorIndex {
    let mut vectors = VectorIndex::new(2);
    vectors.set(0, unit(&[1.0, 0.0])).unwrap();
    vectors.set(1, unit(&[1.0, 1.0])).unwrap();
    vectors.set(2, unit(&[0.0, 1.0])).unwrap();
    vectors
}

#[test]
fn search_vector_returns_the_most_similar_vectors_first() {
    let hits = vector_index().nearest(&unit(&[1.0, 0.0]), 10, 0.0, &always, &by_ordinal);
    assert_eq!(hits.iter().map(|h| h.ordinal).collect::<Vec<_>>(), [0, 1, 2]);
    assert!((hits[0].score - 1.0).abs() < 1e-6);
}

#[test]
fn search_vector_drops_candidates_under_the_similarity_floor() {
    let hits = vector_index().nearest(&unit(&[1.0, 0.0]), 10, 0.5, &always, &by_ordinal);
    assert_eq!(hits.iter().map(|h| h.ordinal).collect::<Vec<_>>(), [0, 1]);
}

#[test]
fn search_vector_applies_the_acceptor_before_ranking() {
    let hits = vector_index().nearest(&unit(&[1.0, 0.0]), 1, 0.0, &|ordinal| ordinal != 0, &by_ordinal);
    assert_eq!(hits.iter().map(|h| h.ordinal).collect::<Vec<_>>(), [1]);
}

#[test]
fn search_vector_breaks_equal_scores_by_the_callers_key() {
    let mut vectors = VectorIndex::new(1);
    vectors.set(0, vec![1.0]).unwrap();
    vectors.set(1, vec![1.0]).unwrap();
    let hits = vectors.nearest(&[1.0], 10, 0.0, &always, &|ordinal| (9 - ordinal).to_string());
    assert_eq!(hits.iter().map(|h| h.ordinal).collect::<Vec<_>>(), [1, 0]);
}

#[test]
fn search_vector_refuses_a_vector_of_the_wrong_dimension() {
    let error = VectorIndex::new(2).set(0, vec![0.0; 3]).unwrap_err();
    assert_eq!((error.expected, error.actual), (2, 3));
    assert_eq!(error.to_string(), "Expected a 2-dimensional vector, got 3.");
}

#[test]
fn search_vector_returns_nothing_for_a_query_of_the_wrong_dimension() {
    assert!(vector_index()
        .nearest(&[0.0; 5], 10, 0.0, &always, &by_ordinal)
        .is_empty());
}

#[test]
fn search_vector_forgets_removed_vectors() {
    let mut vectors = vector_index();
    vectors.remove(0);
    assert!(!vectors.has(0));
    assert_eq!(vectors.size(), 2);
    assert!(vectors.get(1).is_some() && vectors.get(0).is_none());
    assert_eq!(vectors.dimensions(), 2);
}

// ---------------------------------------------------------------------------------------------------- fusion

fn ranked(ids: &[&str]) -> Vec<RankedCandidate> {
    ids.iter()
        .enumerate()
        .map(|(index, id)| RankedCandidate {
            id: (*id).to_string(),
            score: 10.0 - index as f64,
        })
        .collect()
}

fn input(signal: SearchSignal, weight: f64, ids: &[&str]) -> FusionInput {
    FusionInput {
        signal,
        weight,
        ranked: ranked(ids),
    }
}

fn ids(items: &[FusedItem]) -> Vec<&str> {
    items.iter().map(|item| item.id.as_str()).collect()
}

#[test]
fn search_fusion_is_a_union() {
    let fused = fuse_signals_default(&[
        input(SearchSignal::Lexical, 1.0, &["a", "b"]),
        input(SearchSignal::Semantic, 1.0, &["c"]),
    ]);
    let mut got = ids(&fused);
    got.sort_unstable();
    assert_eq!(got, ["a", "b", "c"]);
}

#[test]
fn search_fusion_puts_a_commit_ranked_second_on_both_above_one_first_on_a_single_list() {
    let fused = fuse_signals_default(&[
        input(SearchSignal::Lexical, 1.0, &["x", "both"]),
        input(SearchSignal::Semantic, 1.0, &["y", "both"]),
    ]);
    assert_eq!(fused[0].id, "both");
}

#[test]
fn search_fusion_scores_each_signal_as_weight_over_k_plus_rank() {
    let fused = fuse_signals(&[input(SearchSignal::Lexical, 2.0, &["a"])], 60.0);
    assert!((fused[0].score - 2.0 / 61.0).abs() < 1e-12);
    let detail = fused[0].signals[&SearchSignal::Lexical];
    assert_eq!(
        (detail.rank, detail.score, detail.contribution),
        (1, 10.0, 2.0 / 61.0)
    );
}

#[test]
fn search_fusion_lets_a_heavier_signal_outrank_a_lighter_one_at_the_same_rank() {
    let fused = fuse_signals_default(&[
        input(SearchSignal::Exact, 4.0, &["typed"]),
        input(SearchSignal::Lexical, 1.0, &["keyword"]),
    ]);
    assert_eq!(ids(&fused), ["typed", "keyword"]);
}

#[test]
fn search_fusion_gives_an_exact_tie_to_the_item_the_first_listed_signal_ranked_higher() {
    let inputs = vec![
        input(SearchSignal::Lexical, 1.0, &["keyword-first", "meaning-first"]),
        input(SearchSignal::Semantic, 1.0, &["meaning-first", "keyword-first"]),
    ];
    let fused = fuse_signals_default(&inputs);
    assert_eq!(fused[0].score, fused[1].score);
    assert_eq!(fused[0].id, "keyword-first");
    let swapped: Vec<FusionInput> = inputs.into_iter().rev().collect();
    assert_eq!(fuse_signals_default(&swapped)[0].id, "meaning-first");
}

#[test]
fn search_fusion_only_uses_the_signal_order_to_break_ties_never_to_override_a_higher_score() {
    let fused = fuse_signals_default(&[
        input(SearchSignal::Lexical, 1.0, &["a", "b"]),
        input(SearchSignal::Semantic, 1.0, &["b", "c", "a"]),
    ]);
    assert_eq!(ids(&fused), ["b", "a", "c"]);
}

#[test]
fn search_fusion_is_the_same_on_every_run() {
    let inputs = vec![
        input(SearchSignal::Lexical, 1.0, &["x", "y", "z"]),
        input(SearchSignal::Semantic, 1.0, &["z", "y", "x"]),
    ];
    assert_eq!(fuse_signals_default(&inputs), fuse_signals_default(&inputs));
}

#[test]
fn search_fusion_does_not_count_an_id_twice_within_one_signal() {
    let fused = fuse_signals_default(&[input(SearchSignal::Lexical, 1.0, &["a", "a"])]);
    assert!((fused[0].score - 1.0 / 61.0).abs() < 1e-12);
    assert_eq!(fused[0].signals[&SearchSignal::Lexical].rank, 1);
}

#[test]
fn search_fusion_records_every_signal_that_found_a_commit() {
    let fused = fuse_signals_default(&[
        input(SearchSignal::Lexical, 1.0, &["a"]),
        input(SearchSignal::Semantic, 1.0, &["a"]),
    ]);
    assert_eq!(
        fused[0].signals.keys().copied().collect::<Vec<_>>(),
        [SearchSignal::Lexical, SearchSignal::Semantic]
    );
}

#[test]
fn search_fusion_returns_nothing_when_no_signal_found_anything() {
    assert!(fuse_signals_default(&[]).is_empty());
    // Edge: a signal with an empty list adds nothing either.
    assert!(fuse_signals_default(&[input(SearchSignal::Lexical, 1.0, &[])]).is_empty());
}

// ------------------------------------------------------------------------------------------- hash embedding

fn similarity(a: &str, b: &str) -> f64 {
    dot(&embed_text(a), &embed_text(b))
}

#[test]
fn search_hash_embedding_is_deterministic() {
    assert_eq!(embed_text("fix the crash"), embed_text("fix the crash"));
}

#[test]
fn search_hash_embedding_returns_a_unit_vector_of_the_declared_size() {
    let vector = embed_text("add retry logic");
    assert_eq!(vector.len(), HASH_EMBEDDING_DIMENSIONS);
    assert!((dot(&vector, &vector) - 1.0).abs() < 1e-5);
}

#[test]
fn search_hash_embedding_returns_a_zero_vector_for_text_without_words() {
    assert!(embed_text("!!!").iter().all(|value| *value == 0.0));
}

#[test]
fn search_hash_embedding_scores_identical_text_as_one() {
    assert!((similarity("fix the crash", "fix the crash") - 1.0).abs() < 1e-5);
}

#[test]
fn search_hash_embedding_relates_words_of_the_same_concept_that_share_no_letters() {
    assert!(similarity("undo", "revert") > 0.5);
    assert!(similarity("security vulnerability", "sanitize messages against xss") > 0.2);
}

#[test]
fn search_hash_embedding_relates_inflections_of_one_word() {
    assert!(similarity("retries", "retry") > 0.3);
    assert!(similarity("fixing", "fixed") > 0.5);
}

#[test]
fn search_hash_embedding_keeps_unrelated_texts_far_apart() {
    assert!(
        similarity(
            "add french translation",
            "avoid a race between status refresh and commit"
        ) < 0.2
    );
}

#[test]
fn search_hash_embedding_is_case_insensitive() {
    assert!((similarity("RETRY", "retry") - 1.0).abs() < 1e-5);
}

#[test]
fn search_hash_embedding_does_not_let_a_hash_fragment_contribute_trigram_noise() {
    assert!(
        similarity(
            "1f2e3d4c5b6a79881f2e3d4c5b6a79881f2e3d4c",
            "9a8b7c6d5e4f30219a8b7c6d5e4f30219a8b7c6d"
        ) < 0.2
    );
}

#[test]
fn search_hash_embedding_concepts_of_finds_a_word_directly_and_through_inflections() {
    for (word, concept) in [
        ("fix", "fix"),
        ("fixes", "fix"),
        ("fixed", "fix"),
        ("fixing", "fix"),
        ("retried", "resilience"),
        ("removing", "remove"),
    ] {
        assert!(concepts_of(word).contains(&concept), "{word}");
    }
}

#[test]
fn search_hash_embedding_concepts_of_returns_nothing_outside_the_lexicon() {
    assert!(concepts_of("zebra").is_empty());
}

#[test]
fn search_hash_embedding_provider_declares_an_offline_model_with_a_noise_floor() {
    assert_eq!(HashingEmbeddingProvider::ID, HASH_EMBEDDING_MODEL_ID);
    const { assert!(!HashingEmbeddingProvider::LEAVES_DEVICE) };
    const { assert!(HashingEmbeddingProvider::MIN_SIMILARITY > 0.0) };
}

#[test]
fn search_hash_embedding_provider_cuts_a_text_longer_than_the_input_limit() {
    let provider = HashingEmbeddingProvider;
    let long = format!(
        "retry {} zebra",
        "x ".repeat(HashingEmbeddingProvider::MAX_INPUT_CHARS)
    );
    let cut: String = long
        .chars()
        .take(HashingEmbeddingProvider::MAX_INPUT_CHARS)
        .collect();
    assert_eq!(provider.embed(&[long.as_str()]), provider.embed(&[cut.as_str()]));
}

// The `EmbeddingProvider` contract suite (the abort case of the TS suite has no counterpart: `embed` is synchronous and
// cancellation belongs to the caller's CancelToken in P3-05).
#[test]
fn search_hash_embedding_contract_one_vector_per_text_in_order_of_the_declared_size() {
    let vectors = HashingEmbeddingProvider.embed(&["fix the crash", "add retry logic", "docs: typo"]);
    assert_eq!(vectors.len(), 3);
    assert!(vectors
        .iter()
        .all(|v| v.len() == HashingEmbeddingProvider::DIMENSIONS));
    assert_eq!(vectors[1], embed_text("add retry logic"));
}

#[test]
fn search_hash_embedding_contract_unit_length_deterministic_empty_and_metadata() {
    let provider = HashingEmbeddingProvider;
    let [vector] = <[Vec<f32>; 1]>::try_from(provider.embed(&["add retry logic"])).unwrap();
    assert!((dot(&vector, &vector) - 1.0).abs() < 1e-4);
    assert_eq!(provider.embed(&["retry logic"]), provider.embed(&["retry logic"]));
    assert!(provider.embed(&[]).is_empty());
    assert!(!HashingEmbeddingProvider::ID.is_empty() && HashingEmbeddingProvider::MAX_INPUT_CHARS > 0);
    assert!((-1.0..=1.0).contains(&HashingEmbeddingProvider::MIN_SIMILARITY));
}

#[test]
fn search_hash_embedding_edge_a_text_cut_inside_a_surrogate_pair_drops_the_half() {
    // Edge: 3,999 units of `a` then an astral char: the cut at 4,000 splits the pair, so the char is dropped.
    let text = format!("{}😀", "a".repeat(3_999));
    assert_eq!(
        HashingEmbeddingProvider.embed(&[text.as_str()]),
        HashingEmbeddingProvider.embed(&["a".repeat(3_999).as_str()])
    );
    assert_eq!(concept_count(), 28);
}

// ---------------------------------------------------------------------------------------------- literal match

const LOOSE: LiteralOptions = LiteralOptions {
    match_case: false,
    whole_word: false,
};
const EXACT_CASE: LiteralOptions = LiteralOptions {
    match_case: true,
    whole_word: false,
};
const WORD: LiteralOptions = LiteralOptions {
    match_case: false,
    whole_word: true,
};
const WORD_AND_CASE: LiteralOptions = LiteralOptions {
    match_case: true,
    whole_word: true,
};

#[test]
fn search_literal_finds_every_occurrence_ignoring_case_by_default() {
    assert_eq!(
        find_literal_ranges("Retry, retry, RETRY", "retry", LOOSE),
        [range(0, 5), range(7, 12), range(14, 19)]
    );
}

#[test]
fn search_literal_with_match_case_only_finds_the_exact_spelling() {
    assert_eq!(
        find_literal_ranges("Retry retry", "retry", EXACT_CASE),
        [range(6, 11)]
    );
    assert!(!contains_literal("Retry", "retry", EXACT_CASE));
}

#[test]
fn search_literal_matches_inside_longer_words_unless_whole_word_is_on() {
    assert!(contains_literal("retrying", "retry", LOOSE));
    assert!(!contains_literal("retrying", "retry", WORD));
}

#[test]
fn search_literal_whole_word_accepts_punctuation_and_string_ends_as_boundaries() {
    assert_eq!(find_literal_ranges("(retry) now", "retry", WORD), [range(1, 6)]);
    assert_eq!(find_literal_ranges("retry", "retry", WORD), [range(0, 5)]);
}

#[test]
fn search_literal_whole_word_treats_underscore_digits_and_letters_as_part_of_a_word() {
    for text in ["retry_policy", "retry2", "retryX", "xretry"] {
        assert!(!contains_literal(text, "retry", WORD), "{text}");
    }
}

#[test]
fn search_literal_combines_whole_word_and_match_case() {
    assert!(!contains_literal("Fix the Retry", "retry", WORD_AND_CASE));
    assert!(contains_literal("Fix the retry", "retry", WORD_AND_CASE));
}

#[test]
fn search_literal_finds_overlapping_occurrences() {
    assert_eq!(find_literal_ranges("aaa", "aa", LOOSE).len(), 2);
}

#[test]
fn search_literal_never_matches_an_empty_needle() {
    assert!(find_literal_ranges("abc", "", LOOSE).is_empty());
    assert!(!contains_literal("abc", "", LOOSE));
}

#[test]
fn search_literal_keeps_offsets_right_when_case_folding_changes_the_text_length() {
    // "İ".toLowerCase() is two code units; the ranges must still index the original text.
    let ranges = find_literal_ranges("İstanbul retry", "retry", LOOSE);
    assert_eq!(ranges, [range(9, 14)]);
    let units: Vec<u16> = "İstanbul retry".encode_utf16().collect();
    assert_eq!(String::from_utf16(&units[9..14]).unwrap(), "retry");
}

#[test]
fn search_literal_treats_regex_metacharacters_in_the_needle_literally() {
    assert!(contains_literal("a.*b", ".*", LOOSE));
    assert!(!contains_literal("abc", ".*", LOOSE));
    assert!(contains_literal("(a+)+$", "(a+)+$", LOOSE));
}

#[test]
fn search_literal_finishes_quickly_on_a_pathological_regex_looking_needle() {
    let started = std::time::Instant::now();
    contains_literal(
        &"a".repeat(100_000),
        &format!("{}$", "(a+)+".repeat(10)),
        WORD_AND_CASE,
    );
    assert!(started.elapsed().as_millis() < 1000);
}

#[test]
fn search_literal_needles_of_returns_the_word_and_the_identifier_parts_in_the_typed_case() {
    assert_eq!(needles_of("retryPolicy"), s(&["retryPolicy", "retry", "Policy"]));
    assert_eq!(needles_of("plain"), s(&["plain"]));
}

#[test]
fn search_literal_needles_of_skips_single_letter_parts() {
    assert_eq!(needles_of("a_policy"), s(&["a_policy", "policy"]));
}

#[test]
fn search_literal_merges_touching_and_overlapping_ranges() {
    assert_eq!(
        merge_ranges(&[range(5, 8), range(0, 3), range(2, 4), range(4, 5)]),
        [range(0, 8)]
    );
}

#[test]
fn search_literal_highlight_ranges_union_every_needles_matches() {
    assert_eq!(
        highlight_ranges("retry the retryPolicy", &s(&["retry", "Policy"]), LOOSE),
        [range(0, 5), range(10, 21)]
    );
}

#[test]
fn search_literal_cut_snippet_keeps_a_short_line_whole_with_its_ranges() {
    let cut = cut_snippet("retry here", &[range(0, 5)]);
    assert_eq!((cut.text.as_str(), cut.ranges), ("retry here", vec![range(0, 5)]));
}

#[test]
fn search_literal_cut_snippet_cuts_a_long_line_around_the_first_match_with_ellipses() {
    let line = format!("{}retry{}", "x".repeat(300), "y".repeat(300));
    let cut = cut_snippet(&line, &[range(300, 305)]);
    assert!(cut.text.chars().count() <= SEARCH_SNIPPET_MAX_CHARS + 2);
    assert!(cut.text.starts_with('…') && cut.text.ends_with('…'));
    let units: Vec<u16> = cut.text.encode_utf16().collect();
    let (start, end) = (cut.ranges[0].start as usize, cut.ranges[0].end as usize);
    assert_eq!(String::from_utf16(&units[start..end]).unwrap(), "retry");
}

#[test]
fn search_literal_cut_snippet_has_no_leading_ellipsis_when_the_match_is_near_the_start() {
    let line = format!("retry{}", "y".repeat(400));
    let cut = cut_snippet(&line, &[range(0, 5)]);
    assert!(!cut.text.starts_with('…') && cut.text.ends_with('…'));
    assert_eq!(cut.ranges, [range(0, 5)]);
}

#[test]
fn search_literal_edge_astral_letters_count_as_word_characters_and_cuts_never_split_a_pair() {
    // Edge (deviation from `$SRC`, which misses an astral letter BEFORE the needle): an astral letter touching the
    // needle makes it part of a longer word, on either side.
    assert!(!contains_literal("retry𝒳", "retry", WORD));
    assert!(!contains_literal("𝒳retry", "retry", WORD));
    assert!(contains_literal("😀retry😀", "retry", WORD));
    // Edge: a window edge that would split a surrogate pair moves inward (the text stays valid).
    let line = format!("{}{}", "a".repeat(159), "😀".repeat(5));
    let cut = cut_snippet(&line, &[]);
    assert_eq!(cut.text, "a".repeat(159));
}

// ---------------------------------------------------------------------------------------------- query parser

fn parse(raw: &str) -> ParsedQuery {
    parse_search_query(raw)
}

fn notice(kind: SearchNoticeKind, detail: Option<&str>) -> gx_git_model::SearchNotice {
    gx_git_model::SearchNotice {
        kind,
        detail: detail.map(str::to_string),
    }
}

#[test]
fn search_query_parser_splits_plain_text_into_words() {
    let parsed = parse("retry  logic");
    assert_eq!(parsed.words, s(&["retry", "logic"]));
    assert!(parsed.phrases.is_empty() && !parsed.has_no_text && !parsed.has_filters);
}

#[test]
fn search_query_parser_keeps_the_letter_case_of_words_as_typed() {
    assert_eq!(parse("FixCrash").words, s(&["FixCrash"]));
}

#[test]
fn search_query_parser_reads_a_quoted_run_as_one_phrase() {
    let parsed = parse("\"exponential backoff\" retry");
    assert_eq!(parsed.phrases, s(&["exponential backoff"]));
    assert_eq!(parsed.words, s(&["retry"]));
}

#[test]
fn search_query_parser_treats_an_unterminated_quote_as_a_phrase_up_to_the_end() {
    assert_eq!(parse("retry \"half open").phrases, s(&["half open"]));
}

#[test]
fn search_query_parser_reads_dash_word_and_dash_phrase_as_exclusions() {
    let parsed = parse("retry -wip -\"do not merge\"");
    assert_eq!(parsed.words, s(&["retry"]));
    assert_eq!(parsed.exclusions, s(&["wip", "do not merge"]));
}

#[test]
fn search_query_parser_does_not_treat_a_hyphen_inside_a_word_or_a_lone_dash_as_an_exclusion() {
    assert_eq!(parse("re-add").words, s(&["re-add"]));
    assert_eq!(parse("a - b").words, s(&["a", "-", "b"]));
}

#[test]
fn search_query_parser_reads_author_committer_and_path_operators_quoted_values_included() {
    let parsed = parse("author:ana committer:\"Bo Li\" path:src/net");
    assert_eq!(parsed.filters.authors, s(&["ana"]));
    assert_eq!(parsed.filters.committers, s(&["Bo Li"]));
    assert_eq!(parsed.filters.paths, s(&["src/net"]));
    assert!(parsed.has_filters && parsed.has_no_text);
}

#[test]
fn search_query_parser_treats_unknown_or_space_separated_key_text_as_ordinary_words() {
    assert_eq!(parse("fix: crash").words, s(&["fix:", "crash"]));
    assert_eq!(parse("feat:parser").words, s(&["feat:parser"]));
}

fn local_midnight(year: i32, month: u32, day: u32) -> i64 {
    chrono::Local
        .with_ymd_and_hms(year, month, day, 0, 0, 0)
        .earliest()
        .unwrap()
        .timestamp()
}

#[test]
fn search_query_parser_reads_since_after_until_before_as_inclusive_local_days() {
    let parsed = parse("since:2026-01-10 until:2026-01-12");
    let start = local_midnight(2026, 1, 10);
    let end = local_midnight(2026, 1, 12) + 86_399;
    assert_eq!(parsed.filters.since_unix, Some(start));
    assert_eq!(parsed.filters.until_unix, Some(end));
    assert_eq!(parse("after:2026-01-10").filters.since_unix, Some(start));
    assert_eq!(parse("before:2026-01-12").filters.until_unix, Some(end));
}

#[test]
fn search_query_parser_drops_an_invalid_or_impossible_date_with_a_notice() {
    let parsed = parse("retry since:yesterday until:2026-02-31");
    assert!(parsed.filters.since_unix.is_none() && parsed.filters.until_unix.is_none());
    assert_eq!(
        parsed.notices,
        [
            notice(SearchNoticeKind::InvalidDate, Some("since:yesterday")),
            notice(SearchNoticeKind::InvalidDate, Some("until:2026-02-31"))
        ]
    );
}

#[test]
fn search_query_parser_drops_a_path_that_leaves_the_repository_with_a_notice() {
    for bad in ["../secret", "/etc/passwd", "C:\\Windows", "a/../../b"] {
        let parsed = parse(&format!("retry path:{bad}"));
        assert!(parsed.filters.paths.is_empty(), "{bad}");
        assert_eq!(
            parsed.notices,
            [notice(SearchNoticeKind::InvalidPath, Some(bad))],
            "{bad}"
        );
    }
}

#[test]
fn search_query_parser_notes_a_query_of_only_exclusions() {
    let parsed = parse("-wip -fixup");
    assert!(parsed.has_no_text && !parsed.has_filters);
    assert_eq!(parsed.notices, [notice(SearchNoticeKind::ExclusionsOnly, None)]);
}

#[test]
fn search_query_parser_does_not_warn_about_exclusions_when_an_operator_gives_the_query_something_to_do() {
    assert!(parse("author:ana -wip").notices.is_empty());
}

#[test]
fn search_query_parser_cuts_an_over_long_query_and_says_so() {
    let parsed = parse(&"a".repeat(SEARCH_MAX_QUERY_LENGTH + 50));
    assert_eq!(parsed.words[0].len(), SEARCH_MAX_QUERY_LENGTH);
    assert_eq!(parsed.notices, [notice(SearchNoticeKind::QueryTruncated, None)]);
}

#[test]
fn search_query_parser_keeps_the_first_words_beyond_the_limit_and_says_so() {
    let text: Vec<String> = (0..SEARCH_MAX_QUERY_TERMS + 5).map(|i| format!("w{i}")).collect();
    let parsed = parse(&text.join(" "));
    assert_eq!(parsed.words.len(), SEARCH_MAX_QUERY_TERMS);
    assert_eq!(parsed.words[0], "w0");
    assert_eq!(parsed.notices, [notice(SearchNoticeKind::TermsDropped, None)]);
}

#[test]
fn search_query_parser_returns_an_empty_parse_for_blank_text() {
    let parsed = parse("   ");
    assert!(parsed.has_no_text && !parsed.has_filters && parsed.notices.is_empty());
}

#[test]
fn search_query_parser_edge_dst_gap_dates_and_unicode_whitespace() {
    // Edge: years below 100 and calendar impossibilities are rejected by the day resolver, not guessed.
    assert!(local_day_start(99, 1, 1).is_none());
    assert!(local_day_start(2026, 2, 30).is_none());
    assert!(local_day_start(2024, 2, 29).is_some());
    // Edge: a NBSP separates chunks like a space (JS `\s`), U+0085 does not.
    assert_eq!(parse("a\u{a0}b").words, s(&["a", "b"]));
    assert_eq!(parse("a\u{85}b").words, s(&["a\u{85}b"]));
}

// ---------------------------------------------------------------------------------------------------- request

#[test]
fn search_request_keeps_a_well_formed_request_as_it_is() {
    let request = normalize_search_request(
        &json!({"query": "retry", "scope": "all-branches", "matchCase": true, "wholeWord": true, "semantic": true, "limit": 10}),
    );
    assert_eq!(request.query, "retry");
    assert_eq!(request.scope, SearchScope::AllBranches);
    assert!(request.match_case && request.whole_word && request.semantic);
    assert_eq!(request.limit, Some(10));
}

#[test]
fn search_request_falls_back_to_safe_defaults_for_anything_that_is_not_an_object() {
    for input in [Value::Null, json!(42), json!("retry"), json!([]), json!(true)] {
        let request = normalize_search_request(&input);
        assert_eq!(request.query, "");
        assert_eq!(request.scope, SearchScope::CurrentBranch);
        assert!(!request.match_case && !request.whole_word && !request.semantic);
        assert_eq!(request.limit, Some(SEARCH_DEFAULT_RESULTS));
    }
}

#[test]
fn search_request_coerces_every_field_a_flag_is_on_only_when_exactly_true() {
    let request = normalize_search_request(
        &json!({"query": 123, "scope": "everywhere", "matchCase": "yes", "wholeWord": 1, "semantic": "true"}),
    );
    assert_eq!(request.query, "");
    assert_eq!(request.scope, SearchScope::CurrentBranch);
    assert!(!request.match_case && !request.whole_word && !request.semantic);
}

#[test]
fn search_request_bounds_the_limit_and_ignores_a_limit_that_is_not_a_finite_number() {
    assert_eq!(
        normalize_search_request(&json!({"limit": 1e9})).limit,
        Some(SEARCH_MAX_RESULTS)
    );
    assert_eq!(normalize_search_request(&json!({"limit": -5})).limit, Some(1));
    assert_eq!(normalize_search_request(&json!({"limit": 7.9})).limit, Some(7));
    for limit in [json!("10"), Value::Null] {
        assert_eq!(
            normalize_search_request(&json!({ "limit": limit })).limit,
            Some(SEARCH_DEFAULT_RESULTS)
        );
    }
    assert_eq!(
        normalize_search_request(&json!({})).limit,
        Some(SEARCH_DEFAULT_RESULTS)
    );
}

#[test]
fn search_request_cuts_a_huge_query_but_keeps_one_character_past_the_limit() {
    let request = normalize_search_request(&json!({"query": "a".repeat(1_000_000)}));
    assert_eq!(request.query.len(), SEARCH_MAX_QUERY_LENGTH + 1);
}

#[test]
fn search_request_drops_fields_it_does_not_know() {
    let request = normalize_search_request(&json!({"query": "x", "extra": "<script>"}));
    let mut keys: Vec<String> = serde_json::to_value(&request)
        .unwrap()
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        ["limit", "matchCase", "query", "scope", "semantic", "wholeWord"]
    );
}

#[test]
fn search_request_empty_response_has_no_hits_and_an_empty_index_status() {
    let response = empty_search_response_default();
    assert!(response.hits.is_empty() && response.notices.is_empty());
    assert_eq!(response.pool_size, 0);
    assert_eq!(response.status.window_limit, SEARCH_INDEX_WINDOW);
    assert_eq!(
        (response.status.indexed_commits, response.status.semantic_coverage),
        (0, 0.0)
    );
    assert!(response.status.semantic_model_id.is_none() && !response.status.is_window_truncated);
}

// ---------------------------------------------------------------------------------------------------- search doc

fn revision(n: u32, subject: &str, body: Option<&str>, author: Option<&str>) -> GitRevision {
    serde_json::from_value(json!({
        "objectId": format!("{n:040x}"), "refs": [], "parentIds": [], "author": author, "authorEmail": "alex@example.com",
        "authorUnixTime": 1234, "committer": author, "committerEmail": "alex@example.com", "commitUnixTime": 1234,
        "subject": subject,
        "body": body.filter(|b| !b.is_empty()).map(|b| format!("{subject}\n\n{b}")),
        "hasMultiLineMessage": body.is_some_and(|b| !b.is_empty()), "isAutostash": false
    }))
    .unwrap()
}

#[test]
fn search_doc_keeps_the_display_fields_of_a_commit() {
    let doc = to_search_doc(&revision(7, "fix: crash", None, Some("Ana Silva"))).unwrap();
    assert_eq!(doc.id, parse_object_id(&format!("{:040x}", 7)).unwrap());
    assert_eq!(
        (doc.subject.as_str(), doc.author.as_deref(), doc.unix_time),
        ("fix: crash", Some("Ana Silva"), 1234)
    );
    assert_eq!(doc.author_email.as_deref(), Some("alex@example.com"));
}

#[test]
fn search_doc_uses_the_subject_as_the_whole_message_of_a_single_line_commit() {
    assert_eq!(
        to_search_doc(&revision(1, "just a subject", None, Some("A")))
            .unwrap()
            .message,
        "just a subject"
    );
}

#[test]
fn search_doc_uses_the_full_body_subject_first_of_a_multi_line_commit() {
    let doc = to_search_doc(&revision(1, "subject", Some("line one\nline two"), Some("A"))).unwrap();
    assert_eq!(doc.message, "subject\n\nline one\nline two");
}

#[test]
fn search_doc_cuts_a_huge_message_to_the_named_limit() {
    let doc = to_search_doc(&revision(
        1,
        "subject",
        Some(&"x".repeat(SEARCH_DOC_TEXT_MAX_CHARS * 3)),
        Some("A"),
    ))
    .unwrap();
    assert_eq!(doc.message.len(), SEARCH_DOC_TEXT_MAX_CHARS);
}

#[test]
fn search_doc_collapses_whitespace_in_the_literal_match_text_and_includes_the_author() {
    let doc = to_search_doc(&revision(1, "retry   the\n\nfetch", None, Some("Ana  Silva"))).unwrap();
    assert_eq!(doc.haystack, "retry the fetch Ana Silva");
}

#[test]
fn search_doc_skips_the_artificial_working_tree_and_index_rows() {
    for digit in ["1", "2", "3"] {
        let mut row = revision(1, "uncommitted", None, Some("A"));
        row.object_id = parse_object_id(&digit.repeat(40)).unwrap();
        assert!(to_search_doc(&row).is_none(), "{digit}");
    }
}

#[test]
fn search_doc_term_frequencies_weight_subject_over_author_over_body() {
    let doc = to_search_doc(&revision(1, "alpha", Some("beta"), Some("gamma"))).unwrap();
    let frequencies = term_frequencies(&doc);
    assert_eq!(
        (frequencies["alpha"], frequencies["gamma"], frequencies["beta"]),
        (3.0, 2.0, 1.0)
    );
}

#[test]
fn search_doc_does_not_count_the_subject_twice_when_the_body_repeats_it_as_its_first_line() {
    let doc = to_search_doc(&revision(1, "alpha", Some("beta"), Some("A"))).unwrap();
    assert_eq!(term_frequencies(&doc)["alpha"], 3.0);
}

#[test]
fn search_doc_embeds_the_message_without_the_author() {
    let doc = to_search_doc(&revision(1, "fix crash", None, Some("Zed Zebra"))).unwrap();
    assert_eq!(embedding_text_of(&doc), "fix crash");
}

#[test]
fn search_doc_edge_a_missing_author_and_a_missing_body() {
    let mut row = revision(1, "subject", None, None);
    row.author = None;
    let doc = to_search_doc(&row).unwrap();
    assert!(doc.author.is_none());
    assert_eq!(doc.haystack, "subject");
}

// ------------------------------------------------------------------------------------------------ relevance

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Identifier,
    Paraphrase,
    Mixed,
}

/// Commit subjects (newest first) with their optional body and author: `test/fixtures/search/commits.ts`, read from the
/// shared fixture (the exporter wrote the revisions there).
fn corpus() -> (Vec<SearchDoc>, Vec<(String, String, Kind)>) {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/search/cases.json");
    let cases: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let revisions: Vec<GitRevision> = serde_json::from_value(cases["revisions"].clone()).unwrap();
    let docs = revisions.iter().map(|r| to_search_doc(r).unwrap()).collect();
    // The labelled queries, in the order of `SEARCH_QUERIES`, with their kind.
    let queries = [
        (
            "GX-1234",
            "fix: crash on empty repository (GX-1234)",
            Kind::Identifier,
        ),
        (
            "parseLogRecord",
            "refactor(parsers): split parseLogRecord into header and body steps",
            Kind::Identifier,
        ),
        (
            "BranchService",
            "refactor: rename BranchService methods for consistency",
            Kind::Identifier,
        ),
        (
            "pre-commit hook",
            "fix(hooks): run the pre-commit hook with the right working directory",
            Kind::Identifier,
        ),
        (
            "undo previous work",
            "Revert \"feat: add quick filter bar\"",
            Kind::Paraphrase,
        ),
        (
            "security vulnerability",
            "fix: sanitize commit messages before rendering them",
            Kind::Paraphrase,
        ),
        (
            "make it faster",
            "perf: cache the graph layout between pages",
            Kind::Paraphrase,
        ),
        (
            "reconnect after timeout",
            "net: add retry logic with exponential backoff for fetch",
            Kind::Paraphrase,
        ),
        (
            "login problem",
            "fix(auth): resolve authentication failure on single sign-on login",
            Kind::Paraphrase,
        ),
        (
            "dependency upgrade",
            "build: bump electron to the latest release",
            Kind::Paraphrase,
        ),
        (
            "retry logic",
            "net: add retry logic with exponential backoff for fetch",
            Kind::Mixed,
        ),
        (
            "fix typo in readme",
            "docs: fix typo in the README installation section",
            Kind::Mixed,
        ),
        (
            "flaky test",
            "test: stabilize flaky hotkeys end-to-end spec",
            Kind::Mixed,
        ),
        (
            "stash dialog",
            "feat(stash): add a stash dialog with keep-index option",
            Kind::Mixed,
        ),
        (
            "graph layout cache",
            "perf: cache the graph layout between pages",
            Kind::Mixed,
        ),
    ]
    .into_iter()
    .map(|(q, e, k)| (q.to_string(), e.to_string(), k))
    .collect();
    (docs, queries)
}

/// Subjects in the order each system ranks them for one query: hybrid by fused order, a signal by its own rank.
fn rankings(docs: &[SearchDoc], query: &str) -> BTreeMap<&'static str, Vec<String>> {
    let mut bm25 = Bm25Index::new();
    let mut vectors = VectorIndex::new(HASH_EMBEDDING_DIMENSIONS);
    for (ordinal, doc) in docs.iter().enumerate() {
        bm25.add(ordinal as u32, &term_frequencies(doc));
        vectors
            .set(ordinal as u32, embed_text(embedding_text_of(doc)))
            .unwrap();
    }
    let id_of = |ordinal: u32| docs[ordinal as usize].id.as_str().to_string();
    let parsed = parse_search_query(query);
    let mut weights: Vec<(String, f64)> = Vec::new();
    let mut put = |term: String, weight: f64| match weights.iter_mut().find(|(t, _)| *t == term) {
        Some(entry) => entry.1 = entry.1.max(weight),
        None => weights.push((term, weight)),
    };
    for piece in remove_stop_words(&parsed.words)
        .into_iter()
        .chain(parsed.phrases.iter().cloned())
    {
        let tokens = tokenize(&piece);
        for token in &tokens {
            put(token.clone(), 1.0);
        }
        if let Some(typed) = tokens.first() {
            for expansion in bm25.expand_prefix(typed) {
                put(expansion, 0.4);
            }
        }
    }
    let terms: Vec<WeightedTerm> = weights
        .into_iter()
        .map(|(term, weight)| WeightedTerm { term, weight })
        .collect();
    let lexical: Vec<RankedCandidate> = bm25
        .search(&terms, 200, &always, &id_of)
        .iter()
        .map(|h| RankedCandidate {
            id: id_of(h.ordinal),
            score: h.score,
        })
        .collect();
    let words: Vec<&str> = parsed
        .words
        .iter()
        .chain(parsed.phrases.iter())
        .map(String::as_str)
        .collect();
    let semantic: Vec<RankedCandidate> = vectors
        .nearest(
            &embed_text(&words.join(" ")),
            200,
            HashingEmbeddingProvider::MIN_SIMILARITY,
            &always,
            &id_of,
        )
        .iter()
        .map(|h| RankedCandidate {
            id: id_of(h.ordinal),
            score: h.score,
        })
        .collect();
    let fused = fuse_signals_default(&[
        input_of(SearchSignal::Lexical, &lexical),
        input_of(SearchSignal::Semantic, &semantic),
    ]);
    let subject = |id: &str| {
        docs.iter()
            .find(|d| d.id.as_str() == id)
            .map(|d| d.subject.clone())
            .unwrap_or_default()
    };
    BTreeMap::from([
        ("hybrid", fused.iter().map(|item| subject(&item.id)).collect()),
        ("lexical", lexical.iter().map(|c| subject(&c.id)).collect()),
        ("semantic", semantic.iter().map(|c| subject(&c.id)).collect()),
    ])
}

fn input_of(signal: SearchSignal, ranked: &[RankedCandidate]) -> FusionInput {
    FusionInput {
        signal,
        weight: 1.0,
        ranked: ranked.to_vec(),
    }
}

#[derive(Clone, Copy, Debug)]
struct Metrics {
    recall_at_10: f64,
    mrr: f64,
}

fn evaluate(kind: Option<Kind>) -> BTreeMap<&'static str, Metrics> {
    let (docs, queries) = corpus();
    let selected: Vec<_> = queries
        .iter()
        .filter(|(_, _, k)| kind.is_none_or(|wanted| wanted == *k))
        .collect();
    let mut sums: BTreeMap<&'static str, (f64, f64)> = BTreeMap::new();
    for (query, expected, _) in &selected {
        for (system, ranked) in rankings(&docs, query) {
            let position = ranked
                .iter()
                .position(|subject| subject == expected)
                .map_or(0, |p| p + 1);
            let entry = sums.entry(system).or_insert((0.0, 0.0));
            entry.0 += f64::from(u8::from(position > 0 && position <= 10));
            entry.1 += if position > 0 { 1.0 / position as f64 } else { 0.0 };
        }
    }
    let count = selected.len() as f64;
    sums.into_iter()
        .map(|(system, (recall, mrr))| {
            (
                system,
                Metrics {
                    recall_at_10: recall / count,
                    mrr: mrr / count,
                },
            )
        })
        .collect()
}

#[test]
fn search_relevance_hybrid_wins_or_ties_lexical_only_and_semantic_only() {
    let metrics = evaluate(None);
    for other in ["lexical", "semantic"] {
        assert!(
            metrics["hybrid"].recall_at_10 >= metrics[other].recall_at_10,
            "{other}"
        );
        assert!(metrics["hybrid"].mrr >= metrics[other].mrr, "{other}");
    }
}

#[test]
fn search_relevance_hybrid_is_strictly_better_than_lexical_only() {
    let metrics = evaluate(None);
    assert!(metrics["hybrid"].recall_at_10 > metrics["lexical"].recall_at_10);
    assert!(metrics["hybrid"].mrr > metrics["lexical"].mrr);
}

#[test]
fn search_relevance_hybrid_is_strictly_better_than_semantic_only() {
    let metrics = evaluate(None);
    assert!(metrics["hybrid"].mrr > metrics["semantic"].mrr);
}

#[test]
fn search_relevance_finds_the_expected_commit_within_the_first_ten_for_every_query() {
    assert_eq!(evaluate(None)["hybrid"].recall_at_10, 1.0);
}

#[test]
fn search_relevance_puts_the_expected_commit_first_for_most_queries() {
    assert!(evaluate(None)["hybrid"].mrr >= 0.85);
    for kind in [Kind::Identifier, Kind::Paraphrase, Kind::Mixed] {
        let metrics = evaluate(Some(kind));
        assert_eq!(metrics["hybrid"].recall_at_10, 1.0, "{kind:?}");
        assert!(
            metrics["hybrid"].mrr >= metrics["lexical"].mrr.max(metrics["semantic"].mrr) - 0.2,
            "{kind:?}"
        );
    }
}

// ---------------------------------------------------------------------------------------------------- limits

#[test]
fn search_limits_are_the_named_values_of_the_architecture_decision() {
    assert_eq!(
        (
            SEARCH_INDEX_WINDOW,
            SEARCH_CANDIDATE_LIMIT,
            SEARCH_MAX_RESULTS,
            SEARCH_DEFAULT_RESULTS,
            SEARCH_MAX_QUERY_LENGTH,
            SEARCH_MAX_QUERY_TERMS
        ),
        (20_000, 200, 200, 50, 500, 32)
    );
    assert_eq!(
        (
            SEARCH_DOC_TEXT_MAX_CHARS,
            SEARCH_BATCH_SIZE,
            SEARCH_PREFIX_EXPANSION_LIMIT,
            SEARCH_PREFIX_MIN_LENGTH
        ),
        (4_000, 500, 40, 4)
    );
    assert_eq!(
        (SEARCH_RRF_K, SEARCH_EXACT_WEIGHT, SEARCH_SNIPPET_MAX_CHARS),
        (60.0, 4.0, 160)
    );
    assert_eq!(
        (
            SEARCH_SHA_MIN_LENGTH,
            SEARCH_SHA_SHORT_MIN_LENGTH,
            SEARCH_SHA_MAX_MATCHES
        ),
        (7, 4, 5)
    );
    assert_eq!(
        (
            SEARCH_INCREMENTAL_MAX_MISSING,
            SEARCH_INCREMENTAL_CHUNK,
            SEARCH_YIELD_EVERY,
            SEARCH_COMPACT_HOLE_RATIO
        ),
        (1_500, 200, 100, 0.25)
    );
}
