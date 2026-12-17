// Integration-test file: failing loudly is the intended behaviour, so the product-code lints against
// unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Differential test (P2-05): replays what the REAL `$SRC` search code produced (`fixtures/search/cases.json`, made by
//! `fixtures/search/export.ts`): tokenizer, stop words, concepts, hash embeddings (f32-exact), BM25, vector scan,
//! fusion, literal matching, the query parser (time zone pinned to UTC), request normalisation, search docs and the
//! ranking of the labelled corpus.

use gx_git_model::{GitRevision, SearchSignal};
use gx_search::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn load() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/search/cases.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// JS sorts `[term, count]` pairs by UTF-16 code unit order, Rust's map by UTF-8 bytes.
fn sorted_pairs<V: serde::Serialize>(pairs: impl IntoIterator<Item = (String, V)>) -> Value {
    let mut list: Vec<(String, V)> = pairs.into_iter().collect();
    list.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
    Value::Array(
        list.into_iter()
            .map(|(term, count)| json!([term, count]))
            .collect(),
    )
}

fn strings(json: &Value) -> Vec<String> {
    json.as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect()
}

fn f32s(json: &Value) -> Vec<f32> {
    json.as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap() as f32)
        .collect()
}

#[test]
fn search_differential_tokenizer_equals_src() {
    let cases = load();
    let (mut with_parts, mut cjk) = (0, 0);
    for case in cases["tokens"].as_array().unwrap() {
        let text = case["text"].as_str().unwrap();
        let tokens = tokenize(text);
        assert_eq!(tokens, strings(&case["tokens"]), "{text:?}");
        assert_eq!(unique_terms(text), strings(&case["unique"]), "{text:?}");
        same_json(&sorted_pairs(count_terms(&tokens)), &case["counts"], text);
        assert_eq!(split_identifier_parts(text), strings(&case["parts"]), "{text:?}");
        with_parts += usize::from(!split_identifier_parts(text).is_empty());
        cjk += usize::from(text.chars().any(|c| ('\u{3040}'..='\u{9fff}').contains(&c)));
    }
    assert!(with_parts > 30 && cjk > 20, "{with_parts} {cjk}");
}

#[test]
fn search_differential_stop_words_equal_src() {
    let cases = load();
    for case in cases["stops"]["words"].as_array().unwrap() {
        assert_eq!(
            is_stop_word(case["word"].as_str().unwrap()),
            case["stop"].as_bool().unwrap(),
            "{case}"
        );
    }
    for case in cases["stops"]["lists"].as_array().unwrap() {
        assert_eq!(
            remove_stop_words(&strings(&case["words"])),
            strings(&case["result"]),
            "{case}"
        );
    }
}

#[test]
fn search_differential_concepts_equal_src() {
    let cases = load();
    let mut found = 0;
    for case in cases["concepts"].as_array().unwrap() {
        let word = case["word"].as_str().unwrap();
        let got = concepts_of(word);
        assert_eq!(got, strings(&case["concepts"]), "{word:?}");
        found += usize::from(!got.is_empty());
    }
    // The fixture must hit the lexicon directly and through inflections, not only misses.
    assert!(found > 100, "{found}");
    assert_eq!(concept_count(), 28);
}

#[test]
fn search_differential_hash_embeddings_equal_src_bit_for_bit() {
    let cases = load();
    let mut mismatches = Vec::new();
    for case in cases["embeds"].as_array().unwrap() {
        let text = case["text"].as_str().unwrap();
        let expected = f32s(&case["vector"]);
        let got = embed_text(text);
        if got
            .iter()
            .map(|v| v.to_bits())
            .ne(expected.iter().map(|v| v.to_bits()))
        {
            mismatches.push(text.chars().take(40).collect::<String>());
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} of {} embeddings differ: {mismatches:?}",
        mismatches.len(),
        cases["embeds"].as_array().unwrap().len()
    );
    // The provider cuts long texts to its input limit before embedding.
    let long = &cases["providerEmbeds"][0];
    let provider = HashingEmbeddingProvider;
    assert_eq!(
        provider.embed(&[long["text"].as_str().unwrap()])[0],
        f32s(&long["vector"])
    );
}

#[test]
fn search_differential_bm25_equals_src() {
    let cases = load();
    let mut hit_total = 0;
    for case in cases["bm25Cases"].as_array().unwrap() {
        let mut index = Bm25Index::new();
        let freq = |terms: &Value| -> BTreeMap<String, f64> {
            terms
                .as_array()
                .unwrap()
                .iter()
                .map(|pair| (pair[0].as_str().unwrap().to_string(), pair[1].as_f64().unwrap()))
                .collect()
        };
        for (ordinal, terms) in case["docs"].as_array().unwrap().iter().enumerate() {
            index.add(ordinal as u32, &freq(terms));
        }
        for edit in case["edits"].as_array().unwrap() {
            let ordinal = edit["ordinal"].as_u64().unwrap() as u32;
            if edit["op"] == "remove" {
                index.remove(ordinal);
            } else {
                index.add(ordinal, &freq(&edit["terms"]));
            }
        }
        assert_eq!(index.size() as u64, case["size"].as_u64().unwrap());
        for pair in case["frequencies"].as_array().unwrap() {
            assert_eq!(
                index.document_frequency(pair[0].as_str().unwrap()) as u64,
                pair[1].as_u64().unwrap(),
                "{pair}"
            );
        }
        for search in case["searches"].as_array().unwrap() {
            let terms: Vec<WeightedTerm> = search["terms"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| WeightedTerm {
                    term: t["term"].as_str().unwrap().to_string(),
                    weight: t["weight"].as_f64().unwrap(),
                })
                .collect();
            let modulus = search["modulus"].as_u64().unwrap() as u32;
            let remainder = search["remainder"].as_u64().unwrap() as u32;
            let reverse = search["reverse"].as_bool().unwrap();
            let hits = index.search(
                &terms,
                search["limit"].as_u64().unwrap() as usize,
                &|ordinal| modulus == 1 || ordinal % modulus != remainder,
                &|ordinal| {
                    if reverse {
                        format!("{:04}", 99 - i64::from(ordinal))
                    } else {
                        format!("{ordinal:04}")
                    }
                },
            );
            let expected = search["hits"].as_array().unwrap();
            assert_eq!(hits.len(), expected.len(), "{search}");
            for (hit, want) in hits.iter().zip(expected) {
                assert_eq!(
                    u64::from(hit.ordinal),
                    want["ordinal"].as_u64().unwrap(),
                    "{search}"
                );
                assert_eq!(hit.score, want["score"].as_f64().unwrap(), "{search}");
            }
            hit_total += hits.len();
        }
        for prefix in case["prefixes"].as_array().unwrap() {
            assert_eq!(
                index.expand_prefix(prefix["prefix"].as_str().unwrap()),
                strings(&prefix["expansions"]),
                "{prefix}"
            );
        }
    }
    assert!(hit_total > 300, "{hit_total}");
    // A vocabulary wider than the expansion cap is cut to the cap.
    let wide = &cases["bm25Wide"];
    let mut index = Bm25Index::new();
    for i in 0..70u32 {
        let term = format!("prefix{}{i}", if i % 7 == 0 { "" } else { "x" });
        index.add(i, &BTreeMap::from([(term, f64::from(1 + (i % 3)))]));
    }
    assert_eq!(index.size() as u64, wide["size"].as_u64().unwrap());
    assert_eq!(index.expand_prefix("prefix"), strings(&wide["expansions"]));
}

#[test]
fn search_differential_vector_index_equals_src() {
    let cases = load();
    let mut total = 0;
    for case in cases["vectorCases"].as_array().unwrap() {
        let dims = case["dims"].as_u64().unwrap() as usize;
        let mut index = VectorIndex::new(dims);
        for (ordinal, vector) in case["vectors"].as_array().unwrap().iter().enumerate() {
            index.set(ordinal as u32, f32s(vector)).unwrap();
        }
        for query in case["queries"].as_array().unwrap() {
            let modulus = query["modulus"].as_u64().unwrap() as u32;
            let hits = index.nearest(
                &f32s(&query["query"]),
                query["limit"].as_u64().unwrap() as usize,
                query["minScore"].as_f64().unwrap(),
                &|ordinal| modulus == 1 || ordinal % modulus != 0,
                &|ordinal| format!("{ordinal:04}"),
            );
            let expected = query["hits"].as_array().unwrap();
            assert_eq!(hits.len(), expected.len(), "{query}");
            for (hit, want) in hits.iter().zip(expected) {
                assert_eq!(u64::from(hit.ordinal), want["ordinal"].as_u64().unwrap());
                assert_eq!(hit.score, want["score"].as_f64().unwrap());
            }
            total += hits.len();
        }
    }
    assert!(total > 100, "{total}");
}

fn signal_of(name: &str) -> SearchSignal {
    serde_json::from_value(json!(name)).unwrap()
}

fn fused_json(items: &[FusedItem]) -> Value {
    Value::Array(
        items
            .iter()
            .map(|item| {
                let signals: serde_json::Map<String, Value> = item
                    .signals
                    .iter()
                    .map(|(signal, detail)| {
                        (
                            serde_json::to_value(signal)
                                .unwrap()
                                .as_str()
                                .unwrap()
                                .to_string(),
                            serde_json::to_value(detail).unwrap(),
                        )
                    })
                    .collect();
                json!({ "id": item.id, "score": item.score, "signals": signals })
            })
            .collect(),
    )
}

fn inputs_of(json: &Value) -> Vec<FusionInput> {
    json.as_array()
        .unwrap()
        .iter()
        .map(|input| FusionInput {
            signal: signal_of(input["signal"].as_str().unwrap()),
            weight: input["weight"].as_f64().unwrap(),
            ranked: input["ranked"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| RankedCandidate {
                    id: c["id"].as_str().unwrap().to_string(),
                    score: c["score"].as_f64().unwrap(),
                })
                .collect(),
        })
        .collect()
}

/// Every number as an `f64`: JS has one number type, serde_json tells `1` from `1.0`.
fn canon(value: &Value) -> Value {
    match value {
        Value::Number(number) => json!(number.as_f64()),
        Value::Array(items) => Value::Array(items.iter().map(canon).collect()),
        Value::Object(map) => Value::Object(map.iter().map(|(k, v)| (k.clone(), canon(v))).collect()),
        other => other.clone(),
    }
}

/// Equal as JSON (object key order and `1` vs `1.0` do not matter).
fn same_json(got: &Value, want: &Value, context: &str) {
    assert_eq!(canon(got), canon(want), "{context}");
}

#[test]
fn search_differential_fusion_equals_src() {
    let cases = load();
    let mut multi = 0;
    for case in cases["fusions"].as_array().unwrap() {
        let fused = fuse_signals(&inputs_of(&case["inputs"]), case["k"].as_f64().unwrap());
        same_json(&fused_json(&fused), &case["fused"], &case.to_string());
        multi += usize::from(fused.iter().any(|item| item.signals.len() > 1));
    }
    assert!(multi > 60, "{multi}");
}

fn options_of(json: &Value) -> LiteralOptions {
    LiteralOptions {
        match_case: json["matchCase"].as_bool().unwrap(),
        whole_word: json["wholeWord"].as_bool().unwrap(),
    }
}

fn ranges_json(ranges: &[gx_git_model::TextRange]) -> Value {
    serde_json::to_value(ranges).unwrap()
}

#[test]
fn search_differential_literal_matching_equals_src() {
    let cases = load();
    let mut non_empty = 0;
    for case in cases["literals"].as_array().unwrap() {
        let (text, needle, options) = (
            case["text"].as_str().unwrap(),
            case["needle"].as_str().unwrap(),
            options_of(&case["options"]),
        );
        let ranges = find_literal_ranges(text, needle, options);
        same_json(
            &ranges_json(&ranges),
            &case["ranges"],
            &format!("{text:?} {needle:?} {options:?}"),
        );
        assert_eq!(
            contains_literal(text, needle, options),
            case["contains"].as_bool().unwrap(),
            "{text:?} {needle:?} {options:?}"
        );
        non_empty += usize::from(!ranges.is_empty());
    }
    assert!(non_empty > 150, "{non_empty}");
    for case in cases["needleCases"].as_array().unwrap() {
        assert_eq!(
            needles_of(case["word"].as_str().unwrap()),
            strings(&case["needles"]),
            "{case}"
        );
    }
    for case in cases["rangeSets"].as_array().unwrap() {
        let ranges: Vec<gx_git_model::TextRange> = serde_json::from_value(case["ranges"].clone()).unwrap();
        same_json(
            &ranges_json(&merge_ranges(&ranges)),
            &case["merged"],
            &case.to_string(),
        );
    }
    for case in cases["highlights"].as_array().unwrap() {
        let got = highlight_ranges(
            case["text"].as_str().unwrap(),
            &strings(&case["needles"]),
            options_of(&case["options"]),
        );
        same_json(&ranges_json(&got), &case["ranges"], &case.to_string());
    }
    for case in cases["snippets"].as_array().unwrap() {
        let ranges: Vec<gx_git_model::TextRange> = serde_json::from_value(case["ranges"].clone()).unwrap();
        let cut = cut_snippet(case["line"].as_str().unwrap(), &ranges);
        assert_eq!(cut.text, case["cut"]["text"].as_str().unwrap());
        same_json(
            &ranges_json(&cut.ranges),
            &case["cut"]["ranges"],
            &case["line"].to_string().chars().take(30).collect::<String>(),
        );
    }
}

/// UTC midnight of a calendar day with the `new Date(y, m, d)` year rule: the fixture ran with `TZ=UTC`.
fn utc_day_start(year: i32, month: u32, day: u32) -> Option<i64> {
    if !(100..=9999).contains(&year) {
        return None;
    }
    Some(
        chrono::NaiveDate::from_ymd_opt(year, month, day)?
            .and_hms_opt(0, 0, 0)?
            .and_utc()
            .timestamp(),
    )
}

#[test]
fn search_differential_query_parser_equals_src() {
    let cases = load();
    let (mut with_filters, mut with_notices, mut with_phrases) = (0, 0, 0);
    for case in cases["parses"].as_array().unwrap() {
        let raw = case["raw"].as_str().unwrap();
        let parsed = parse_search_query_with(raw, &utc_day_start);
        same_json(
            &serde_json::to_value(&parsed).unwrap(),
            &case["parsed"],
            &format!("{:?}", raw.chars().take(80).collect::<String>()),
        );
        with_filters += usize::from(parsed.has_filters);
        with_notices += usize::from(!parsed.notices.is_empty());
        with_phrases += usize::from(!parsed.phrases.is_empty());
    }
    assert!(
        with_filters > 150 && with_notices > 80 && with_phrases > 40,
        "{with_filters} {with_notices} {with_phrases}"
    );
}

#[test]
fn search_differential_request_normalisation_equals_src() {
    let cases = load();
    for case in cases["requests"].as_array().unwrap() {
        let input = case["input"].get("value").cloned().unwrap_or(Value::Null);
        let got = normalize_search_request(&input);
        same_json(
            &serde_json::to_value(&got).unwrap(),
            &case["request"],
            &case["input"].to_string().chars().take(100).collect::<String>(),
        );
    }
    for case in cases["emptyResponses"].as_array().unwrap() {
        let response = match case["limit"].as_u64() {
            Some(limit) => empty_search_response(limit as u32),
            None => empty_search_response_default(),
        };
        same_json(
            &serde_json::to_value(&response).unwrap(),
            &case["response"],
            &case.to_string(),
        );
    }
}

#[test]
fn search_differential_search_docs_equal_src() {
    let cases = load();
    for case in cases["docCases"].as_array().unwrap() {
        let revision: GitRevision = serde_json::from_value(case["revision"].clone()).unwrap();
        let doc = to_search_doc(&revision).unwrap();
        let want = &case["doc"];
        assert_eq!(doc.id.as_str(), want["id"].as_str().unwrap());
        assert_eq!(doc.subject, want["subject"].as_str().unwrap());
        assert_eq!(doc.author.as_deref(), want["author"].as_str());
        assert_eq!(doc.author_email.as_deref(), want["authorEmail"].as_str());
        assert_eq!(doc.committer.as_deref(), want["committer"].as_str());
        assert_eq!(doc.unix_time, want["unixTime"].as_i64().unwrap());
        assert_eq!(doc.message, want["message"].as_str().unwrap());
        assert_eq!(doc.haystack, want["haystack"].as_str().unwrap());
        if !case["frequencies"].is_null() {
            same_json(
                &sorted_pairs(term_frequencies(&doc)),
                &case["frequencies"],
                "frequencies",
            );
            assert_eq!(embedding_text_of(&doc), case["embeddingText"].as_str().unwrap());
        }
    }
    // The artificial working-tree row is not a commit.
    for case in cases["artificial"].as_array().unwrap() {
        let artificial: GitRevision = serde_json::from_value(case["revision"].clone()).unwrap();
        assert!(
            case["doc"].is_null() && to_search_doc(&artificial).is_none(),
            "{case}"
        );
    }
}

#[test]
fn search_differential_labelled_corpus_ranking_equals_src() {
    let cases = load();
    let revisions: Vec<GitRevision> = serde_json::from_value(cases["revisions"].clone()).unwrap();
    let docs: Vec<SearchDoc> = revisions.iter().map(|r| to_search_doc(r).unwrap()).collect();
    let mut bm25 = Bm25Index::new();
    let mut vectors = VectorIndex::new(HASH_EMBEDDING_DIMENSIONS);
    for (ordinal, doc) in docs.iter().enumerate() {
        bm25.add(ordinal as u32, &term_frequencies(doc));
        vectors
            .set(ordinal as u32, embed_text(embedding_text_of(doc)))
            .unwrap();
    }
    let id_of = |ordinal: u32| docs[ordinal as usize].id.as_str().to_string();
    for case in cases["ranking"].as_array().unwrap() {
        let parsed = parse_search_query_with(case["query"].as_str().unwrap(), &utc_day_start);
        // The lexical terms exactly as SearchService composes them (prefix expansion at weight 0.4).
        let mut weights: Vec<(String, f64)> = Vec::new();
        let mut put = |term: String, weight: f64| match weights.iter_mut().find(|(t, _)| *t == term) {
            Some(entry) => entry.1 = entry.1.max(weight),
            None => weights.push((term, weight)),
        };
        let pieces: Vec<String> = remove_stop_words(&parsed.words)
            .into_iter()
            .chain(parsed.phrases.iter().cloned())
            .collect();
        for piece in pieces {
            let piece_tokens = tokenize(&piece);
            for token in &piece_tokens {
                put(token.clone(), 1.0);
            }
            if let Some(typed) = piece_tokens.first() {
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
            .search(&terms, SEARCH_CANDIDATE_LIMIT, &|_| true, &id_of)
            .iter()
            .map(|h| RankedCandidate {
                id: id_of(h.ordinal),
                score: h.score,
            })
            .collect();
        let query_text: Vec<&str> = parsed
            .words
            .iter()
            .chain(parsed.phrases.iter())
            .map(String::as_str)
            .collect();
        let query_vector = embed_text(&query_text.join(" "));
        let semantic: Vec<RankedCandidate> = vectors
            .nearest(
                &query_vector,
                SEARCH_CANDIDATE_LIMIT,
                HashingEmbeddingProvider::MIN_SIMILARITY,
                &|_| true,
                &id_of,
            )
            .iter()
            .map(|h| RankedCandidate {
                id: id_of(h.ordinal),
                score: h.score,
            })
            .collect();
        let ranked = |list: &[RankedCandidate]| -> Value {
            json!(list
                .iter()
                .map(|c| json!({"id": c.id, "score": c.score}))
                .collect::<Vec<_>>())
        };
        same_json(&ranked(&lexical), &case["lexical"], &case["query"].to_string());
        same_json(&ranked(&semantic), &case["semantic"], &case["query"].to_string());
        let fused = fuse_signals_default(&[
            FusionInput {
                signal: SearchSignal::Lexical,
                weight: 1.0,
                ranked: lexical,
            },
            FusionInput {
                signal: SearchSignal::Semantic,
                weight: 1.0,
                ranked: semantic,
            },
        ]);
        same_json(&fused_json(&fused), &case["fused"], &case["query"].to_string());
        // The expected commit is among the first ten (the labelled-query gate).
        let expected_subject = case["expected"].as_str().unwrap();
        let position = fused.iter().position(|item| {
            docs.iter()
                .any(|d| d.id.as_str() == item.id && d.subject == expected_subject)
        });
        assert!(
            position.is_some_and(|p| p < 10),
            "{} -> {position:?}",
            case["query"]
        );
    }
}
