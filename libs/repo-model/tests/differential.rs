// Integration-test file: failing loudly is the intended behaviour, so the product-code lints against
// unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Differential test (P2-06): replays what the REAL `$SRC` repo-model code produced (`fixtures/repo-model/cases.json`,
//! made by `fixtures/repo-model/export.ts`): repo ids, create-repository targets, history decode/encode and every
//! mutator, rebase todo text, structural equality and change reasons.

use gx_repo_model::history::*;
use gx_repo_model::reasons::*;
use gx_repo_model::rebase_todo::*;
use gx_repo_model::repo_id::*;
use gx_repo_model::repository_target::*;
use gx_repo_model::same_data::is_same_data;
use serde_json::{Number, Value};

fn load() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/repo-model/cases.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn text(json: &Value, key: &str) -> String {
    json[key].as_str().unwrap().to_owned()
}

/// Both JSON texts parsed, so key order and number spelling do not matter but every value does.
fn assert_json_eq(actual: &str, expected: &str, what: &str) {
    let canon = |raw: &str| -> Value { serde_json::from_str(raw).unwrap() };
    assert_eq!(canon(actual), canon(expected), "{what}");
}

fn problem_name(problem: Option<RepositoryTargetProblem>) -> Value {
    match problem {
        None => Value::Null,
        Some(RepositoryTargetProblem::NoLocation) => "no-location".into(),
        Some(RepositoryTargetProblem::NoName) => "no-name".into(),
        Some(RepositoryTargetProblem::InvalidName) => "invalid-name".into(),
    }
}

#[test]
fn repo_ids_match_src() {
    let cases = load();
    for case in cases["ids"].as_array().unwrap() {
        let value = text(case, "value");
        assert_eq!(
            normalize_repo_id(&value),
            text(case, "normalized"),
            "normalize {value:?}"
        );
    }
    for case in cases["idPairs"].as_array().unwrap() {
        let (a, b) = (text(case, "a"), text(case, "b"));
        assert_eq!(
            is_same_repo_id(&a, &b),
            case["same"].as_bool().unwrap(),
            "same {a:?} {b:?}"
        );
    }
}

#[test]
fn targets_match_src() {
    let cases = load();
    let list = cases["targets"].as_array().unwrap();
    assert!(list.len() >= 500);
    for case in list {
        let location = text(case, "location");
        let typed = case.get("typedName").and_then(Value::as_str).map(str::to_owned);
        assert_eq!(
            folder_name_of(&location),
            text(case, "folderName"),
            "folderNameOf {location:?}"
        );
        assert_eq!(
            join_folder_path(&location, typed.as_deref().unwrap_or("")),
            text(case, "joined"),
            "join {location:?} {typed:?}"
        );
        let name_input = typed.as_deref().unwrap_or(&location);
        assert_eq!(
            problem_name(get_repository_name_problem(name_input)),
            case["nameProblem"],
            "problem {name_input:?}"
        );
        let target = resolve_repository_target(&location, typed.as_deref());
        let expected = &case["target"];
        assert_eq!(target.path, text(expected, "path"), "path {location:?} {typed:?}");
        assert_eq!(target.name, text(expected, "name"), "name {location:?} {typed:?}");
        let source = if target.name_source == NameSource::Typed {
            "typed"
        } else {
            "detected"
        };
        assert_eq!(source, text(expected, "nameSource"));
        assert_eq!(
            problem_name(target.problem),
            expected["problem"],
            "problem {location:?} {typed:?}"
        );
    }
}

#[test]
fn histories_match_src() {
    let cases = load();
    for case in cases["histories"].as_array().unwrap() {
        let stored = case["text"].as_str();
        let decoded = decode_repo_history(stored);
        let path = text(case, "path");
        let category = case["category"].as_str();
        let now = Number::from_f64(case["now"].as_f64().unwrap()).unwrap();
        // The fixture's `now` is an integer or a .25 float; keep integers integral like JS prints them
        let now = if now.as_f64().unwrap().fract() == 0.0 {
            Number::from(now.as_f64().unwrap() as i64)
        } else {
            now
        };
        let (from, to) = (text(case, "from"), text(case, "to"));
        let limit = case["limit"].as_u64().unwrap() as usize;
        let flag = case["flag"].as_bool().unwrap();
        let label = format!("{stored:?}");
        assert_json_eq(
            &encode_repo_history(&decoded),
            &text(case, "decoded"),
            &format!("decode {label}"),
        );
        assert_json_eq(
            &encode_repo_history(&record_repo_opened(&decoded, &path, now)),
            &text(case, "recorded"),
            &format!("record {label}"),
        );
        assert_json_eq(
            &encode_repo_history(&remove_repo_from_history(&decoded, &path)),
            &text(case, "removed"),
            &format!("remove {label}"),
        );
        assert_json_eq(
            &encode_repo_history(&set_repo_category(&decoded, &path, category)),
            &text(case, "categorised"),
            &format!("category {label}"),
        );
        assert_json_eq(
            &encode_repo_history(&rename_repo_category(&decoded, &from, &to)),
            &text(case, "renamed"),
            &format!("rename {label}"),
        );
        assert_json_eq(
            &encode_repo_history(&set_repo_favorite(&decoded, &path, flag)),
            &text(case, "favorited"),
            &format!("favorite {label}"),
        );
        // Order matters for the recent list, so compare the exact JSON arrays of paths and stamps
        let recent: Value =
            serde_json::from_str(&encode_repo_history(&get_recent_repos(&decoded, limit))).unwrap();
        let expected: Value = serde_json::from_str(&text(case, "recent")).unwrap();
        assert_eq!(recent, expected, "recent {label}");
    }
}

#[test]
fn rebase_todos_match_src() {
    let cases = load();
    for case in cases["todos"].as_array().unwrap() {
        let entries: Vec<RebaseTodoEntry> = serde_json::from_value(case["entries"].clone()).unwrap();
        let file = text(case, "file");
        assert_eq!(
            build_rebase_todo(&entries, |index| format!("{file}{index}")),
            text(case, "text"),
            "{entries:?}"
        );
        assert_eq!(
            validate_rebase_todo(&entries).map_or(Value::Null, Value::String),
            case["problem"],
            "{entries:?}"
        );
    }
}

#[test]
fn same_data_matches_src() {
    let cases = load();
    let list = cases["same"].as_array().unwrap();
    assert!(
        list.iter().any(|c| c["same"] == Value::Bool(true))
            && list.iter().any(|c| c["same"] == Value::Bool(false))
    );
    for case in list {
        assert_eq!(
            is_same_data(&case["a"], &case["b"]),
            case["same"].as_bool().unwrap(),
            "{} vs {}",
            case["a"],
            case["b"]
        );
    }
}

#[test]
fn reasons_match_src() {
    let cases = load();
    for case in cases["reasons"].as_array().unwrap() {
        let reason = to_repo_changed_reason(&case["input"]);
        let wire = reason.map_or(Value::Null, |r| serde_json::to_value(r).unwrap());
        assert_eq!(wire, case["reason"], "{}", case["input"]);
        if let Some(reason) = reason {
            assert_eq!(
                serde_json::to_value(dependency_of(reason)).unwrap(),
                case["dependency"]
            );
            assert_eq!(is_history_affecting(reason), case["history"].as_bool().unwrap());
        }
    }
}
