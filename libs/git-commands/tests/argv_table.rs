// Integration-test file: failing loudly on malformed fixtures is the intended behaviour, so the product-code
// lints against unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Argv table: replays every row exported from `$SRC` (fixtures/argv/<group>/<builder>.json) through the Rust
//! builders and compares argv, both flags and kind byte for byte. The rows were produced by running the TypeScript
//! builders (`fixtures/argv/export.ts`), so the expected values never come from the Rust code under test.

use gx_git_commands::commands::read;
use gx_git_commands::{GitCommand, GitCommandKind};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::path::PathBuf;

/// Folder of the exported tables, relative to this crate.
fn table_dir(group: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/argv")
        .join(group)
}

/// Deserializes positional argument `i`, or the default when absent (the TS functions default their options).
fn opt<T: DeserializeOwned + Default>(args: &[Value], i: usize) -> T {
    args.get(i)
        .map(|v| serde_json::from_value(v.clone()).expect("argument shape"))
        .unwrap_or_default()
}

fn s(args: &[Value], i: usize) -> String {
    args[i].as_str().expect("string argument").to_string()
}

fn opt_s(args: &[Value], i: usize) -> Option<String> {
    args.get(i).and_then(Value::as_str).map(String::from)
}

fn strings(args: &[Value], i: usize) -> Vec<String> {
    args.get(i)
        .map(|v| serde_json::from_value(v.clone()).expect("string list"))
        .unwrap_or_default()
}

/// Calls the Rust read builder named `name` with the row's positional arguments.
fn build_read(name: &str, a: &[Value]) -> GitCommand {
    match name {
        "version" => read::version(),
        "log" => read::log(&opt(a, 0)),
        "revListIds" => read::rev_list_ids(&opt(a, 0)),
        "status" => read::status(&opt(a, 0)),
        "diffNameStatus" => read::diff_name_status(&opt(a, 0)),
        "diffNumstat" => read::diff_numstat(&opt(a, 0)),
        "diffFile" => read::diff_file(&s(a, 0), &opt(a, 1)),
        "getRefs" => read::get_refs(
            a.first()
                .map(|v| serde_json::from_value(v.clone()).expect("filter"))
                .unwrap_or_default(),
        ),
        "branchTracking" => read::branch_tracking(),
        "branchesContaining" => read::branches_containing(
            &s(a, 0),
            a.get(1).and_then(|o| o["remote"].as_bool()).unwrap_or(false),
        ),
        "refsContaining" => read::refs_containing(&s(a, 0)),
        "tagsContaining" => read::tags_containing(&s(a, 0)),
        "lsTree" => read::ls_tree(&s(a, 0), &opt(a, 1)),
        "lsFilesStage" => read::ls_files_stage(),
        "bisectLog" => read::bisect_log(),
        "sparseCheckoutList" => read::sparse_checkout_list(),
        "credentialFill" => read::credential_fill(),
        "blame" => read::blame(&s(a, 0), opt_s(a, 1).as_deref()),
        "showObject" => read::show_object(&s(a, 0)),
        "catFile" => read::cat_file(&s(a, 0)),
        "mergeBase" => read::merge_base(&strings(a, 0)),
        "catFileBatchCheck" => read::cat_file_batch_check(),
        "revParse" => read::rev_parse(&strings(a, 0)),
        "writeCommitGraph" => read::write_commit_graph(&opt(a, 0)),
        "listIgnoredDirectories" => read::list_ignored_directories(),
        "amInProgress" => read::am_in_progress(),
        "notesShow" => read::notes_show(&s(a, 0)),
        "describe" => read::describe(&s(a, 0), &opt(a, 1)),
        "stashList" => read::stash_list(),
        "reflog" => read::reflog(&opt_s(a, 0).unwrap_or_else(|| "HEAD".to_string())),
        "remoteVerbose" => read::remote_verbose(),
        "worktreeList" => read::worktree_list(),
        "submoduleStatus" => read::submodule_status(),
        "submoduleConfigList" => read::submodule_config_list(),
        "configList" => read::config_list(
            a.first()
                .map(|v| serde_json::from_value(v.clone()).expect("scope")),
        ),
        "difftool" => read::difftool(&opt(a, 0), &strings(a, 1)),
        "grep" => read::grep(&s(a, 0), &opt(a, 1)),
        other => panic!("no Rust builder wired for read.{other}"),
    }
}

fn kind_name(kind: GitCommandKind) -> &'static str {
    match kind {
        GitCommandKind::Read => "read",
        GitCommandKind::Mutate => "mutate",
        GitCommandKind::Remote => "remote",
    }
}

/// Replays every row of a group; returns how many builders and rows were compared.
fn replay(group: &str, build: fn(&str, &[Value]) -> GitCommand) -> (usize, usize) {
    let mut files: Vec<PathBuf> = std::fs::read_dir(table_dir(group))
        .expect("argv table folder")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    files.sort();
    let mut rows = 0;
    for file in &files {
        let table: Value =
            serde_json::from_str(&std::fs::read_to_string(file).expect("read table")).expect("json");
        let builder = table["builder"].as_str().expect("builder name");
        for row in table["rows"].as_array().expect("rows") {
            let args = row["args"].as_array().expect("args");
            let got = build(builder, args);
            let want = &row["command"];
            let want_argv: Vec<String> = serde_json::from_value(want["argv"].clone()).expect("argv");
            let ctx = format!("{group}.{builder} [{}]", row["label"].as_str().unwrap_or(""));
            assert_eq!(got.argv, want_argv, "argv of {ctx}");
            assert_eq!(
                got.accesses_remote,
                want["accessesRemote"].as_bool().expect("flag"),
                "accessesRemote of {ctx}"
            );
            assert_eq!(
                got.changes_repo_state,
                want["changesRepoState"].as_bool().expect("flag"),
                "changesRepoState of {ctx}"
            );
            assert_eq!(
                kind_name(got.kind),
                want["kind"].as_str().expect("kind"),
                "kind of {ctx}"
            );
            rows += 1;
        }
    }
    (files.len(), rows)
}

#[test]
fn argv_table_read_builders_match_src() {
    let (builders, rows) = replay("read", build_read);
    // P1-04 done-when: a table row exists for all 37 read builders.
    assert_eq!(builders, 37, "one table per read builder");
    // Builders without inputs have one row; builders with options have 2-5 (default, all on, space, unicode).
    assert!(rows >= builders, "every builder has at least one row, got {rows}");
}
