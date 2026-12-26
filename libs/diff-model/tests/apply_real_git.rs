// Integration-test file: failing loudly is the intended behaviour, so the product-code lints against
// unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! P2-02 done-when: patches built by `build_partial_patch` pass `git apply --check` and, applied with
//! `git apply --cached`, stage exactly the selected lines — checked with the REAL git in a `TempRepo`.

use gx_diff_model::{
    build_partial_patch, parse_unified_diff, BuildPartialPatchOptions, DiffLineKind, ParsedDiff,
};
use gx_test_support::TempRepo;
use std::process::{Command, Output};

/// Runs git in the repo with its isolated environment and returns the raw output (no trimming: diffs end in `\n`).
fn run(repo: &TempRepo, args: &[&str]) -> Output {
    Command::new("git")
        .args(args)
        .current_dir(repo.path())
        .envs(repo.env())
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// One scenario: the file before and after, committed / written in the repo.
struct Scenario {
    name: &'static str,
    old: Option<&'static str>,
    new: &'static str,
}

fn numbered(count: usize, changes: &[(usize, &str)]) -> String {
    (1..=count)
        .map(|n| {
            let changed = changes.iter().find(|(line, _)| *line == n);
            format!(
                "{}\n",
                changed.map_or_else(|| format!("line {n}"), |(_, t)| (*t).to_string())
            )
        })
        .collect()
}

/// The file the selection should produce: walk the hunks, taking selected changes and keeping everything else.
fn expected_content(old: &str, diff: &ParsedDiff, selected: &dyn Fn(usize, usize) -> bool) -> String {
    let old_lines: Vec<&str> = old.split_inclusive('\n').collect();
    let mut out = String::new();
    let mut next_old = 0usize;
    for (h, hunk) in diff.hunks.iter().enumerate() {
        let start = usize::try_from(hunk.old_start).unwrap().saturating_sub(1);
        // 1. Untouched lines before the hunk.
        while next_old < start {
            out.push_str(old_lines[next_old]);
            next_old += 1;
        }
        for (l, line) in hunk.lines.iter().enumerate() {
            match line.kind {
                DiffLineKind::Context => {
                    out.push_str(old_lines[next_old]);
                    next_old += 1;
                }
                DiffLineKind::Removed => {
                    // 2. A selected removal drops the old line; an unselected one keeps it.
                    if !selected(h, l) {
                        out.push_str(old_lines[next_old]);
                    }
                    next_old += 1;
                }
                DiffLineKind::Added => {
                    if selected(h, l) {
                        out.push_str(&line.content);
                        out.push('\n');
                    }
                }
                DiffLineKind::NoNewline => {}
            }
        }
    }
    while next_old < old_lines.len() {
        out.push_str(old_lines[next_old]);
        next_old += 1;
    }
    out
}

/// Builds every selection of interest for a diff: all, each single changed line, and seeded random subsets.
fn selections(diff: &ParsedDiff) -> Vec<Vec<(usize, usize)>> {
    let changed: Vec<(usize, usize)> = diff
        .hunks
        .iter()
        .enumerate()
        .flat_map(|(h, hunk)| {
            hunk.lines
                .iter()
                .enumerate()
                .filter(|(_, l)| matches!(l.kind, DiffLineKind::Added | DiffLineKind::Removed))
                .map(move |(l, _)| (h, l))
        })
        .collect();
    let mut all = vec![changed.clone()];
    all.extend(changed.iter().map(|c| vec![*c]));
    // 3. Deterministic pseudo-random subsets (an LCG), so a failure repeats.
    let mut state: u64 = 12345;
    for _ in 0..12 {
        let subset: Vec<(usize, usize)> = changed
            .iter()
            .filter(|_| {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                (state >> 33).is_multiple_of(2)
            })
            .copied()
            .collect();
        all.push(subset);
    }
    all
}

#[test]
fn diff_model_patches_pass_git_apply_check_and_stage_exactly_the_selected_lines() {
    let scenarios = [
        Scenario {
            name: "several hunks",
            old: Some("PLACEHOLDER"),
            new: "PLACEHOLDER",
        },
        Scenario {
            name: "first line",
            old: Some("one\ntwo\nthree\n"),
            new: "ONE\ntwo\nthree\n",
        },
        Scenario {
            name: "last line",
            old: Some("one\ntwo\nthree\n"),
            new: "one\ntwo\nTHREE\n",
        },
        Scenario {
            name: "append lines",
            old: Some("one\ntwo\n"),
            new: "one\ntwo\nthree\nfour\n",
        },
        Scenario {
            name: "delete lines",
            old: Some("one\ntwo\nthree\nfour\n"),
            new: "one\nfour\n",
        },
        Scenario {
            name: "no newline at EOF (both)",
            old: Some("a\nb\nc"),
            new: "a\nb\nc2",
        },
        Scenario {
            name: "newline added at EOF",
            old: Some("a\nb\nc"),
            new: "a\nb\nc\n",
        },
        Scenario {
            name: "newline removed at EOF",
            old: Some("a\nb\nc\n"),
            new: "a\nb\nc",
        },
        Scenario {
            name: "CRLF file",
            old: Some("a\r\nb\r\nc\r\n"),
            new: "a\r\nB\r\nc\r\nd\r\n",
        },
        Scenario {
            name: "new file",
            old: None,
            new: "hello\nworld\n",
        },
    ];
    // The first scenario needs computed content (30 lines, five scattered edits): build it here.
    let big_old = numbered(30, &[]);
    let big_new = numbered(
        30,
        &[
            (2, "two!"),
            (5, "five!"),
            (15, "fifteen!"),
            (16, "sixteen!"),
            (29, "twenty-nine!"),
        ],
    );
    let mut applied_total = 0;
    for scenario in &scenarios {
        let (old, new) = if scenario.name == "several hunks" {
            (Some(big_old.as_str()), big_new.as_str())
        } else {
            (scenario.old, scenario.new)
        };
        let repo = TempRepo::new().unwrap();
        // 4. A base commit always exists (HEAD for `reset`); the file under test is committed only when it has an old side.
        repo.commit_file("base.txt", "base\n", "base").unwrap();
        if let Some(old) = old {
            repo.commit_file("f.txt", old, "old").unwrap();
        }
        repo.write("f.txt", new).unwrap();
        // 5. The diff as the app reads it: a tracked file via `git diff`, a new file via `--no-index` against /dev/null.
        let diff_output = if old.is_some() {
            run(&repo, &["diff", "--no-color", "-U3", "--", "f.txt"])
        } else {
            run(
                &repo,
                &["diff", "--no-color", "--no-index", "--", "/dev/null", "f.txt"],
            )
        };
        let diff = parse_unified_diff(&text(&diff_output));
        assert!(
            !diff.hunks.is_empty(),
            "{}: no hunks parsed from {:?}",
            scenario.name,
            text(&diff_output)
        );
        for selection in selections(&diff) {
            let is_selected = |h: usize, l: usize| selection.contains(&(h, l));
            let patch = build_partial_patch(&diff, &BuildPartialPatchOptions { path: "f.txt" }, &is_selected);
            let Some(patch) = patch else {
                assert!(
                    selection.is_empty(),
                    "{}: no patch for {selection:?}",
                    scenario.name
                );
                continue;
            };
            let patch_path = repo.path().join(".git").join("partial.patch");
            std::fs::write(&patch_path, &patch).unwrap();
            let patch_arg = patch_path.to_string_lossy().into_owned();
            // 6. `--check` first (convention §11.4), then the real apply into the index.
            let check = run(&repo, &["apply", "--cached", "--check", &patch_arg]);
            assert!(
                check.status.success(),
                "{} {selection:?}: check failed: {}\n{patch}",
                scenario.name,
                String::from_utf8_lossy(&check.stderr)
            );
            let apply = run(&repo, &["apply", "--cached", &patch_arg]);
            assert!(
                apply.status.success(),
                "{} {selection:?}: apply failed",
                scenario.name
            );
            applied_total += 1;
            // 7. The index now holds exactly the selected changes. (Content equality only where both sides end in a
            //    newline: the oracle works on whole lines.)
            let staged = text(&run(&repo, &["show", ":f.txt"]));
            if let Some(old) = old {
                if old.ends_with('\n') && new.ends_with('\n') {
                    assert_eq!(
                        staged,
                        expected_content(old, &diff, &is_selected),
                        "{} {selection:?}",
                        scenario.name
                    );
                }
            }
            // 8. Back to a clean index for the next selection.
            assert!(run(&repo, &["reset", "-q"]).status.success());
        }
    }
    assert!(applied_total > 100, "{applied_total}");
}

#[test]
fn diff_model_patch_for_the_first_and_last_line_of_a_one_line_file_applies() {
    // Edge: a single-line file where the only line is both the first and the last.
    let repo = TempRepo::new().unwrap();
    repo.commit_file("f.txt", "only\n", "old").unwrap();
    repo.write("f.txt", "ONLY\n").unwrap();
    let diff = parse_unified_diff(&text(&run(&repo, &["diff", "--no-color", "--", "f.txt"])));
    let patch =
        build_partial_patch(&diff, &BuildPartialPatchOptions { path: "f.txt" }, &|_, _| true).unwrap();
    let path = repo.path().join(".git").join("p.patch");
    std::fs::write(&path, patch).unwrap();
    let arg = path.to_string_lossy().into_owned();
    assert!(run(&repo, &["apply", "--cached", "--check", &arg])
        .status
        .success());
    assert!(run(&repo, &["apply", "--cached", &arg]).status.success());
    assert_eq!(text(&run(&repo, &["show", ":f.txt"])), "ONLY\n");
}

/// Bug: unstaging only some lines built the patch by the rules of staging, and git refused it. Each row: the committed text (`None`: a
/// new file), the staged text, the lines to unstage, and what the index holds afterwards.
#[test]
fn unstaging_some_lines_leaves_the_others_staged() {
    type Case = (
        &'static str,
        Option<&'static str>,
        &'static str,
        &'static [&'static str],
        &'static str,
    );
    let cases: [Case; 8] = [
        (
            "one of two added",
            Some("x\ny\n"),
            "x\nA\nB\ny\n",
            &["+A"],
            "x\nB\ny\n",
        ),
        (
            "one of two removed",
            Some("x\nA\nB\ny\n"),
            "x\ny\n",
            &["-A"],
            "x\nA\ny\n",
        ),
        (
            "the added half of a change",
            Some("x\nold\ny\n"),
            "x\nnew\ny\n",
            &["+new"],
            "x\ny\n",
        ),
        (
            "the removed half of a change",
            Some("x\nold\ny\n"),
            "x\nnew\ny\n",
            &["-old"],
            "x\nold\nnew\ny\n",
        ),
        ("one line of a new file", None, "A\nB\n", &["+A"], "B\n"),
        (
            "added at an end without newline",
            Some("x\n"),
            "x\nA\nB",
            &["+A"],
            "x\nB",
        ),
        (
            "the last line without newline",
            Some("x\n"),
            "x\nA\nB",
            &["+B"],
            "x\nA\n",
        ),
        (
            "one of two hunks' lines",
            Some("1\n2\n3\n4\n5\n6\n7\n8\n9\n"),
            "1\nA\n2\n3\n4\n5\n6\n7\n8\nB\nC\n9\n",
            &["+C"],
            "1\nA\n2\n3\n4\n5\n6\n7\n8\nB\n9\n",
        ),
    ];
    for (name, old, staged, unstage, expected) in cases {
        let repo = TempRepo::new().unwrap();
        repo.write("keep.txt", "k\n").unwrap();
        if let Some(old) = old {
            repo.write("f.txt", old).unwrap();
        }
        assert!(run(&repo, &["add", "-A"]).status.success());
        assert!(run(&repo, &["commit", "-qm", "base"]).status.success());
        repo.write("f.txt", staged).unwrap();
        assert!(run(&repo, &["add", "f.txt"]).status.success());
        let diff = parse_unified_diff(&text(&run(&repo, &["diff", "--cached"])));
        let picked = |h: usize, l: usize| {
            let line = &diff.hunks[h].lines[l];
            let marker = match line.kind {
                DiffLineKind::Added => "+",
                DiffLineKind::Removed => "-",
                _ => return false,
            };
            unstage.contains(&format!("{marker}{}", line.content).as_str())
        };
        let patch =
            gx_diff_model::build_reverse_patch(&diff, &BuildPartialPatchOptions { path: "f.txt" }, &picked)
                .expect(name);
        let file = repo.path().join("..").join("unstage.patch");
        std::fs::write(&file, &patch).unwrap();
        let out = run(
            &repo,
            &["apply", "--cached", "--reverse", &file.to_string_lossy()],
        );
        assert!(
            out.status.success(),
            "{name}: {}\n{patch}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(text(&run(&repo, &["show", ":f.txt"])), expected, "{name}");
        assert_eq!(
            std::fs::read_to_string(repo.path().join("f.txt")).unwrap(),
            staged,
            "{name}: the file"
        );
    }
}
