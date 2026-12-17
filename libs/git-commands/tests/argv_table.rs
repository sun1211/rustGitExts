// Integration-test file: failing loudly on malformed fixtures is the intended behaviour, so the product-code
// lints against unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Argv table: replays every row exported from `$SRC` (fixtures/argv/<group>/<builder>.json) through the Rust
//! builders and compares argv, both flags and kind byte for byte. The rows were produced by running the TypeScript
//! builders (`fixtures/argv/export.ts`), so the expected values never come from the Rust code under test.

use gx_git_commands::commands::{local, read, remote};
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

/// Positional argument `i` parsed into any enum/struct; `None` when absent.
fn val<T: DeserializeOwned>(args: &[Value], i: usize) -> Option<T> {
    args.get(i)
        .map(|v| serde_json::from_value(v.clone()).expect("argument shape"))
}

fn flag(args: &[Value], i: usize, default: bool) -> bool {
    args.get(i).and_then(Value::as_bool).unwrap_or(default)
}

/// Calls the Rust local-mutation builder named `name` with the row's positional arguments.
fn build_local(name: &str, a: &[Value]) -> GitCommand {
    match name {
        "stageFiles" => local::stage_files(&strings(a, 0)),
        "unstageFiles" => local::unstage_files(&strings(a, 0)),
        "assumeUnchangedFiles" => local::assume_unchanged_files(&strings(a, 0), flag(a, 1, false)),
        "skipWorktreeFiles" => local::skip_worktree_files(&strings(a, 0), flag(a, 1, false)),
        "stopTrackingFile" => local::stop_tracking_file(&s(a, 0)),
        "checkoutFiles" => local::checkout_files(&strings(a, 0), opt_s(a, 1).as_deref()),
        "commit" => local::commit(&opt(a, 0)),
        "commitFixup" => local::commit_fixup(&s(a, 0), val(a, 1).expect("kind")),
        "checkoutBranch" => local::checkout_branch(&s(a, 0), &opt(a, 1)),
        "checkoutRevision" => local::checkout_revision(&s(a, 0), val(a, 1).unwrap_or_default()),
        "createBranch" => local::create_branch(&s(a, 0), &s(a, 1), flag(a, 2, false), flag(a, 3, false)),
        "createOrphanBranch" => local::create_orphan_branch(&s(a, 0), opt_s(a, 1).as_deref()),
        "renameBranch" => local::rename_branch(&s(a, 0), &s(a, 1)),
        "deleteBranches" => local::delete_branches(&strings(a, 0), &opt(a, 1)),
        "createTag" => local::create_tag(&s(a, 0), &s(a, 1), &opt(a, 2)),
        "deleteTags" => local::delete_tags(&strings(a, 0)),
        "reset" => local::reset(val(a, 0).expect("mode"), &opt(a, 1)),
        "clean" => local::clean(val(a, 0).expect("mode"), &opt(a, 1)),
        "stashSave" => local::stash_save(&opt(a, 0)),
        "stashApply" => local::stash_apply(opt_s(a, 0).as_deref()),
        "stashPop" => local::stash_pop(opt_s(a, 0).as_deref()),
        "stashDrop" => local::stash_drop(opt_s(a, 0).as_deref()),
        "cherryPick" => local::cherry_pick(&s(a, 0), &opt(a, 1)),
        "revert" => local::revert(&s(a, 0), &opt(a, 1)),
        "mergeBranch" => local::merge_branch(&s(a, 0), &opt(a, 1)),
        "rebase" => local::rebase(&opt(a, 0)).expect("valid rebase options"),
        "abortMerge" => local::abort_merge(),
        "continueMerge" => local::continue_merge(),
        "abortRebase" => local::abort_rebase(),
        "continueRebase" => local::continue_rebase(),
        "skipRebase" => local::skip_rebase(),
        "editTodoRebase" => local::edit_todo_rebase(),
        "abortCherryPick" => local::abort_cherry_pick(),
        "abortRevert" => local::abort_revert(),
        "abortApplyMailbox" => local::abort_apply_mailbox(),
        "continueApplyMailbox" => local::continue_apply_mailbox(),
        "skipApplyMailbox" => local::skip_apply_mailbox(),
        "mergetool" => local::mergetool(opt_s(a, 0).as_deref(), &strings(a, 1)),
        "resolveConflict" => local::resolve_conflict(&s(a, 0)),
        "removeConflict" => local::remove_conflict(&s(a, 0)),
        "startBisect" => local::start_bisect(),
        "markBisectGood" => local::mark_bisect_good(opt_s(a, 0).as_deref()),
        "markBisectBad" => local::mark_bisect_bad(opt_s(a, 0).as_deref()),
        "skipBisect" => local::skip_bisect(),
        "stopBisect" => local::stop_bisect(),
        "setSetting" => local::set_setting(&s(a, 0), &s(a, 1), global(a, 2)),
        "unsetSetting" => local::unset_setting(&s(a, 0), global(a, 1)),
        "removeConfigSection" => local::remove_config_section(&s(a, 0)),
        "editNotes" => local::edit_notes(&s(a, 0), &s(a, 1)),
        "addSubmodule" => local::add_submodule(&s(a, 0), &s(a, 1), opt_s(a, 2).as_deref(), flag(a, 3, false)),
        "submoduleUpdate" => local::submodule_update(
            &strings(a, 0),
            a.get(1).and_then(|o| o["remote"].as_bool()).unwrap_or(false),
        ),
        "submoduleDeinit" => local::submodule_deinit(&s(a, 0)),
        "removeFromIndex" => local::remove_from_index(&s(a, 0)),
        "submoduleSync" => local::submodule_sync(opt_s(a, 0).as_deref()),
        "worktreeAdd" => {
            local::worktree_add(&s(a, 0), &s(a, 1), a.get(2).and_then(|o| o["newBranch"].as_str()))
        }
        "worktreeRemove" => local::worktree_remove(&s(a, 0), flag(a, 1, false)),
        "worktreePrune" => local::worktree_prune(),
        "sparseCheckoutInit" => local::sparse_checkout_init(flag(a, 0, true)),
        "sparseCheckoutSet" => local::sparse_checkout_set(&strings(a, 0)),
        "sparseCheckoutDisable" => local::sparse_checkout_disable(),
        "applyPatchCheck" => local::apply_patch_check(&s(a, 0), &opt(a, 1)),
        "applyPatch" => local::apply_patch(&s(a, 0), &opt(a, 1)),
        "applyMailboxPatch" => local::apply_mailbox_patch(&s(a, 0), &opt(a, 1)),
        "formatPatch" => local::format_patch(
            &s(a, 0),
            &s(a, 1),
            a.get(2).and_then(|o| o["single"].as_bool()).unwrap_or(false),
        ),
        "archive" => local::archive(
            &s(a, 0),
            &s(a, 1),
            val(a, 2).unwrap_or_default(),
            // The TS parameter is `string | string[]`: a lone string means one path.
            &match a.get(3) {
                Some(Value::String(one)) => vec![one.clone()],
                _ => strings(a, 3),
            },
        ),
        "addFiles" => local::add_files(&s(a, 0), &opt(a, 1)),
        "initRepository" => local::init_repository(
            &s(a, 0),
            a.get(1).and_then(|o| o["bare"].as_bool()).unwrap_or(false),
        ),
        "gc" => local::gc(flag(a, 0, false)),
        "fsck" => local::fsck(val::<local::FsckOptions>(a, 0).as_ref()),
        "prune" => local::prune(),
        other => panic!("no Rust builder wired for local-mutations.{other}"),
    }
}

/// `{ global: true }` option bag at position `i`.
fn global(a: &[Value], i: usize) -> bool {
    a.get(i).and_then(|o| o["global"].as_bool()).unwrap_or(false)
}

/// Calls the Rust remote builder named `name` with the row's positional arguments. Every row of the table is a
/// valid input, so a rejection here is a test failure (rejections are covered by the unit tests).
fn build_remote(name: &str, a: &[Value]) -> GitCommand {
    let ok = "table rows are valid inputs";
    match name {
        "fetch" => remote::fetch(&opt(a, 0)).expect(ok),
        "pull" => remote::pull(&opt(a, 0)).expect(ok),
        "push" => remote::push(&opt(a, 0)).expect(ok),
        "pushAll" => remote::push_all(&s(a, 0), &opt(a, 1)).expect(ok),
        "pushTag" => remote::push_tag(&s(a, 0), &opt(a, 1)).expect(ok),
        "pushMultiple" => {
            remote::push_multiple(&s(a, 0), &val::<Vec<remote::PushRef>>(a, 1).expect("refs")).expect(ok)
        }
        "deleteRemoteBranches" => remote::delete_remote_branches(&s(a, 0), &strings(a, 1)).expect(ok),
        "clone" => remote::clone(&s(a, 0), &s(a, 1), &opt(a, 2)).expect(ok),
        "addRemote" => remote::add_remote(&s(a, 0), &s(a, 1)).expect(ok),
        "removeRemote" => remote::remove_remote(&s(a, 0)).expect(ok),
        "renameRemote" => remote::rename_remote(&s(a, 0), &s(a, 1)).expect(ok),
        "setRemoteUrl" => remote::set_remote_url(
            &s(a, 0),
            &s(a, 1),
            a.get(2).and_then(|o| o["push"].as_bool()).unwrap_or(false),
        )
        .expect(ok),
        "pruneRemote" => remote::prune_remote(&s(a, 0)).expect(ok),
        other => panic!("no Rust builder wired for remote.{other}"),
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

#[test]
fn argv_table_local_builders_match_src() {
    let (builders, rows) = replay("local-mutations", build_local);
    // P1-05 done-when: a table row exists for all 70 local-mutation builders.
    assert_eq!(builders, 70, "one table per local-mutation builder");
    assert!(rows >= builders, "every builder has at least one row");
}

#[test]
fn argv_table_remote_builders_match_src() {
    let (builders, rows) = replay("remote", build_remote);
    // P1-06 done-when: a table row exists for all 13 remote builders.
    assert_eq!(builders, 13, "one table per remote builder");
    assert!(rows >= builders, "every builder has at least one row");
}
