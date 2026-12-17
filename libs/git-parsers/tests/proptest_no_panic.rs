// Integration-test file: the product-code lints against unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! P1-07: every parser must survive ARBITRARY bytes (git output can be truncated, in a legacy encoding, or from a
//! future git version). A parser may return nothing, but it must never panic. Two input families are used: fully
//! random bytes, and bytes drawn from the alphabet git output is made of (NUL, newline, tab, space, hex digits,
//! status letters, slashes), which reaches the deep branches random bytes almost never hit.

use gx_git_parsers::*;
use proptest::prelude::*;

/// Alphabet of real git output, so generated inputs look like (broken) records.
const ALPHABET: &[u8] =
    b"\0\n\r\t  0123456789abcdef1u2?!SMRCDAT.-+/:=@{}()%stashrefsheadsremotesworktreeHEADbranchahead";

fn structured() -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(prop::sample::select(ALPHABET.to_vec()), 0..600)
}

fn random() -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(any::<u8>(), 0..600)
}

/// Runs every parser on `bytes`; reaching the end without a panic is the assertion.
fn run_all(bytes: &[u8]) {
    let _ = parse_log_output(bytes);
    let _ = parse_log_record(bytes);
    let _ = parse_stash_list_output(bytes);
    let _ = parse_for_each_ref_output(bytes);
    let _ = parse_status_porcelain_v2(bytes);
    let _ = parse_branch_tracking(bytes);
    let _ = parse_ls_tree_output(bytes);
    let _ = parse_ls_files_stage_output(bytes);
    let _ = parse_config_list_output(bytes);
    let _ = parse_worktree_list_output(bytes);
    let _ = parse_submodule_status_output(bytes);
    let _ = parse_gitmodules_urls(bytes);
    let _ = parse_diff_name_status(bytes);
    let _ = parse_diff_numstat(bytes);
    let _ = parse_blame_porcelain(bytes);
    let _ = parse_grep_output(bytes);
    let _ = parse_reflog_output(bytes);
    let _ = parse_fsck_output(bytes);
    let _ = parse_credential_output(bytes);
    let _ = parse_ignored_directories(bytes);
    let _ = condense_progress_output(bytes);
    let _ = find_latest_progress(bytes);
    // The line parser takes text: feed it the lossy decoding of the same bytes.
    let _ = parse_git_progress_line(&String::from_utf8_lossy(bytes));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn parsers_a_proptest_random_bytes_never_panic(bytes in random()) {
        run_all(&bytes);
    }

    #[test]
    fn parsers_a_proptest_structured_bytes_never_panic(bytes in structured()) {
        run_all(&bytes);
    }

    // A well-formed status record followed by random garbage still yields the well-formed entry first.
    #[test]
    fn parsers_a_proptest_status_keeps_the_valid_prefix(tail in random()) {
        let mut input = b"? kept.txt\0".to_vec();
        input.extend(tail);
        let entries = parse_status_porcelain_v2(&input);
        prop_assert_eq!(entries[0].name.as_str(), "kept.txt");
    }
}
