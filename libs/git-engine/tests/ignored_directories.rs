// Integration-test file: failing loudly is the intended behaviour, so the product-code lints against
// unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Ported: $SRC test/git/ignored-directories.integration.test.ts (P1-08). Runs the REAL git binary.

use gx_git_commands::commands::read::list_ignored_directories;
use gx_git_parsers::parse_ignored_directories;
use gx_test_support::TempRepo;

#[test]
fn parsers_b_ignored_lists_an_ignored_folder_whole_and_never_one_that_holds_a_tracked_file() {
    // 1. `dist/` is ignored and untracked; `build/` is ignored but holds a tracked file; `debug.log` is a file.
    let repo = TempRepo::new().expect("temp repo");
    repo.write(".gitignore", "dist/\nbuild/\n*.log\n").expect("write");
    repo.write("dist/out/a.js", "x").expect("write");
    repo.write("build/keep.txt", "tracked even though ignored")
        .expect("write");
    repo.write("debug.log", "x").expect("write");
    repo.git(&["add", ".gitignore"]).expect("add");
    repo.git(&["add", "-f", "build/keep.txt"]).expect("add -f");
    repo.git(&["commit", "-q", "-m", "first"]).expect("commit");
    // 2. Run the exact argv the command builder produces.
    let argv = list_ignored_directories().argv;
    let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    let output = repo.git(&refs).expect("ls-files");
    // 3. `dist/` is one entry; `build/` must NOT be listed as a folder a watcher may skip.
    assert_eq!(parse_ignored_directories(output.as_bytes()), ["dist"]);
}
