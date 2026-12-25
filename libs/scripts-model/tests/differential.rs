// Integration-test file: failing loudly is the intended behaviour, so the product-code lints against
// unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Differential test (P2-04): replays what the REAL `$SRC` scripts code produced (`fixtures/scripts/cases.json`, made by
//! `fixtures/scripts/export.ts`): argument splitting, token substitution, execution plans and script-file decoding.

use gx_scripts_model::{
    answer_with_default, build_script_execution_plan, encode_script_definitions, is_cancellable_script_event,
    parse_script_definitions, split_script_arguments, substitute_script_tokens, ScriptContext,
    ScriptDefinition, ScriptEvent, ScriptRevisionContext,
};
use serde_json::Value;

fn load() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/scripts/cases.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn text(json: &Value, key: &str) -> String {
    json[key].as_str().unwrap().to_string()
}

fn opt(json: &Value, key: &str) -> Option<String> {
    json.get(key).and_then(Value::as_str).map(str::to_string)
}

fn revision_of(json: &Value) -> ScriptRevisionContext {
    ScriptRevisionContext {
        hash: text(json, "hash"),
        tag: opt(json, "tag"),
        branch: opt(json, "branch"),
        local_branch: opt(json, "localBranch"),
        remote_branch: opt(json, "remoteBranch"),
        remote_branch_name: opt(json, "remoteBranchName"),
        remote: opt(json, "remote"),
        remote_url: opt(json, "remoteUrl"),
        remote_path_from_url: opt(json, "remotePathFromUrl"),
        subject: text(json, "subject"),
        message: text(json, "message"),
        author: text(json, "author"),
        committer: text(json, "committer"),
        author_date: text(json, "authorDate"),
        commit_date: text(json, "commitDate"),
    }
}

fn strings(json: Option<&Value>) -> Vec<String> {
    json.map(|v| {
        v.as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap().to_string())
            .collect()
    })
    .unwrap_or_default()
}

fn context_of(json: &Value) -> ScriptContext {
    ScriptContext {
        selected: json.get("selected").map(revision_of),
        selected_hashes: strings(json.get("selectedHashes")),
        current: json.get("current").map(revision_of),
        working_dir: text(json, "workingDir"),
        repo_name: text(json, "repoName"),
        user_files: strings(json.get("userFiles")),
        plugin_name: opt(json, "pluginName"),
    }
}

/// The exporter's prompt: `<label|default>`.
fn fixed_answer(label: &str, default: &str) -> String {
    format!("<{label}|{default}>")
}

#[test]
fn scripts_differential_argument_splitting_equals_src() {
    let cases = load();
    let splits = cases["splits"].as_array().unwrap();
    assert!(splits.len() >= 300);
    for case in splits {
        let input = case["text"].as_str().unwrap();
        let expected: Vec<String> = strings(Some(&case["args"]));
        assert_eq!(split_script_arguments(input), expected, "{input:?}");
    }
}

#[test]
fn scripts_differential_token_substitution_equals_src() {
    let cases = load();
    let (mut changed, mut prompted) = (0, 0);
    for case in cases["substitutions"].as_array().unwrap() {
        let template = case["template"].as_str().unwrap();
        let ctx = context_of(&case["context"]);
        let with_prompt = case["prompt"].as_bool().unwrap();
        let got = if with_prompt {
            substitute_script_tokens(template, &ctx, &mut fixed_answer)
        } else {
            substitute_script_tokens(template, &ctx, &mut answer_with_default)
        };
        assert_eq!(got, case["result"].as_str().unwrap(), "{template:?}");
        changed += usize::from(got != template);
        prompted += usize::from(with_prompt && got.contains('|'));
    }
    // The fixture must really substitute things, and really prompt.
    assert!(changed > 400 && prompted > 20, "{changed} {prompted}");
}

#[test]
fn scripts_differential_execution_plans_equal_src() {
    let cases = load();
    let (mut equal, mut guarded) = (0, 0);
    for case in cases["plans"].as_array().unwrap() {
        let script = ScriptDefinition {
            id: "1".into(),
            name: "n".into(),
            command: text(&case["script"], "command"),
            arguments: text(&case["script"], "arguments"),
            event: None,
            enabled: true,
            ask_confirmation: true,
            run_in_background: false,
            extra: serde_json::Map::new(),
        };
        let plan = build_script_execution_plan(&script, &context_of(&case["context"]), &mut fixed_answer);
        assert_eq!(plan.command, text(&case["plan"], "command"), "{case}");
        assert_eq!(plan.cwd, text(&case["plan"], "cwd"), "{case}");
        // Intended difference (owner, 2026-12-25): a commit's text never ends an argument. Where `$SRC` let it, the arguments must be
        // those of the same script run on a commit without a space or a quote.
        let expected = strings(Some(&case["plan"]["args"]));
        if plan.args == expected {
            equal += 1;
        } else {
            assert_eq!(
                plan.args,
                args_of_a_plain_commit(&script, &case["context"]),
                "{case}"
            );
            guarded += 1;
        }
    }
    // The fixture must hold both kinds, and the difference must stay the exception.
    assert!(guarded > 0 && equal > guarded, "{equal} {guarded}");
}

/// The arguments of `script` when every text of the commits is one plain word, with the texts put back into the split result.
fn args_of_a_plain_commit(script: &ScriptDefinition, context: &Value) -> Vec<String> {
    let mut plain = context.clone();
    let mut words: Vec<(String, String)> = Vec::new();
    for commit in ["selected", "current"] {
        let Some(fields) = plain.get_mut(commit).and_then(Value::as_object_mut) else {
            continue;
        };
        for value in fields.values_mut() {
            let original = value.as_str().unwrap().to_owned();
            // An empty text stays empty: it adds nothing to an argument.
            if !original.is_empty() {
                let word = format!("\u{ab}{}\u{bb}", words.len());
                *value = Value::from(word.clone());
                words.push((word, original));
            }
        }
    }
    let plan = build_script_execution_plan(script, &context_of(&plain), &mut fixed_answer);
    plan.args
        .iter()
        .map(|arg| {
            words
                .iter()
                .fold(arg.clone(), |arg, (word, text)| arg.replace(word, text))
        })
        .collect()
}

#[test]
fn scripts_differential_script_file_decoding_and_events_equal_src() {
    let cases = load();
    let (mut valid, mut dropped) = (0, 0);
    for case in cases["parses"].as_array().unwrap() {
        let input = case["text"].as_str();
        let got = parse_script_definitions(input);
        if case["parsed"] == "throws" {
            assert!(got.is_err(), "{input:?}");
            continue;
        }
        let file = got.unwrap();
        let expected = case["parsed"].as_array().unwrap();
        if expected.is_empty() && !file.rejected.is_empty() {
            // `$SRC` drops the whole list when one entry is invalid; the port keeps the good entries and the bad ones.
            dropped += 1;
            continue;
        }
        // Same scripts, same encoding (compared as JSON: key order is not part of the contract).
        let ours: Value = serde_json::from_str(&encode_script_definitions(&file)).unwrap();
        let theirs: Value = serde_json::from_str(case["encoded"].as_str().unwrap()).unwrap();
        assert_eq!(ours, theirs, "{input:?}");
        assert!(file.rejected.is_empty(), "{input:?}");
        valid += usize::from(!file.scripts.is_empty());
    }
    assert!(valid >= 40 && dropped >= 8, "{valid} {dropped}");
    for case in cases["events"].as_array().unwrap() {
        let event = ScriptEvent::parse(case["event"].as_str().unwrap()).unwrap();
        assert_eq!(
            is_cancellable_script_event(event),
            case["cancellable"].as_bool().unwrap()
        );
    }
    assert_eq!(cases["events"].as_array().unwrap().len(), ScriptEvent::ALL.len());
}
