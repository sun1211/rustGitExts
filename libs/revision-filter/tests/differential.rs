// Integration-test file: failing loudly is the intended behaviour, so the product-code lints against
// unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Differential test (P2-02): replays what the REAL `$SRC` `buildLogOptionsFromFilter` / `buildTextPattern` produced
//! (`fixtures/revision-filter/cases.json`, made by `fixtures/revision-filter/export.ts`) and compares.

use gx_revision_filter::{
    build_log_options_from_filter, build_text_pattern, is_default_text_match, LogQuery, RevisionFilter,
    TextMatchOptions,
};
use serde_json::Value;

fn load() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/revision-filter/cases.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn strings(value: Option<&Value>) -> Option<Vec<String>> {
    value.map(|v| {
        v.as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap().to_string())
            .collect()
    })
}

fn filter_of(json: &Value) -> RevisionFilter {
    let text = |key: &str| json.get(key).map(|v| v.as_str().unwrap().to_string());
    let flag = |key: &str| json.get(key).map(|v| v.as_bool().unwrap());
    // JS numbers: whole epoch ms fit in f64 exactly (|ms| <= 8.64e15 < 2^53).
    let ms = |key: &str| json.get(key).map(|v| v.as_f64().unwrap() as i64);
    RevisionFilter {
        revisions: strings(json.get("revisions")),
        all_branches: flag("allBranches"),
        paths: strings(json.get("paths")),
        follow: flag("follow"),
        author: text("author"),
        committer: text("committer"),
        message_pattern: text("messagePattern"),
        diff_contains_pattern: text("diffContainsPattern"),
        ignore_case: flag("ignoreCase"),
        extended_regexp: flag("extendedRegexp"),
        since_unix_ms: ms("sinceMs"),
        until_unix_ms: ms("untilMs"),
        first_parent_only: flag("firstParentOnly"),
        show_merges: flag("showMerges"),
        max_count: json.get("maxCount").map(|v| v.as_u64().unwrap()),
        preview_bodies: None,
    }
}

fn expected_query(json: &Value) -> LogQuery {
    LogQuery {
        extra_args: strings(json.get("extraArgs")).unwrap(),
        topo_order: json["topoOrder"].as_bool().unwrap(),
        first_parent_only: json.get("firstParentOnly").map(|v| v.as_bool().unwrap()),
        max_count: json.get("maxCount").map(|v| v.as_u64().unwrap()),
        paths: strings(json.get("paths")),
        follow: json.get("follow").map(|v| v.as_bool().unwrap()),
    }
}

#[test]
fn revision_filter_differential_log_options_equal_src() {
    let cases = load();
    let filters = cases["filters"].as_array().unwrap();
    assert!(filters.len() >= 300);
    let mut with_dates = 0;
    for (index, case) in filters.iter().enumerate() {
        let got = build_log_options_from_filter(&filter_of(&case["filter"]));
        assert_eq!(
            got,
            expected_query(&case["options"]),
            "case {index}: {}",
            case["filter"]
        );
        if case["filter"].get("sinceMs").is_some() || case["filter"].get("untilMs").is_some() {
            with_dates += 1;
        }
    }
    // The fixture must really exercise dates (otherwise the date formatter is untested).
    assert!(with_dates > 100, "{with_dates}");
}

#[test]
fn revision_filter_differential_text_patterns_equal_src() {
    let cases = load();
    let patterns = cases["patterns"].as_array().unwrap();
    assert!(patterns.len() >= 100);
    for case in patterns {
        let options = TextMatchOptions {
            match_case: case["options"]["matchCase"].as_bool().unwrap(),
            whole_word: case["options"]["wholeWord"].as_bool().unwrap(),
            regex: case["options"]["regex"].as_bool().unwrap(),
        };
        let text = case["text"].as_str().unwrap();
        assert_eq!(
            build_text_pattern(text, &options),
            case["pattern"].as_str().unwrap(),
            "{case}"
        );
        assert_eq!(
            is_default_text_match(&options),
            case["isDefault"].as_bool().unwrap(),
            "{case}"
        );
    }
}
