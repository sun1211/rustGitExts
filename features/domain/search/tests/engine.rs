//! P3-05 `search` engine. Ported from `$SRC` `search-service.test.ts` (the cases that apply to a synchronous engine;
//! see the report for the ones that do not), over a fake history, so every rule is checked without a process.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::cell::Cell;

use common::{git_ref, id, request, spec, Call, Fake, Spec};
use gx_feature_search::{SearchEngine, Stop};
use gx_git_model::{
    RefKind, SearchNotice, SearchNoticeKind, SearchRequest, SearchResponse, SearchScope, SearchSignal,
    TextRange,
};
use gx_search::{SEARCH_CANDIDATE_LIMIT, SEARCH_INCREMENTAL_MAX_MISSING, SEARCH_MAX_RESULTS};

fn history() -> Vec<Spec> {
    vec![
        spec("feat: add dark theme toggle")
            .author("Ana Silva")
            .time(1_700_000_500)
            .paths(&["src/ui/toolbar.tsx"]),
        spec("fix: Retry the fetch after a timeout")
            .body("Uses exponential backoff between attempts.")
            .author("Bo Li")
            .email("bo@example.com")
            .time(1_700_000_400)
            .paths(&["src/net/fetch.ts"]),
        spec("refactor: extract retryPolicy helper")
            .author("Ana Silva")
            .time(1_700_000_300)
            .paths(&["src/net/policy.ts"]),
        spec("docs: describe retrying in the readme")
            .author("Chen Wei")
            .time(1_700_000_200)
            .paths(&["README.md"]),
        spec("chore: wip experiment, do not merge")
            .author("Bo Li")
            .time(1_700_000_100)
            .paths(&["src/net/fetch.ts"]),
        spec("initial commit")
            .author("Ana Silva")
            .time(1_700_000_000)
            .paths(&["README.md"]),
    ]
}

fn never() -> bool {
    false
}

fn search(engine: &mut SearchEngine, fake: &Fake, req: &SearchRequest) -> SearchResponse {
    engine.search(req, fake, &never).unwrap()
}

fn subjects(engine: &mut SearchEngine, fake: &Fake, req: &SearchRequest) -> Vec<String> {
    search(engine, fake, req)
        .hits
        .into_iter()
        .map(|h| h.subject)
        .collect()
}

fn setup(specs: &[Spec]) -> (SearchEngine, Fake) {
    (SearchEngine::default(), Fake::with(specs))
}

const FIX: &str = "fix: Retry the fetch after a timeout";

// ------------------------------------------------------------------------------------------------ lexical

#[test]
fn finds_commits_by_shared_words_best_match_first() {
    let (mut e, f) = setup(&history());
    assert_eq!(subjects(&mut e, &f, &request("retry fetch"))[0], FIX);
}

#[test]
fn ors_the_words_so_a_long_question_still_finds_something() {
    let (mut e, f) = setup(&history());
    let found = subjects(
        &mut e,
        &f,
        &request("how does the retry work when the fetch times out unexpectedly"),
    );
    assert!(found.contains(&FIX.to_owned()));
}

#[test]
fn finds_by_a_body_word_an_author_name_and_an_identifier_part() {
    let (mut e, f) = setup(&history());
    assert_eq!(subjects(&mut e, &f, &request("backoff")), [FIX]);
    assert_eq!(
        subjects(&mut e, &f, &request("chen")),
        ["docs: describe retrying in the readme"]
    );
    assert!(
        subjects(&mut e, &f, &request("policy")).contains(&"refactor: extract retryPolicy helper".to_owned())
    );
}

#[test]
fn a_hit_carries_id_author_time_and_the_per_signal_explanation() {
    let (mut e, f) = setup(&history());
    let response = search(&mut e, &f, &request("backoff"));
    let hit = &response.hits[0];
    assert_eq!(hit.object_id.as_str(), id(5));
    assert_eq!(hit.author.as_deref(), Some("Bo Li"));
    assert_eq!(hit.unix_time, 1_700_000_400);
    assert_eq!(hit.matched_by, [SearchSignal::Lexical]);
    let lexical = hit.signals.get(&SearchSignal::Lexical).unwrap();
    assert_eq!(lexical.rank, 1);
    assert!(lexical.contribution > 0.0);
}

#[test]
fn the_same_results_in_the_same_order_on_every_run() {
    let (mut e, f) = setup(&history());
    let first = subjects(&mut e, &f, &request("retry"));
    assert_eq!(first, subjects(&mut e, &f, &request("retry")));
}

#[test]
fn nothing_matches_nothing() {
    let (mut e, f) = setup(&history());
    let response = search(&mut e, &f, &request("zebra"));
    assert!(response.hits.is_empty());
    assert_eq!(response.pool_size, 0);
}

// ------------------------------------------------------------------------------------------------ prefixes, case, whole word

#[test]
fn expands_a_half_typed_word_and_not_under_whole_word() {
    let (mut e, f) = setup(&history());
    let found = subjects(&mut e, &f, &request("retr"));
    assert!(
        found.contains(&FIX.to_owned())
            && found.contains(&"docs: describe retrying in the readme".to_owned())
    );
    assert!(subjects(
        &mut e,
        &f,
        &SearchRequest {
            whole_word: true,
            ..request("retr")
        }
    )
    .is_empty());
}

#[test]
fn whole_word_matches_only_the_word_itself() {
    let (mut e, f) = setup(&history());
    assert_eq!(
        subjects(
            &mut e,
            &f,
            &SearchRequest {
                whole_word: true,
                ..request("retry")
            }
        ),
        [FIX]
    );
}

#[test]
fn case_is_ignored_unless_match_case_asks() {
    let (mut e, f) = setup(&history());
    assert!(subjects(&mut e, &f, &request("RETRY FETCH")).contains(&FIX.to_owned()));
    let lower = subjects(
        &mut e,
        &f,
        &SearchRequest {
            match_case: true,
            ..request("retry")
        },
    );
    assert!(!lower.contains(&FIX.to_owned()));
    assert!(lower.contains(&"docs: describe retrying in the readme".to_owned()));
    assert_eq!(
        subjects(
            &mut e,
            &f,
            &SearchRequest {
                match_case: true,
                ..request("Retry")
            }
        ),
        [FIX]
    );
}

#[test]
fn highlights_the_words_in_the_subject() {
    let (mut e, f) = setup(&history());
    let response = search(
        &mut e,
        &f,
        &SearchRequest {
            whole_word: true,
            ..request("retry")
        },
    );
    assert_eq!(response.hits[0].subject_ranges, [TextRange { start: 5, end: 10 }]);
}

#[test]
fn shows_the_matching_body_line_when_the_subject_holds_no_match() {
    let (mut e, f) = setup(&history());
    let response = search(&mut e, &f, &request("exponential"));
    let hit = &response.hits[0];
    assert!(hit.subject_ranges.is_empty());
    let snippet = hit.snippet.as_ref().unwrap();
    assert_eq!(snippet.text, "Uses exponential backoff between attempts.");
    assert_eq!(snippet.ranges, [TextRange { start: 5, end: 16 }]);
}

// ------------------------------------------------------------------------------------------------ phrases, exclusions, operators

#[test]
fn a_quoted_phrase_must_appear_literally() {
    let (mut e, f) = setup(&history());
    assert_eq!(subjects(&mut e, &f, &request("\"retry the fetch\"")), [FIX]);
    assert!(subjects(&mut e, &f, &request("\"fetch the retry\"")).is_empty());
}

#[test]
fn an_excluded_word_drops_the_commit() {
    let (mut e, f) = setup(&history());
    assert!(!subjects(&mut e, &f, &request("net -wip"))
        .contains(&"chore: wip experiment, do not merge".to_owned()));
    assert!(subjects(&mut e, &f, &request("experiment"))
        .contains(&"chore: wip experiment, do not merge".to_owned()));
    assert!(subjects(&mut e, &f, &request("experiment -wip")).is_empty());
}

#[test]
fn only_exclusions_answer_nothing_with_a_notice_and_never_build_the_index() {
    let (mut e, f) = setup(&history());
    let response = search(&mut e, &f, &request("-wip"));
    assert!(response.hits.is_empty());
    assert_eq!(
        response.notices,
        [SearchNotice {
            kind: SearchNoticeKind::ExclusionsOnly,
            detail: None
        }]
    );
    assert!(f.calls.borrow().is_empty());
}

#[test]
fn author_filter_matches_name_or_email_ignoring_case() {
    let (mut e, f) = setup(&history());
    assert_eq!(subjects(&mut e, &f, &request("retry author:BO")), [FIX]);
    assert_eq!(subjects(&mut e, &f, &request("retry author:bo@example")), [FIX]);
    assert!(subjects(&mut e, &f, &request("retry author:nobody")).is_empty());
}

#[test]
fn since_and_until_are_inclusive_days() {
    let noon = gx_search::local_day_start(2026, 1, 15).unwrap() + 12 * 3600;
    let specs = [
        spec("feat: inside the window").time(noon),
        spec("feat: before the window").time(noon - 3 * 86_400),
        spec("feat: after the window").time(noon + 3 * 86_400),
    ];
    let (mut e, f) = setup(&specs);
    assert_eq!(
        subjects(&mut e, &f, &request("feat since:2026-01-14 until:2026-01-16")),
        ["feat: inside the window"]
    );
    assert_eq!(
        subjects(&mut e, &f, &request("feat since:2026-01-15 until:2026-01-15")),
        ["feat: inside the window"]
    );
}

#[test]
fn a_path_filter_is_gits_answer_and_travels_as_a_pathspec() {
    let (mut e, f) = setup(&history());
    let found = subjects(&mut e, &f, &request("retry path:src/net"));
    assert!(
        found.contains(&FIX.to_owned()) && found.contains(&"refactor: extract retryPolicy helper".to_owned())
    );
    assert!(!found.contains(&"docs: describe retrying in the readme".to_owned()));
    assert!(f
        .calls
        .borrow()
        .iter()
        .any(|c| matches!(c, Call::LiveIds { paths, .. } if paths == &["src/net".to_owned()])));
}

#[test]
fn operators_without_words_list_the_newest_passing_commits() {
    let (mut e, f) = setup(&history());
    let response = search(&mut e, &f, &request("author:ana"));
    let found: Vec<&str> = response.hits.iter().map(|h| h.subject.as_str()).collect();
    assert_eq!(
        found,
        [
            "feat: add dark theme toggle",
            "refactor: extract retryPolicy helper",
            "initial commit"
        ]
    );
    assert!(response.hits[0].matched_by.is_empty());
    assert_eq!(response.hits[0].score, 0.0);
    assert_eq!(response.pool_size, 3);
}

#[test]
fn a_path_that_leaves_the_repository_is_ignored_and_reported() {
    let (mut e, f) = setup(&history());
    let response = search(&mut e, &f, &request("retry path:../outside"));
    assert_eq!(
        response.notices,
        [SearchNotice {
            kind: SearchNoticeKind::InvalidPath,
            detail: Some("../outside".into())
        }]
    );
    assert!(!response.hits.is_empty());
    assert!(!f
        .calls
        .borrow()
        .iter()
        .any(|c| matches!(c, Call::LiveIds { paths, .. } if !paths.is_empty())));
}

// ------------------------------------------------------------------------------------------------ exact

#[test]
fn a_commit_named_by_a_sha_prefix_comes_first() {
    let (mut e, f) = setup(&history());
    // The fake ids share a long run of zeros, so only the full id names one commit.
    let response = search(&mut e, &f, &request(&format!("{} retry", id(5))));
    assert_eq!(response.hits[0].object_id.as_str(), id(5));
    assert!(response.hits[0].matched_by.contains(&SearchSignal::Exact));
}

#[test]
fn a_short_hex_word_is_an_id_only_when_it_is_the_whole_query() {
    let (mut e, f) = setup(&[spec("fix: cafe menu update"), spec("other cafe thing")]);
    let lookup = search(&mut e, &f, &request("0000"));
    assert!(lookup
        .hits
        .iter()
        .all(|h| h.matched_by.contains(&SearchSignal::Exact)));
    assert!(!lookup.hits.is_empty());
    let sentence = search(&mut e, &f, &request("cafe menu"));
    assert!(!sentence
        .hits
        .iter()
        .any(|h| h.matched_by.contains(&SearchSignal::Exact)));
}

#[test]
fn a_prefix_too_many_commits_share_is_not_a_lookup() {
    let specs: Vec<Spec> = (0..6).map(|i| spec(&format!("commit {i}"))).collect();
    let (mut e, f) = setup(&specs);
    assert!(search(&mut e, &f, &request("0000000")).hits.is_empty());
}

#[test]
fn a_branch_or_tag_name_resolves_and_a_tag_to_the_commit_it_peels_to() {
    let (mut e, f) = setup(&history());
    *f.refs.borrow_mut() = vec![
        git_ref(3, "refs/heads/release", "release", RefKind::Head, false),
        git_ref(900, "refs/tags/v1.0", "v1.0", RefKind::Tag, false),
        git_ref(2, "refs/tags/v1.0^{}", "v1.0", RefKind::Tag, true),
    ];
    let branch = search(&mut e, &f, &request("release"));
    assert_eq!(branch.hits[0].object_id.as_str(), id(3));
    assert!(branch.hits[0].matched_by.contains(&SearchSignal::Exact));
    assert_eq!(
        search(&mut e, &f, &request("v1.0")).hits[0].object_id.as_str(),
        id(2)
    );
}

#[test]
fn ref_names_are_case_sensitive_like_git() {
    let (mut e, f) = setup(&history());
    *f.refs.borrow_mut() = vec![git_ref(3, "refs/heads/Release", "Release", RefKind::Head, false)];
    let response = search(&mut e, &f, &request("release"));
    assert!(!response
        .hits
        .iter()
        .any(|h| h.matched_by.contains(&SearchSignal::Exact)));
}

#[test]
fn filters_still_apply_to_an_exact_hit() {
    let (mut e, f) = setup(&history());
    let response = search(&mut e, &f, &request(&format!("{} author:ana", id(5))));
    assert!(!response.hits.iter().any(|h| h.object_id.as_str() == id(5)));
}

#[test]
fn refs_are_listed_once_until_the_next_history_change() {
    let (mut e, f) = setup(&history());
    search(&mut e, &f, &request("release"));
    search(&mut e, &f, &request("release"));
    assert_eq!(
        f.calls
            .borrow()
            .iter()
            .filter(|c| matches!(c, Call::Refs))
            .count(),
        1
    );
    e.note_history_change();
    search(&mut e, &f, &request("release"));
    assert_eq!(
        f.calls
            .borrow()
            .iter()
            .filter(|c| matches!(c, Call::Refs))
            .count(),
        2
    );
}

// ------------------------------------------------------------------------------------------------ semantic

fn semantic_history() -> Vec<Spec> {
    vec![
        spec("feat: add dark theme toggle").author("Ana Silva"),
        spec("Revert \"feat: add quick filter bar\"").author("Bo Li"),
        spec("fix: sanitize commit messages before rendering them")
            .body("A crafted message could inject markup (XSS).")
            .author("Dana Cruz"),
        spec("perf: cache the graph layout between pages").author("Chen Wei"),
    ]
}

fn sem(query: &str) -> SearchRequest {
    SearchRequest {
        semantic: true,
        ..request(query)
    }
}

#[test]
fn finds_a_commit_that_says_the_same_thing_in_other_words() {
    let (mut e, f) = setup(&semantic_history());
    assert!(subjects(&mut e, &f, &request("undo previous work")).is_empty());
    let response = search(&mut e, &f, &sem("undo last change"));
    assert_eq!(response.hits[0].subject, "Revert \"feat: add quick filter bar\"");
    assert_eq!(response.hits[0].matched_by, [SearchSignal::Semantic]);
    assert!(
        response.hits[0]
            .signals
            .get(&SearchSignal::Semantic)
            .unwrap()
            .score
            > 0.2
    );
}

#[test]
fn no_vectors_exist_until_semantic_search_is_asked_for() {
    let (mut e, f) = setup(&semantic_history());
    let lexical = search(&mut e, &f, &request("theme"));
    assert_eq!(lexical.status.semantic_model_id, None);
    assert_eq!(lexical.status.semantic_coverage, 0.0);
    let hybrid = search(&mut e, &f, &sem("theme"));
    assert_eq!(
        hybrid.status.semantic_model_id.as_deref(),
        Some("local:hash-concept-v1")
    );
    assert_eq!(hybrid.status.semantic_coverage, 1.0);
}

#[test]
fn semantic_hits_join_lexical_ones_as_a_union() {
    let (mut e, f) = setup(&semantic_history());
    let response = search(&mut e, &f, &sem("faster layout"));
    let hit = response
        .hits
        .iter()
        .find(|h| h.subject.starts_with("perf:"))
        .unwrap();
    assert!(
        hit.matched_by.contains(&SearchSignal::Lexical) && hit.matched_by.contains(&SearchSignal::Semantic)
    );
}

#[test]
fn operators_exclusions_and_phrases_apply_to_the_semantic_signal_too() {
    let (mut e, f) = setup(&semantic_history());
    let revert = "Revert \"feat: add quick filter bar\"".to_owned();
    assert!(!subjects(&mut e, &f, &sem("undo previous work author:ana")).contains(&revert));
    assert!(!subjects(&mut e, &f, &sem("undo previous work -filter")).contains(&revert));
    assert_eq!(subjects(&mut e, &f, &sem("\"quick filter\" undo")), [revert]);
    assert!(subjects(&mut e, &f, &sem("\"slow filter\" undo")).is_empty());
}

#[test]
fn a_new_commit_gets_a_vector_and_is_found_by_meaning() {
    let (mut e, f) = setup(&semantic_history());
    search(&mut e, &f, &sem("theme"));
    f.push(&spec("Revert \"feat: add the new sidebar\""));
    e.note_history_change();
    let response = search(&mut e, &f, &sem("undo last change"));
    assert_eq!(
        response.status.semantic_coverage, 1.0,
        "the new commit was embedded too"
    );
    assert!(response
        .hits
        .iter()
        .any(|h| h.subject == "Revert \"feat: add the new sidebar\""));
}

// ------------------------------------------------------------------------------------------------ index lifecycle

#[test]
fn the_history_is_read_once_however_many_searches_follow() {
    let (mut e, f) = setup(&history());
    for q in ["retry", "theme", "readme"] {
        search(&mut e, &f, &request(q));
    }
    assert_eq!(f.windows().len(), 1);
}

#[test]
fn only_the_new_commits_are_read_after_a_history_change() {
    let (mut e, f) = setup(&history());
    search(&mut e, &f, &request("retry"));
    let added = f.push(&spec("feat: zebra stripes in the grid"));
    e.note_history_change();
    assert_eq!(
        subjects(&mut e, &f, &request("zebra")),
        ["feat: zebra stripes in the grid"]
    );
    assert_eq!(f.id_reads().last().unwrap(), &[added]);
    assert_eq!(f.windows().len(), 1, "no second window read");
}

#[test]
fn commits_that_left_the_history_leave_the_index() {
    let (mut e, f) = setup(&history());
    assert_eq!(
        subjects(&mut e, &f, &request("theme")),
        ["feat: add dark theme toggle"]
    );
    f.remove(6);
    e.note_history_change();
    assert!(subjects(&mut e, &f, &request("theme")).is_empty());
}

#[test]
fn a_working_tree_or_config_change_rereads_nothing() {
    // The caller does not tell the engine about those reasons, so nothing is stale.
    let (mut e, f) = setup(&history());
    search(&mut e, &f, &request("retry"));
    let (reads, lists) = (f.reads(), f.lists());
    search(&mut e, &f, &request("retry"));
    assert_eq!((f.reads(), f.lists()), (reads, lists));
}

#[test]
fn a_change_that_added_many_commits_rereads_the_whole_window() {
    let (mut e, f) = setup(&history());
    search(&mut e, &f, &request("retry"));
    for i in 0..=SEARCH_INCREMENTAL_MAX_MISSING {
        f.push(&spec(&format!("bulk commit {i}")));
    }
    e.note_history_change();
    search(&mut e, &f, &request("bulk"));
    assert_eq!(f.windows().len(), 2);
    assert!(f.id_reads().is_empty());
}

#[test]
fn the_scopes_are_kept_apart() {
    let (mut e, f) = setup(&history());
    search(&mut e, &f, &request("retry"));
    search(
        &mut e,
        &f,
        &SearchRequest {
            scope: SearchScope::AllBranches,
            ..request("retry")
        },
    );
    let all: Vec<bool> = f
        .windows()
        .iter()
        .map(|c| matches!(c, Call::Window { all: true, .. }))
        .collect();
    assert_eq!(all, [false, true]);
}

#[test]
fn a_long_history_indexes_only_the_newest_window_and_says_so() {
    let f = Fake::with(&history());
    let mut e = SearchEngine::new(3);
    let response = search(&mut e, &f, &request("retry"));
    assert_eq!(response.status.indexed_commits, 3);
    assert!(response.status.is_window_truncated);
    assert_eq!(response.status.window_limit, 3);
    assert!(response.notices.contains(&SearchNotice {
        kind: SearchNoticeKind::WindowTruncated,
        detail: None
    }));
    assert!(
        subjects(&mut e, &f, &request("initial")).is_empty(),
        "the oldest commit is outside the window"
    );
}

#[test]
fn an_unborn_branch_is_an_empty_history_and_is_never_streamed() {
    let f = Fake::default();
    *f.unborn.borrow_mut() = true;
    let mut e = SearchEngine::default();
    let response = search(&mut e, &f, &request("anything"));
    assert!(response.hits.is_empty());
    assert_eq!(response.status.indexed_commits, 0);
    assert_eq!(f.reads(), 0);
}

#[test]
fn a_single_real_commit_is_indexed() {
    let (mut e, f) = setup(&[spec("real commit")]);
    assert_eq!(search(&mut e, &f, &request("real")).status.indexed_commits, 1);
}

// ------------------------------------------------------------------------------------------------ request handling

#[test]
fn an_empty_query_answers_without_touching_git() {
    let (mut e, f) = setup(&history());
    let response = search(&mut e, &f, &request("   "));
    assert!(response.hits.is_empty());
    assert!(f.calls.borrow().is_empty());
}

#[test]
fn at_most_limit_hits_are_returned_but_the_pool_is_reported_whole() {
    let specs: Vec<Spec> = (0..30).map(|i| spec(&format!("retry attempt {i}"))).collect();
    let (mut e, f) = setup(&specs);
    let response = search(
        &mut e,
        &f,
        &SearchRequest {
            limit: Some(5),
            ..request("retry")
        },
    );
    assert_eq!(response.hits.len(), 5);
    assert_eq!(response.pool_size, 30);
}

#[test]
fn a_signal_never_proposes_more_than_the_fixed_pool() {
    let specs: Vec<Spec> = (0..SEARCH_CANDIDATE_LIMIT + 100)
        .map(|i| spec(&format!("retry attempt {i}")))
        .collect();
    let (mut e, f) = setup(&specs);
    let response = search(
        &mut e,
        &f,
        &SearchRequest {
            limit: Some(SEARCH_MAX_RESULTS),
            ..request("retry")
        },
    );
    assert_eq!(response.pool_size as usize, SEARCH_CANDIDATE_LIMIT);
}

#[test]
fn the_limit_is_clamped_to_the_named_maximum_and_to_at_least_one() {
    let specs: Vec<Spec> = (0..SEARCH_MAX_RESULTS as usize + 40)
        .map(|i| spec(&format!("retry attempt {i}")))
        .collect();
    let (mut e, f) = setup(&specs);
    let big = search(
        &mut e,
        &f,
        &SearchRequest {
            limit: Some(10_000),
            ..request("retry")
        },
    );
    assert_eq!(big.hits.len(), SEARCH_MAX_RESULTS as usize);
    let zero = search(
        &mut e,
        &f,
        &SearchRequest {
            limit: Some(0),
            ..request("retry")
        },
    );
    assert_eq!(zero.hits.len(), 1);
}

#[test]
fn a_search_cancelled_while_the_index_is_built_stops_and_the_next_one_completes() {
    let (mut e, f) = setup(&history());
    let polled = Cell::new(0);
    let cancel_after_first_batch = || {
        polled.set(polled.get() + 1);
        polled.get() >= 1
    };
    assert_eq!(
        e.search(&request("retry"), &f, &cancel_after_first_batch)
            .unwrap_err(),
        Stop::Cancelled
    );
    assert_eq!(
        e.indexed(SearchScope::CurrentBranch),
        0,
        "a half-built fresh index is not kept"
    );
    let again = search(&mut e, &f, &request("retry"));
    assert!(!again.hits.is_empty());
    assert_eq!(again.status.indexed_commits, 6);
}

#[test]
fn a_cancelled_refresh_keeps_the_index_and_the_next_search_finishes_it() {
    let (mut e, f) = setup(&history());
    search(&mut e, &f, &request("retry"));
    f.push(&spec("feat: zebra stripes in the grid"));
    e.note_history_change();
    assert_eq!(
        e.search(&request("zebra"), &f, &|| true).unwrap_err(),
        Stop::Cancelled
    );
    assert_eq!(
        subjects(&mut e, &f, &request("zebra")),
        ["feat: zebra stripes in the grid"]
    );
}

#[test]
fn a_cancel_at_the_last_check_drops_the_answer_but_keeps_the_index() {
    let (mut e, f) = setup(&history());
    // How many times a full search polls for a cancel.
    let polls = Cell::new(0usize);
    let mut baseline = SearchEngine::default();
    baseline
        .search(&request("retry"), &f, &|| {
            polls.set(polls.get() + 1);
            false
        })
        .unwrap();
    let total = polls.get();
    assert!(
        total >= 3,
        "polled while reading, before the filter and before fusing: {total}"
    );
    // Cancelled exactly at the last poll: the index was built, the answer is not wanted.
    let calls = Cell::new(0usize);
    let last = || {
        calls.set(calls.get() + 1);
        calls.get() == total
    };
    assert_eq!(
        e.search(&request("retry"), &f, &last).unwrap_err(),
        Stop::Cancelled
    );
    assert_eq!(e.indexed(SearchScope::CurrentBranch), 6);
}

// ------------------------------------------------------------------------------------------------ releaseIndex

#[test]
fn releasing_the_index_keeps_the_engine_usable_with_the_same_hits() {
    let (mut e, f) = setup(&history());
    let before = subjects(&mut e, &f, &request("theme"));
    let reads = f.reads();
    e.release_index();
    assert_eq!(e.indexed(SearchScope::CurrentBranch), 0);
    assert_eq!(subjects(&mut e, &f, &request("theme")), before);
    assert!(f.reads() > reads, "the index was built again");
}

#[test]
fn after_a_release_a_later_history_change_still_brings_new_commits_in() {
    let (mut e, f) = setup(&history());
    search(&mut e, &f, &request("retry"));
    e.release_index();
    f.push(&spec("feat: zebra stripes in the grid"));
    e.note_history_change();
    assert_eq!(
        subjects(&mut e, &f, &request("zebra")),
        ["feat: zebra stripes in the grid"]
    );
}

#[test]
fn release_can_be_called_before_anything_was_built_and_twice() {
    let (mut e, f) = setup(&history());
    e.release_index();
    e.release_index();
    assert!(!subjects(&mut e, &f, &request("retry")).is_empty());
}

#[test]
fn sync_applies_each_counter_once() {
    let (mut e, f) = setup(&history());
    search(&mut e, &f, &request("retry"));
    e.sync(0, 0);
    search(&mut e, &f, &request("retry"));
    assert_eq!(f.reads(), 1, "nothing happened");
    e.sync(1, 0);
    e.sync(1, 0);
    search(&mut e, &f, &request("retry"));
    search(&mut e, &f, &request("retry"));
    // One change: one refresh (nothing new, so no read), not one per call.
    assert_eq!(f.lists(), 2);
    e.sync(1, 1);
    assert_eq!(e.indexed(SearchScope::CurrentBranch), 0);
    e.sync(1, 1);
    search(&mut e, &f, &request("retry"));
    assert_eq!(e.indexed(SearchScope::CurrentBranch), 6);
}

// ------------------------------------------------------------------------------------------------ compaction

fn words_history(count: usize) -> Vec<Spec> {
    let words = ["alpha", "bravo", "charlie", "delta", "echo"];
    (0..count)
        .map(|i| {
            spec(&format!("feat: {} change number{i}", words[i % 5]))
                .author("Ana Silva")
                .time(1_700_000_000 + (count - i) as i64)
        })
        .collect()
}

#[test]
fn compaction_renumbers_when_over_a_quarter_are_holes_and_hits_stay_the_same() {
    let (mut e, f) = setup(&words_history(20));
    let before = search(&mut e, &f, &request("alpha"));
    assert_eq!(e.ordinals(SearchScope::CurrentBranch), 20);
    // A rebase drops 8 of 20 commits (40%).
    for n in (2..=16).step_by(2) {
        f.remove(n);
    }
    e.note_history_change();
    let after = search(&mut e, &f, &request("alpha"));
    assert_eq!(e.ordinals(SearchScope::CurrentBranch), 12, "no holes left");
    assert_eq!(e.indexed(SearchScope::CurrentBranch), 12);
    let survivors: Vec<_> = before
        .hits
        .iter()
        .filter(|h| after.hits.iter().any(|a| a.object_id == h.object_id))
        .map(|h| h.object_id.clone())
        .collect();
    assert_eq!(
        after.hits.iter().map(|h| h.object_id.clone()).collect::<Vec<_>>(),
        survivors
    );
    assert!(!after.hits.is_empty());
}

#[test]
fn compaction_gives_the_results_of_an_index_that_never_saw_the_removed_commits() {
    let (mut e, f) = setup(&words_history(20));
    search(&mut e, &f, &request("alpha"));
    for n in (2..=16).step_by(2) {
        f.remove(n);
    }
    e.note_history_change();
    let compacted = subjects(&mut e, &f, &request("change delta"));
    let kept: Vec<Spec> = words_history(20)
        .into_iter()
        .enumerate()
        .filter(|(i, _)| {
            let n = 20 - i;
            !((2..=16).contains(&n) && n % 2 == 0)
        })
        .map(|(_, s)| s)
        .collect();
    let (mut fresh_engine, fresh) = setup(&kept);
    assert_eq!(
        compacted,
        subjects(&mut fresh_engine, &fresh, &request("change delta"))
    );
}

#[test]
fn no_compaction_below_the_ratio() {
    let (mut e, f) = setup(&words_history(20));
    search(&mut e, &f, &request("alpha"));
    for n in [3, 7, 11, 15] {
        f.remove(n);
    }
    e.note_history_change();
    search(&mut e, &f, &request("alpha"));
    assert_eq!(e.ordinals(SearchScope::CurrentBranch), 20);
    assert_eq!(e.indexed(SearchScope::CurrentBranch), 16);
}

#[test]
fn compaction_keeps_the_vectors_of_the_survivors_on_their_new_ordinals() {
    // The revert is the OLDEST commit, so every commit removed before it shifts its ordinal.
    let mut specs: Vec<Spec> = (0..11)
        .map(|i| spec(&format!("chore: bump dependency number{i}")).author("Ana Silva"))
        .collect();
    specs.push(spec("Revert \"feat: add quick filter bar\"").author("Bo Li"));
    let (mut e, f) = setup(&specs);
    let revert_score = |r: &SearchResponse| {
        r.hits
            .iter()
            .find(|h| h.subject.starts_with("Revert"))
            .and_then(|h| h.signals.get(&SearchSignal::Semantic))
            .map(|s| s.score)
    };
    let before = revert_score(&search(&mut e, &f, &sem("undo last change"))).unwrap();
    assert!(before > 0.0);
    for n in [12, 11, 10, 9, 8] {
        f.remove(n);
    }
    e.note_history_change();
    let after = search(&mut e, &f, &sem("undo last change"));
    assert_eq!(e.ordinals(SearchScope::CurrentBranch), 7);
    assert_eq!(
        revert_score(&after),
        Some(before),
        "its vector moved with it: the very same score"
    );
}

// ------------------------------------------------------------------------------------------------ boundaries

/// A history that hands every batch twice (a commit reachable from two refs).
struct Twice<'a>(&'a Fake);

impl gx_feature_search::History for Twice<'_> {
    fn live_ids(&self, all: bool, max: usize, paths: &[String]) -> Result<Vec<String>, String> {
        self.0.live_ids(all, max, paths)
    }
    fn read_window(
        &self,
        all: bool,
        max: usize,
        sink: &mut dyn FnMut(Vec<gx_git_model::GitRevision>) -> bool,
    ) -> Result<(), String> {
        self.0.read_window(all, max, &mut |batch| {
            let again = batch.clone();
            sink(batch) && sink(again)
        })
    }
    fn read_ids(
        &self,
        ids: &[String],
        sink: &mut dyn FnMut(Vec<gx_git_model::GitRevision>) -> bool,
    ) -> Result<(), String> {
        self.0.read_ids(ids, sink)
    }
    fn refs(&self) -> Result<Vec<gx_git_model::GitRef>, String> {
        self.0.refs()
    }
}

#[test]
fn a_commit_reachable_twice_is_one_document() {
    let f = Fake::with(&history());
    let mut e = SearchEngine::default();
    e.search(&request("retry"), &Twice(&f), &never).unwrap();
    assert_eq!(
        (
            e.indexed(SearchScope::CurrentBranch),
            e.ordinals(SearchScope::CurrentBranch)
        ),
        (6, 6)
    );
}

#[test]
fn a_history_that_exactly_fits_the_window_is_not_truncated() {
    let f = Fake::with(&history());
    let mut e = SearchEngine::new(6);
    let response = search(&mut e, &f, &request("retry"));
    assert!(!response.status.is_window_truncated);
    assert!(!response
        .notices
        .iter()
        .any(|n| n.kind == SearchNoticeKind::WindowTruncated));
    let mut e = SearchEngine::new(5);
    assert!(search(&mut e, &f, &request("retry")).status.is_window_truncated);
}

#[test]
fn a_cancelled_whole_window_reread_keeps_the_index_that_was_there() {
    let (mut e, f) = setup(&history());
    search(&mut e, &f, &request("retry"));
    for i in 0..=SEARCH_INCREMENTAL_MAX_MISSING {
        f.push(&spec(&format!("bulk commit {i}")));
    }
    e.note_history_change();
    assert_eq!(
        e.search(&request("bulk"), &f, &|| true).unwrap_err(),
        Stop::Cancelled
    );
    assert_eq!(
        e.indexed(SearchScope::CurrentBranch),
        6,
        "the old index stays usable"
    );
    assert!(subjects(&mut e, &f, &request("bulk")).len() > 1);
}

#[test]
fn since_and_until_include_their_exact_boundary_seconds() {
    let parsed = gx_search::parse_search_query("feat since:2026-01-15 until:2026-01-15");
    let (since, until) = (
        parsed.filters.since_unix.unwrap(),
        parsed.filters.until_unix.unwrap(),
    );
    let specs = [
        spec("feat: at the start").time(since),
        spec("feat: at the end").time(until),
        spec("feat: one second before").time(since - 1),
        spec("feat: one second after").time(until + 1),
    ];
    let (mut e, f) = setup(&specs);
    let mut found = subjects(&mut e, &f, &request("feat since:2026-01-15 until:2026-01-15"));
    found.sort();
    assert_eq!(found, ["feat: at the end", "feat: at the start"]);
}
