// Integration-test file: failing loudly is the intended behaviour, so the product-code lints against
// unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Differential test (P2-02): replays what the REAL `$SRC` `parseUnifiedDiff` / `countDiffChanges` /
//! `buildPartialPatch` produced for 400 seeded diffs (`fixtures/diff/cases.json`, made by `fixtures/diff/export.ts`).

use gx_diff_model::{
    build_partial_patch, count_diff_changes, parse_unified_diff, BuildPartialPatchOptions, ParsedDiff,
};
use serde_json::{json, Map, Value};
use std::collections::HashSet;

fn load() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/diff/cases.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The Rust model as the same JSON `$SRC` serialised (an absent value is an absent key, like `undefined`).
fn to_json(diff: &ParsedDiff) -> Value {
    let mut root = Map::new();
    if let Some(p) = &diff.old_path {
        root.insert("oldPath".into(), json!(p));
    }
    if let Some(p) = &diff.new_path {
        root.insert("newPath".into(), json!(p));
    }
    root.insert("isBinary".into(), json!(diff.is_binary));
    let hunks: Vec<Value> = diff
        .hunks
        .iter()
        .map(|h| {
            let lines: Vec<Value> = h
                .lines
                .iter()
                .map(|l| {
                    let mut o = Map::new();
                    o.insert("kind".into(), json!(l.kind.as_str()));
                    o.insert("content".into(), json!(l.content));
                    if let Some(n) = l.old_line_number {
                        o.insert("oldLineNumber".into(), json!(n));
                    }
                    if let Some(n) = l.new_line_number {
                        o.insert("newLineNumber".into(), json!(n));
                    }
                    Value::Object(o)
                })
                .collect();
            json!({
                "header": h.header, "oldStart": h.old_start, "oldCount": h.old_count,
                "newStart": h.new_start, "newCount": h.new_count, "lines": lines,
            })
        })
        .collect();
    root.insert("hunks".into(), Value::Array(hunks));
    Value::Object(root)
}

#[test]
fn diff_model_differential_parse_counts_and_patches_equal_src() {
    let cases = load();
    let cases = cases["cases"].as_array().unwrap();
    assert!(cases.len() >= 400);
    let (mut with_hunks, mut with_patch, mut with_none_patch, mut binary) = (0, 0, 0, 0);
    for (index, case) in cases.iter().enumerate() {
        let text = case["text"].as_str().unwrap();
        let diff = parse_unified_diff(text);
        assert_eq!(to_json(&diff), case["parsed"], "parse, case {index}: {text:?}");
        let counts = count_diff_changes(&diff);
        assert_eq!(
            json!({"added": counts.added, "removed": counts.removed}),
            case["counts"],
            "counts, case {index}"
        );
        for selection in case["selections"].as_array().unwrap() {
            let selected: HashSet<String> = selection["selected"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s.as_str().unwrap().to_string())
                .collect();
            let patch = build_partial_patch(
                &diff,
                &BuildPartialPatchOptions {
                    path: "fallback/path.txt",
                },
                &|h, l| selected.contains(&format!("{h}:{l}")),
            );
            let expected = selection["patch"].as_str().map(str::to_string);
            assert_eq!(patch, expected, "patch, case {index}: {text:?} / {selected:?}");
            if expected.is_some() {
                with_patch += 1;
            } else {
                with_none_patch += 1;
            }
        }
        with_hunks += usize::from(!diff.hunks.is_empty());
        binary += usize::from(diff.is_binary);
    }
    // The fixture must really cover hunks, binary diffs and both patch outcomes.
    assert!(
        with_hunks > 250 && binary > 0 && with_patch > 500 && with_none_patch > 100,
        "{with_hunks} {binary} {with_patch} {with_none_patch}"
    );
}
