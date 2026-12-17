//! Tests ported from `$SRC` `packages/core/test/features/{repo-history,repo-id,repository-target,repo-changed-reasons,
//! data,rebase-todo}` plus edge cases the originals leave out.
// Test code asserts with unwrap/expect/panic: a failure must stop the test with a message.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_repo_model::history::*;
use gx_repo_model::reasons::*;
use gx_repo_model::rebase_todo::*;
use gx_repo_model::repo_id::*;
use gx_repo_model::repository_target::*;
use gx_repo_model::same_data::is_same_data;
use serde_json::{json, Number, Value};

/// A JSON integer.
fn n(value: i64) -> Number {
    Number::from(value)
}

/// A bare entry (no category, no extras).
fn entry(path: &str, favorite: bool, at: i64) -> RepoHistoryEntry {
    RepoHistoryEntry {
        path: path.into(),
        is_favorite: favorite,
        last_opened_at: n(at),
        category: None,
        extra: Default::default(),
    }
}

// ---------------------------------------------------------------- repo-history (8 ported)

#[test]
fn history_record_adds_a_new_repo_to_the_front() {
    assert_eq!(
        record_repo_opened(&[], "/repo-a", n(100)),
        vec![entry("/repo-a", false, 100)]
    );
}

#[test]
fn history_record_moves_an_existing_repo_to_the_front_keeping_favorite() {
    let initial = vec![entry("/repo-a", true, 1), entry("/repo-b", false, 2)];
    let entries = record_repo_opened(&initial, "/repo-a", n(200));
    assert_eq!(entries[0], entry("/repo-a", true, 200));
    assert_eq!(entries.len(), 2);
}

#[test]
fn history_toggles_favorite_and_removes_by_path() {
    let entries = vec![entry("/a", false, 1)];
    assert!(set_repo_favorite(&entries, "/a", true)[0].is_favorite);
    assert!(remove_repo_from_history(&entries, "/a").is_empty());
}

#[test]
fn history_recent_sorts_favorites_first_then_newest_and_caps() {
    let entries = vec![
        entry("/old-fav", true, 1),
        entry("/newest", false, 300),
        entry("/new-fav", true, 200),
    ];
    let paths: Vec<String> = get_recent_repos(&entries, 2)
        .into_iter()
        .map(|e| e.path)
        .collect();
    assert_eq!(paths, ["/new-fav", "/old-fav"]);
}

#[test]
fn history_round_trips() {
    let entries = vec![entry("/a", true, 5)];
    assert_eq!(decode_repo_history(Some(&encode_repo_history(&entries))), entries);
}

#[test]
fn history_decode_gives_empty_for_missing_or_malformed_storage() {
    assert!(decode_repo_history(None).is_empty());
    assert!(decode_repo_history(Some("not json")).is_empty());
    assert!(decode_repo_history(Some("[1,2,3]")).is_empty());
}

#[test]
fn history_categories_set_rename_and_clear() {
    let base = vec![entry("/a", true, 1), entry("/b", false, 2)];
    let with = set_repo_category(&base, "/a", Some("Work"));
    assert_eq!(with[0].category.as_deref(), Some("Work"));
    assert_eq!(
        rename_repo_category(&with, "Work", "Job")[0].category.as_deref(),
        Some("Job")
    );
    assert_eq!(rename_repo_category(&with, "Work", "")[0], base[0]);
    assert_eq!(set_repo_category(&with, "/a", None)[0], base[0]);
}

#[test]
fn history_edge_invalid_elements_are_dropped_one_by_one() {
    // Each bad element is rejected on its own; the good neighbours survive in order
    let text = r#"[{"path":"/a","isFavorite":true,"lastOpenedAt":1},
        {"path":1,"isFavorite":true,"lastOpenedAt":1},
        {"path":"/b","isFavorite":"yes","lastOpenedAt":1},
        {"path":"/c","isFavorite":true,"lastOpenedAt":"1"},
        {"path":"/d","isFavorite":true,"lastOpenedAt":1,"category":null},
        {"path":"/e","isFavorite":true,"lastOpenedAt":1,"category":7},
        null, [], "x",
        {"path":"/f","isFavorite":false,"lastOpenedAt":2.5,"category":""}]"#;
    let decoded = decode_repo_history(Some(text));
    let paths: Vec<&str> = decoded.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(paths, ["/a", "/f"]);
    // An empty category is a valid category (only setRepoCategory treats it as "none")
    assert_eq!(decoded[1].category.as_deref(), Some(""));
}

#[test]
fn history_edge_unknown_keys_survive_a_favorite_toggle_but_not_a_rebuild() {
    // $SRC keeps unknown keys through `{...e, isFavorite}` and loses them when the entry is rebuilt
    let stored = r#"[{"path":"/a","isFavorite":false,"lastOpenedAt":1,"future":{"x":1}}]"#;
    let decoded = decode_repo_history(Some(stored));
    assert_eq!(decoded[0].extra.get("future"), Some(&json!({"x": 1})));
    assert!(set_repo_favorite(&decoded, "/a", true)[0]
        .extra
        .contains_key("future"));
    assert!(set_repo_category(&decoded, "/a", Some("W"))[0].extra.is_empty());
    assert!(record_repo_opened(&decoded, "/a", n(2))[0].extra.is_empty());
    // And they are written back out
    assert!(encode_repo_history(&decoded).contains("\"future\":{\"x\":1}"));
}

#[test]
fn history_edge_record_removes_every_duplicate_and_keeps_the_first_ones_favorite() {
    let entries = vec![entry("/a", false, 1), entry("/b", true, 2), entry("/a", true, 3)];
    let result = record_repo_opened(&entries, "/a", n(9));
    // The FIRST "/a" (not a favourite) decides; both old copies are gone
    assert_eq!(result, vec![entry("/a", false, 9), entry("/b", true, 2)]);
}

#[test]
fn history_edge_recent_is_stable_and_handles_limits() {
    let entries = vec![
        entry("/x", false, 5),
        entry("/y", false, 5),
        entry("/z", false, 5),
    ];
    let paths: Vec<String> = get_recent_repos(&entries, 10)
        .into_iter()
        .map(|e| e.path)
        .collect();
    assert_eq!(
        paths,
        ["/x", "/y", "/z"],
        "equal timestamps keep the stored order"
    );
    assert!(get_recent_repos(&entries, 0).is_empty());
}

#[test]
fn history_edge_float_timestamps_are_kept_as_written() {
    let decoded = decode_repo_history(Some(
        r#"[{"path":"/a","isFavorite":false,"lastOpenedAt":1700000000000.5}]"#,
    ));
    assert_eq!(
        encode_repo_history(&decoded),
        r#"[{"path":"/a","isFavorite":false,"lastOpenedAt":1700000000000.5}]"#
    );
}

#[test]
fn history_edge_empty_category_clears_and_unknown_path_changes_nothing() {
    let entries = vec![entry("/a", false, 1)];
    assert_eq!(set_repo_category(&entries, "/a", Some(""))[0].category, None);
    assert_eq!(set_repo_category(&entries, "/nope", Some("W")), entries);
    assert_eq!(set_repo_favorite(&entries, "/nope", true), entries);
}

// ---------------------------------------------------------------- repo-id (5 ported)

#[test]
fn id_normalize_drops_trailing_separators_of_either_kind() {
    assert_eq!(normalize_repo_id("/work/repo/"), "/work/repo");
    assert_eq!(normalize_repo_id("/work/repo//"), "/work/repo");
    assert_eq!(normalize_repo_id("C:\\work\\repo\\"), "C:\\work\\repo");
}

#[test]
fn id_normalize_keeps_a_path_without_one_and_the_roots() {
    assert_eq!(normalize_repo_id("/work/repo"), "/work/repo");
    assert_eq!(normalize_repo_id("/"), "/");
    assert_eq!(normalize_repo_id("C:\\"), "C:\\");
    assert_eq!(normalize_repo_id(""), "");
}

#[test]
fn id_same_matches_with_and_without_a_trailing_separator() {
    assert!(is_same_repo_id("/work/repo", "/work/repo/"));
}

#[test]
fn id_same_does_not_match_different_folders_or_a_prefix() {
    assert!(!is_same_repo_id("/work/repo", "/work/other"));
    assert!(!is_same_repo_id("/work/repo", "/work/repo2"));
}

#[test]
fn id_same_is_case_sensitive() {
    assert!(!is_same_repo_id("/Work/Repo", "/work/repo"));
}

#[test]
fn id_edge_roots_and_multibyte_names() {
    // "//" strips down to one separator; a drive root with two separators loses only the extra one
    assert_eq!(normalize_repo_id("//"), "/");
    assert_eq!(normalize_repo_id("C:\\\\"), "C:\\");
    assert_eq!(normalize_repo_id("C:/"), "C:/");
    // A non-ASCII name keeps every character
    assert_eq!(normalize_repo_id("/работа/репо/"), "/работа/репо");
    // "é:\" is three UTF-16 units with a colon in the middle, so it is a "drive root" like in $SRC
    assert_eq!(normalize_repo_id("é:\\"), "é:\\");
}

// ---------------------------------------------------------------- repository-target (19 ported)

fn target(location: &str, name: Option<&str>) -> RepositoryTarget {
    resolve_repository_target(location, name)
}

#[test]
fn target_folder_name_of_returns_last_segment_of_posix_and_windows_paths() {
    assert_eq!(folder_name_of("/work/app"), "app");
    assert_eq!(folder_name_of("C:\\work\\app"), "app");
    assert_eq!(folder_name_of("C:/work\\app"), "app");
}

#[test]
fn target_folder_name_of_ignores_trailing_separators_and_spaces() {
    assert_eq!(folder_name_of("/work/app/"), "app");
    assert_eq!(folder_name_of("  /work/app//  "), "app");
}

#[test]
fn target_folder_name_of_has_no_name_for_a_root_or_empty() {
    assert_eq!(folder_name_of("/"), "");
    assert_eq!(folder_name_of("C:\\"), "");
    assert_eq!(folder_name_of(""), "");
}

#[test]
fn target_folder_name_of_treats_a_bare_word_as_the_name() {
    assert_eq!(folder_name_of("my-app"), "my-app");
}

#[test]
fn target_join_uses_one_separator() {
    assert_eq!(join_folder_path("/work", "app"), "/work/app");
    assert_eq!(join_folder_path("/work/", "app"), "/work/app");
    assert_eq!(join_folder_path("/", "app"), "/app");
}

#[test]
fn target_join_keeps_the_backslash_style() {
    assert_eq!(join_folder_path("C:\\work", "app"), "C:\\work\\app");
    assert_eq!(join_folder_path("C:\\", "app"), "C:\\app");
    assert_eq!(join_folder_path("C:/work\\sub", "app"), "C:/work\\sub/app");
}

#[test]
fn target_join_returns_the_other_side_when_one_is_empty() {
    assert_eq!(join_folder_path("", "app"), "app");
    assert_eq!(join_folder_path("/work", ""), "/work");
}

#[test]
fn target_name_problem_accepts_ordinary_names() {
    for name in ["my-app", "my app 2", "central.git", ".github"] {
        assert_eq!(get_repository_name_problem(name), None, "{name}");
    }
}

#[test]
fn target_name_problem_asks_for_a_name_when_blank() {
    assert_eq!(
        get_repository_name_problem(""),
        Some(RepositoryTargetProblem::NoName)
    );
    assert_eq!(
        get_repository_name_problem("   "),
        Some(RepositoryTargetProblem::NoName)
    );
}

#[test]
fn target_name_problem_rejects_names_that_nest_escape_or_fail_on_windows() {
    for name in [
        "a/b", "a\\b", ".", "..", "app.", "a:b", "a*b", "a?b", "a\"b", "a<b", "a>b", "a|b", "a\u{7}b",
    ] {
        assert_eq!(
            get_repository_name_problem(name),
            Some(RepositoryTargetProblem::InvalidName),
            "{name}"
        );
    }
}

#[test]
fn target_detects_the_name_from_the_location() {
    let t = target("/work/drafts/my-app", None);
    assert_eq!(
        t,
        RepositoryTarget {
            path: "/work/drafts/my-app".into(),
            name: "my-app".into(),
            name_source: NameSource::Detected,
            problem: None
        }
    );
}

#[test]
fn target_keeps_detecting_while_the_location_is_typed() {
    assert_eq!(target("/work/dr", None).name, "dr");
    assert_eq!(target("/work/drafts/", None).name, "drafts");
    assert_eq!(target("/work/drafts/", None).path, "/work/drafts");
}

#[test]
fn target_asks_for_a_location_when_there_is_nothing_to_detect() {
    assert_eq!(
        target("", None),
        RepositoryTarget {
            path: String::new(),
            name: String::new(),
            name_source: NameSource::Detected,
            problem: Some(RepositoryTargetProblem::NoLocation)
        }
    );
    assert_eq!(
        target("   ", None).problem,
        Some(RepositoryTargetProblem::NoLocation)
    );
}

#[test]
fn target_root_location_has_no_name() {
    let slash = target("/", None);
    assert_eq!(
        (slash.path.as_str(), slash.name.as_str(), slash.problem),
        ("/", "", Some(RepositoryTargetProblem::NoName))
    );
    let drive = target("C:\\", None);
    assert_eq!(
        (drive.path.as_str(), drive.name.as_str(), drive.problem),
        ("C:\\", "", Some(RepositoryTargetProblem::NoName))
    );
}

#[test]
fn target_does_not_reject_a_detected_name_for_windows_only_characters() {
    let t = target("/work/a:b", None);
    assert_eq!(
        (t.path.as_str(), t.name.as_str(), t.problem),
        ("/work/a:b", "a:b", None)
    );
}

#[test]
fn target_typed_name_makes_the_location_its_parent() {
    let t = target("/work/drafts", Some("my-app"));
    assert_eq!(
        t,
        RepositoryTarget {
            path: "/work/drafts/my-app".into(),
            name: "my-app".into(),
            name_source: NameSource::Typed,
            problem: None
        }
    );
}

#[test]
fn target_accepts_a_name_before_any_location() {
    assert_eq!(
        target("", Some("my-app")),
        RepositoryTarget {
            path: String::new(),
            name: "my-app".into(),
            name_source: NameSource::Typed,
            problem: Some(RepositoryTargetProblem::NoLocation)
        }
    );
    assert_eq!(target("/work", Some("my-app")).path, "/work/my-app");
}

#[test]
fn target_trims_name_and_location() {
    let t = target("  /work  ", Some("  my-app  "));
    assert_eq!((t.path.as_str(), t.name.as_str()), ("/work/my-app", "my-app"));
}

#[test]
fn target_reports_a_bad_typed_name_before_a_missing_location() {
    let bad = target("", Some("a/b"));
    assert_eq!(
        (bad.path.as_str(), bad.problem),
        ("", Some(RepositoryTargetProblem::InvalidName))
    );
    assert_eq!(target("/work", Some("a/b")).path, "");
    let empty = target("/work/app", Some(""));
    assert_eq!(
        (empty.path.as_str(), empty.name.as_str(), empty.problem),
        ("", "", Some(RepositoryTargetProblem::NoName))
    );
}

#[test]
fn target_edge_trim_follows_javascript_not_rust() {
    // U+FEFF is trimmed by JS `trim()` but not by Rust's; U+0085 is the other way round
    assert_eq!(folder_name_of("\u{feff}/work/app\u{feff}"), "app");
    assert_eq!(folder_name_of("/work/app\u{85}"), "app\u{85}");
    assert_eq!(
        get_repository_name_problem("\u{feff}"),
        Some(RepositoryTargetProblem::NoName)
    );
    assert_eq!(get_repository_name_problem("\u{85}"), None);
}

#[test]
fn target_edge_bare_drive_is_not_a_folder() {
    assert_eq!(folder_name_of("C:"), "");
    assert_eq!(folder_name_of("c:\\"), "");
    assert_eq!(folder_name_of("CD:"), "CD:");
    // A typed name under a bare drive still joins
    assert_eq!(target("C:", Some("app")).path, "C:/app");
}

// ---------------------------------------------------------------- repo-changed reasons (3 ported)

#[test]
fn reasons_dependency_of_each() {
    let table = [
        (RepoChangedReason::Worktree, RepoDependency::Worktree),
        (RepoChangedReason::Config, RepoDependency::Config),
        (RepoChangedReason::Watcher, RepoDependency::History),
        (RepoChangedReason::Operation, RepoDependency::Explicit),
        (RepoChangedReason::Focus, RepoDependency::Explicit),
        (RepoChangedReason::Manual, RepoDependency::Explicit),
    ];
    for (reason, dependency) in table {
        assert_eq!(dependency_of(reason), dependency, "{reason:?}");
    }
}

#[test]
fn reasons_history_affecting_is_false_only_for_worktree_and_config() {
    let quiet: Vec<_> = ALL_REASONS
        .into_iter()
        .filter(|reason| !is_history_affecting(*reason))
        .collect();
    assert_eq!(quiet, [RepoChangedReason::Worktree, RepoChangedReason::Config]);
}

#[test]
fn reasons_to_repo_changed_reason_accepts_known_names_only() {
    for reason in ALL_REASONS {
        let wire = serde_json::to_value(reason).unwrap();
        assert_eq!(to_repo_changed_reason(&wire), Some(reason));
    }
    assert_eq!(to_repo_changed_reason(&json!("nope")), None);
    assert_eq!(to_repo_changed_reason(&Value::Null), None);
    assert_eq!(to_repo_changed_reason(&json!(3)), None);
    // Names are exact: no case folding, no padding
    assert_eq!(to_repo_changed_reason(&json!("Operation")), None);
    assert_eq!(to_repo_changed_reason(&json!("manual ")), None);
}

#[test]
fn reasons_wire_names_are_lowercase() {
    let names: Vec<String> = ALL_REASONS
        .into_iter()
        .map(|r| serde_json::to_value(r).unwrap().as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        names,
        ["operation", "watcher", "worktree", "config", "focus", "manual"]
    );
}

// ---------------------------------------------------------------- same-data (3 ported + cost guard)

#[test]
fn same_data_primitives_and_identity() {
    assert!(is_same_data(&json!(1), &json!(1)));
    assert!(is_same_data(&json!("x"), &json!("x")));
    assert!(is_same_data(&Value::Null, &Value::Null));
    let value = json!({"a": [1, 2]});
    assert!(is_same_data(&value, &value));
}

#[test]
fn same_data_compares_by_content_deeply() {
    assert!(is_same_data(
        &json!({"a": [1, {"b": "x"}]}),
        &json!({"a": [1, {"b": "x"}]})
    ));
    assert!(!is_same_data(
        &json!({"a": [1, {"b": "x"}]}),
        &json!({"a": [1, {"b": "y"}]})
    ));
    assert!(!is_same_data(&json!([1, 2, 3]), &json!([1, 2])));
    assert!(!is_same_data(&json!([1, 2]), &json!([1, 3])));
}

#[test]
fn same_data_tells_missing_keys_and_kinds_apart() {
    assert!(!is_same_data(&json!({"a": 1}), &json!({"b": 1})));
    assert!(!is_same_data(&json!([]), &json!({})));
    assert!(!is_same_data(&Value::Null, &json!({})));
    assert!(!is_same_data(&json!(1), &json!("1")));
}

#[test]
fn same_data_edge_numbers_by_value_and_key_order_free() {
    // 1 and 1.0 are the same JS number; key order never matters
    assert!(is_same_data(&json!(1), &json!(1.0)));
    assert!(is_same_data(&json!({"a": 1, "b": 2}), &json!({"b": 2.0, "a": 1})));
    assert!(!is_same_data(&json!(true), &json!(1)));
    assert!(!is_same_data(&json!({"a": null}), &json!({})));
}

#[test]
fn same_data_cost_guard_7k_refs_and_17k_status() {
    let refs: Vec<Value> = (0..7000)
        .map(|i| json!({"name": format!("branch-{i}"), "kind": "remote", "objectId": "a".repeat(40)}))
        .collect();
    let status: Vec<Value> = (0..17_000)
        .map(|i| json!({"name": format!("src/d{}/file-{i}.txt", i % 50), "staged": "none", "isNew": false}))
        .collect();
    let (refs, status) = (Value::Array(refs), Value::Array(status));
    let (refs_copy, status_copy) = (refs.clone(), status.clone());
    // Best of five, loose bound like $SRC's guard (30 ms there; a debug build gets more room)
    let mut best = std::time::Duration::MAX;
    for _ in 0..5 {
        let started = std::time::Instant::now();
        assert!(is_same_data(&refs, &refs_copy) && is_same_data(&status, &status_copy));
        best = best.min(started.elapsed());
    }
    assert!(best.as_millis() < 250, "took {best:?}");
}

// ---------------------------------------------------------------- rebase todo (2 ported)

fn todo(action: RebaseAction, id: &str, subject: &str) -> RebaseTodoEntry {
    RebaseTodoEntry {
        action,
        object_id: id.into(),
        subject: subject.into(),
        message: None,
    }
}

#[test]
fn todo_builds_each_action_with_reword_as_pick_plus_exec() {
    let entries = vec![
        todo(RebaseAction::Pick, "aaa", "first"),
        RebaseTodoEntry {
            message: Some("new".into()),
            ..todo(RebaseAction::Reword, "bbb", "second")
        },
        todo(RebaseAction::Squash, "ccc", "third"),
        todo(RebaseAction::Drop, "ddd", "multi\nline"),
    ];
    let text = build_rebase_todo(&entries, |index| format!("/tmp/msg {index}"));
    let lines: Vec<&str> = text.split('\n').collect();
    assert_eq!(
        lines,
        [
            "pick aaa first",
            "pick bbb second",
            "exec git commit --amend -F '/tmp/msg 1'",
            "squash ccc third",
            "drop ddd multi line",
            ""
        ]
    );
}

#[test]
fn todo_validate_rejects_leading_squash_fixup_and_all_dropped() {
    assert!(validate_rebase_todo(&[todo(RebaseAction::Squash, "a", "x")])
        .unwrap()
        .contains("cannot be \"squash\""));
    assert!(validate_rebase_todo(&[todo(RebaseAction::Drop, "a", "x")])
        .unwrap()
        .contains("nothing to rebase"));
}

#[test]
fn todo_edge_message_path_quoting_and_line_collapse() {
    // Backslashes become slashes and a quote is closed, escaped and reopened, so the shell sees one word
    let entries = vec![todo(RebaseAction::Reword, "a", "s\r\n\r\nt\ru")];
    let text = build_rebase_todo(&entries, |_| "C:\\it's\\msg".to_owned());
    assert_eq!(
        text,
        "pick a s t u\nexec git commit --amend -F 'C:/it'\\''s/msg'\n"
    );
    // Every remaining action prints its own word; an empty list is just a newline
    for action in [
        RebaseAction::Edit,
        RebaseAction::Fixup,
        RebaseAction::Drop,
        RebaseAction::Pick,
    ] {
        assert_eq!(
            build_rebase_todo(&[todo(action, "i", "s")], |_| String::new()),
            format!("{} i s\n", action.word())
        );
    }
    assert_eq!(build_rebase_todo(&[], |_| String::new()), "\n");
}

#[test]
fn todo_edge_validate_skips_dropped_head_and_accepts_good_lists() {
    // A dropped first commit is ignored; the first KEPT one decides
    assert!(validate_rebase_todo(&[
        todo(RebaseAction::Drop, "a", "x"),
        todo(RebaseAction::Fixup, "b", "y")
    ])
    .unwrap()
    .contains("\"fixup\""));
    assert_eq!(
        validate_rebase_todo(&[
            todo(RebaseAction::Drop, "a", "x"),
            todo(RebaseAction::Reword, "b", "y")
        ]),
        None
    );
    assert_eq!(
        validate_rebase_todo(&[
            todo(RebaseAction::Pick, "a", "x"),
            todo(RebaseAction::Squash, "b", "y")
        ]),
        None
    );
    assert!(validate_rebase_todo(&[]).unwrap().contains("nothing to rebase"));
}

#[test]
fn target_edge_every_trim_character_and_every_control_character() {
    // Each character JS trims, at both ends: a name made only of them is blank
    for c in [
        '\t', '\n', '\u{b}', '\u{c}', '\r', ' ', '\u{a0}', '\u{1680}', '\u{2000}', '\u{200a}', '\u{2028}',
        '\u{2029}', '\u{202f}', '\u{205f}', '\u{3000}', '\u{feff}',
    ] {
        assert_eq!(
            get_repository_name_problem(&c.to_string()),
            Some(RepositoryTargetProblem::NoName),
            "{c:?}"
        );
    }
    // U+180E (Mongolian vowel separator) is NOT white space in modern JS
    assert_eq!(get_repository_name_problem("\u{180e}"), None);
    // The whole control range 0x00..=0x1f is invalid inside a name, 0x20 is not
    for code in 0u32..=0x1f {
        let name = format!("a{}b", char::from_u32(code).unwrap());
        assert_eq!(
            get_repository_name_problem(&name),
            Some(RepositoryTargetProblem::InvalidName),
            "U+{code:04X}"
        );
    }
    assert_eq!(get_repository_name_problem("a b"), None);
}
