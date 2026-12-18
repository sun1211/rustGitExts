//! P3-05 (ported from `$SRC` `packages/node/test/text-filter-integration.test.ts`): the toolbar's Match case / Whole
//! word / Regex toggles against a real git. The unit tests of `gx-revision-filter` pin the exact pattern text; this
//! proves that git reads that text the way the toggles promise. Each case runs `git log` with the arguments the
//! filter builder produces.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_revision_filter::{
    build_log_options_from_filter, build_text_pattern, RevisionFilter, TextMatchOptions, DEFAULT_TEXT_MATCH,
};
use gx_test_support::TempRepo;

fn repo() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    // One commit per subject, each with its own file content so none is empty.
    for subject in [
        "fix the crash",
        "prefix handling",
        "Fix: Crash on start",
        "refix a.b value",
        "feat(core): add (x) option",
    ] {
        repo.commit_file("f.txt", &format!("{subject}\n"), subject)
            .unwrap();
    }
    repo
}

/// The subjects `git log` lists for a message filter built the way the browse window builds it, newest first.
fn subjects_for(repo: &TempRepo, text: &str, options: TextMatchOptions) -> std::io::Result<Vec<String>> {
    let filter = RevisionFilter {
        message_pattern: Some(build_text_pattern(text, &options)),
        extended_regexp: Some(true),
        ignore_case: Some(!options.match_case),
        ..RevisionFilter::default()
    };
    let query = build_log_options_from_filter(&filter);
    let mut args: Vec<&str> = vec!["log", "--format=%s"];
    args.extend(query.extra_args.iter().map(String::as_str));
    let output = repo.git(&args)?;
    Ok(if output.is_empty() {
        Vec::new()
    } else {
        output.lines().map(str::to_owned).collect()
    })
}

#[test]
fn is_case_insensitive_and_substring_by_default() {
    let repo = repo();
    assert_eq!(
        subjects_for(&repo, "fix", DEFAULT_TEXT_MATCH).unwrap(),
        [
            "refix a.b value",
            "Fix: Crash on start",
            "prefix handling",
            "fix the crash"
        ]
    );
}

#[test]
fn match_case_keeps_only_the_commits_whose_letters_are_identical() {
    let repo = repo();
    assert_eq!(
        subjects_for(
            &repo,
            "Fix",
            TextMatchOptions {
                match_case: true,
                ..DEFAULT_TEXT_MATCH
            }
        )
        .unwrap(),
        ["Fix: Crash on start"]
    );
}

#[test]
fn whole_word_skips_a_word_that_only_contains_the_text() {
    let repo = repo();
    assert_eq!(
        subjects_for(
            &repo,
            "fix",
            TextMatchOptions {
                whole_word: true,
                ..DEFAULT_TEXT_MATCH
            }
        )
        .unwrap(),
        ["Fix: Crash on start", "fix the crash"]
    );
}

#[test]
fn whole_word_and_match_case_combine() {
    let repo = repo();
    assert_eq!(
        subjects_for(
            &repo,
            "fix",
            TextMatchOptions {
                match_case: true,
                whole_word: true,
                regex: false
            }
        )
        .unwrap(),
        ["fix the crash"]
    );
}

#[test]
fn a_dot_is_literal_unless_regex_is_on() {
    let repo = repo();
    assert_eq!(
        subjects_for(&repo, "a.b", DEFAULT_TEXT_MATCH).unwrap(),
        ["refix a.b value"]
    );
    // As a regex the dot matches any character, but nothing else in the history has "a" and "b" two apart.
    assert_eq!(
        subjects_for(
            &repo,
            "a.b",
            TextMatchOptions {
                regex: true,
                ..DEFAULT_TEXT_MATCH
            }
        )
        .unwrap(),
        ["refix a.b value"]
    );
}

#[test]
fn brackets_are_literal_so_typing_one_never_makes_git_fail() {
    let repo = repo();
    assert_eq!(
        subjects_for(&repo, "(x)", DEFAULT_TEXT_MATCH).unwrap(),
        ["feat(core): add (x) option"]
    );
}

#[test]
fn regex_is_read_as_a_regular_expression() {
    let repo = repo();
    assert_eq!(
        subjects_for(
            &repo,
            "^(fix|feat)",
            TextMatchOptions {
                regex: true,
                ..DEFAULT_TEXT_MATCH
            }
        )
        .unwrap(),
        [
            "feat(core): add (x) option",
            "Fix: Crash on start",
            "fix the crash"
        ]
    );
}

#[test]
fn git_reports_a_regex_that_does_not_compile() {
    let repo = repo();
    // git's own wording, which the grid shows as the filter's error. The wording belongs to the regex library git was
    // built with ("parentheses not balanced" in `$SRC`'s run, "Unmatched ( or \\(" with glibc), so either is accepted.
    let error = subjects_for(
        &repo,
        "(x",
        TextMatchOptions {
            regex: true,
            ..DEFAULT_TEXT_MATCH
        },
    )
    .unwrap_err();
    let text = error.to_string().to_lowercase();
    assert!(
        text.contains("parenthes") || text.contains("unmatched"),
        "{error}"
    );
}
