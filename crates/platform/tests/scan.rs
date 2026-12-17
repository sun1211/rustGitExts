//! P2-09 repository scanner: the 29 cases of `$SRC` repository-scanner.test.ts, run against the Rust port.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};

use gx_contracts::CancelToken;
use gx_platform::{
    scan_repositories, FoundRepository, ScanCancelled, ScanLimit, ScanOptions, DEFAULT_IGNORED_FOLDERS,
    SCAN_DEFAULT_MAX_DEPTH,
};
use tempfile::{tempdir, TempDir};

/// A temp dir whose path is canonical (macOS `/var` is a link), so expected and found paths compare equal.
fn temp() -> (TempDir, PathBuf) {
    let dir = tempdir().unwrap();
    let path = fs::canonicalize(dir.path()).unwrap();
    (dir, path)
}

/// A repository: a folder holding a `.git` directory.
fn make_repo(root: &Path, parts: &[&str]) -> PathBuf {
    let mut path = root.to_path_buf();
    for part in parts {
        path.push(part);
    }
    fs::create_dir_all(path.join(".git")).unwrap();
    path
}

fn paths_of(root: &Path, options: &ScanOptions<'_>) -> Vec<PathBuf> {
    scan_repositories(root, options)
        .unwrap()
        .repositories
        .into_iter()
        .map(|r| r.path)
        .collect()
}

fn sorted(mut v: Vec<PathBuf>) -> Vec<PathBuf> {
    v.sort();
    v
}

// ---- what it finds ----

#[test]
fn scan_finds_repositories_in_child_folders_sorted_by_name() {
    let (_g, root) = temp();
    let b = make_repo(&root, &["beta"]);
    let a = make_repo(&root, &["alpha"]);
    fs::create_dir(root.join("docs")).unwrap();
    assert_eq!(paths_of(&root, &ScanOptions::default()), vec![a, b]);
}

#[test]
fn scan_finds_repositories_far_below_the_folder() {
    let (_g, root) = temp();
    let five = make_repo(&root, &["org", "team", "group", "sub", "repo"]);
    let six = make_repo(&root, &["a", "b", "c", "d", "e", "repo2"]);
    assert_eq!(
        sorted(paths_of(&root, &ScanOptions::default())),
        sorted(vec![five, six])
    );
}

#[test]
fn scan_finds_every_repository_of_a_folder_with_hundreds_of_them() {
    let (_g, root) = temp();
    let mut expected = Vec::new();
    for index in 0..350 {
        expected.push(make_repo(
            &root,
            &[&format!("group-{}", index % 7), &format!("repo-{index:03}")],
        ));
    }
    let result = scan_repositories(&root, &ScanOptions::default()).unwrap();
    assert_eq!(result.repositories.len(), 350);
    assert_eq!(result.truncated_by, None);
    let found: Vec<PathBuf> = result.repositories.into_iter().map(|r| r.path).collect();
    assert_eq!(sorted(found), sorted(expected));
}

#[test]
fn scan_accepts_a_git_pointer_file_as_a_repository() {
    let (_g, root) = temp();
    fs::create_dir(root.join("wt")).unwrap();
    fs::write(root.join("wt").join(".git"), "gitdir: /elsewhere").unwrap();
    assert_eq!(paths_of(&root, &ScanOptions::default()), vec![root.join("wt")]);
}

#[test]
fn scan_reports_the_folders_name_and_path() {
    let (_g, root) = temp();
    let repo = make_repo(&root, &["client", "app"]);
    let result = scan_repositories(&root, &ScanOptions::default()).unwrap();
    assert_eq!(
        result.repositories,
        vec![FoundRepository {
            path: repo,
            name: "app".to_owned()
        }]
    );
}

#[test]
fn scan_includes_the_root_itself_when_it_is_a_repository() {
    let (_g, root) = temp();
    fs::create_dir(root.join(".git")).unwrap();
    assert_eq!(paths_of(&root, &ScanOptions::default()), vec![root.clone()]);
}

#[test]
fn scan_returns_nothing_for_an_empty_or_missing_folder() {
    let (_g, root) = temp();
    assert!(scan_repositories(&root, &ScanOptions::default())
        .unwrap()
        .repositories
        .is_empty());
    let missing = scan_repositories(&root.join("missing"), &ScanOptions::default()).unwrap();
    assert!(missing.repositories.is_empty());
    assert_eq!(missing.truncated_by, None);
}

#[test]
fn scan_returns_the_same_list_whatever_the_concurrency() {
    let (_g, root) = temp();
    for index in 0..60 {
        make_repo(
            &root,
            &[&format!("g{}", index % 5), &format!("r{index}"), "nested"],
        );
    }
    let serial = paths_of(
        &root,
        &ScanOptions {
            concurrency: 1,
            ..ScanOptions::default()
        },
    );
    let parallel = paths_of(
        &root,
        &ScanOptions {
            concurrency: 16,
            ..ScanOptions::default()
        },
    );
    assert_eq!(parallel, serial);
    assert_eq!(serial.len(), 60);
}

// ---- nested repositories and ignored folders ----

#[test]
fn scan_does_not_search_inside_a_repository_by_default() {
    let (_g, root) = temp();
    let outer = make_repo(&root, &["outer"]);
    make_repo(&outer, &["vendored"]);
    assert_eq!(paths_of(&root, &ScanOptions::default()), vec![outer]);
}

#[test]
fn scan_searches_inside_repositories_when_asked() {
    let (_g, root) = temp();
    let outer = make_repo(&root, &["outer"]);
    let inner = make_repo(&outer, &["packages", "api"]);
    let options = ScanOptions {
        descend_into_repositories: true,
        ..ScanOptions::default()
    };
    assert_eq!(sorted(paths_of(&root, &options)), sorted(vec![outer, inner]));
}

#[test]
fn scan_never_searches_inside_the_default_ignored_folders() {
    let (_g, root) = temp();
    make_repo(&root, &["node_modules", "pkg"]);
    make_repo(&root, &[".cache", "thing"]);
    let kept = make_repo(&root, &["app"]);
    assert_eq!(paths_of(&root, &ScanOptions::default()), vec![kept]);
}

#[test]
fn scan_still_finds_a_repository_whose_own_name_is_on_the_ignore_list() {
    let (_g, root) = temp();
    let build = make_repo(&root, &["build"]);
    let vendor = make_repo(&root, &["vendor"]);
    make_repo(&root, &["build", "inner"]);
    assert_eq!(
        sorted(paths_of(&root, &ScanOptions::default())),
        sorted(vec![build, vendor])
    );
}

#[test]
fn scan_skips_a_folder_that_merely_carries_an_ignored_name() {
    let (_g, root) = temp();
    make_repo(&root, &["build", "hidden"]);
    assert!(paths_of(&root, &ScanOptions::default()).is_empty());
}

#[test]
fn scan_honours_a_callers_own_ignore_list_instead_of_the_default() {
    let (_g, root) = temp();
    let in_node_modules = make_repo(&root, &["node_modules", "pkg"]);
    make_repo(&root, &["secret", "repo"]);
    let options = ScanOptions {
        ignored_folders: vec!["secret".to_owned()],
        ..ScanOptions::default()
    };
    assert_eq!(paths_of(&root, &options), vec![in_node_modules]);
}

#[test]
fn scan_ignore_list_is_dependency_output_and_cache_folders_never_dot_git() {
    for name in ["node_modules", "dist", "target", ".cache"] {
        assert!(DEFAULT_IGNORED_FOLDERS.contains(&name), "{name}");
    }
    assert!(!DEFAULT_IGNORED_FOLDERS.contains(&".git"));
}

// ---- limits ----

#[test]
fn scan_stops_below_max_depth_and_depth_zero_means_only_the_root() {
    let (_g, root) = temp();
    let shallow = make_repo(&root, &["a", "b"]);
    make_repo(&root, &["a", "b2", "c", "d"]);
    assert_eq!(
        paths_of(
            &root,
            &ScanOptions {
                max_depth: 2,
                ..ScanOptions::default()
            }
        ),
        vec![shallow]
    );
    fs::create_dir(root.join(".git")).unwrap();
    assert_eq!(
        paths_of(
            &root,
            &ScanOptions {
                max_depth: 0,
                ..ScanOptions::default()
            }
        ),
        vec![root.clone()]
    );
}

#[test]
fn scan_default_depth_is_deep_enough_for_real_project_trees() {
    const { assert!(SCAN_DEFAULT_MAX_DEPTH >= 8) };
}

#[test]
fn scan_cuts_at_max_results_says_so_and_keeps_the_shallow_ones() {
    let (_g, root) = temp();
    let top = vec![
        make_repo(&root, &["a"]),
        make_repo(&root, &["b"]),
        make_repo(&root, &["c"]),
    ];
    make_repo(&root, &["x", "y", "z", "deep1"]);
    make_repo(&root, &["x", "y", "z", "deep2"]);
    let result = scan_repositories(
        &root,
        &ScanOptions {
            max_results: 3,
            ..ScanOptions::default()
        },
    )
    .unwrap();
    assert_eq!(result.truncated_by, Some(ScanLimit::Results));
    assert_eq!(
        result
            .repositories
            .into_iter()
            .map(|r| r.path)
            .collect::<Vec<_>>(),
        top
    );
}

#[test]
fn scan_does_not_claim_truncation_when_exactly_at_the_limit() {
    let (_g, root) = temp();
    make_repo(&root, &["a"]);
    make_repo(&root, &["b"]);
    let result = scan_repositories(
        &root,
        &ScanOptions {
            max_results: 2,
            ..ScanOptions::default()
        },
    )
    .unwrap();
    assert_eq!(result.repositories.len(), 2);
    assert_eq!(result.truncated_by, None);
}

#[test]
fn scan_returns_exactly_max_results_when_more_exist() {
    let (_g, root) = temp();
    for name in ["a", "b", "c", "d"] {
        make_repo(&root, &[name]);
    }
    let result = scan_repositories(
        &root,
        &ScanOptions {
            max_results: 2,
            ..ScanOptions::default()
        },
    )
    .unwrap();
    assert_eq!(result.repositories.len(), 2);
    assert_eq!(result.truncated_by, Some(ScanLimit::Results));
}

#[test]
fn scan_gives_up_after_max_folders_and_says_so() {
    let (_g, root) = temp();
    for index in 0..40 {
        fs::create_dir_all(root.join(format!("dir-{index}")).join("inner")).unwrap();
    }
    let result = scan_repositories(
        &root,
        &ScanOptions {
            max_folders: 10,
            concurrency: 4,
            ..ScanOptions::default()
        },
    )
    .unwrap();
    assert_eq!(result.truncated_by, Some(ScanLimit::Folders));
    assert!(result.folders_visited < 40, "visited {}", result.folders_visited);
}

#[test]
fn scan_gives_up_when_the_time_budget_is_spent_and_says_so() {
    let (_g, root) = temp();
    for index in 0..10 {
        fs::create_dir_all(root.join(format!("dir-{index}")).join("inner")).unwrap();
    }
    // A clock that advances a second per reading: the 1-second budget is gone after the first batch.
    let ticks = AtomicI64::new(0);
    let clock = || ticks.fetch_add(1000, Ordering::SeqCst) + 1000;
    let options = ScanOptions {
        max_duration_ms: 1000,
        concurrency: 2,
        now: Some(&clock),
        ..ScanOptions::default()
    };
    assert_eq!(
        scan_repositories(&root, &options).unwrap().truncated_by,
        Some(ScanLimit::Time)
    );
}

#[test]
fn scan_is_not_truncated_when_it_simply_finished() {
    let (_g, root) = temp();
    make_repo(&root, &["a", "b"]);
    let result = scan_repositories(&root, &ScanOptions::default()).unwrap();
    assert_eq!(result.truncated_by, None);
    assert!(result.folders_visited > 0);
}

#[test]
fn scan_fails_when_the_token_is_already_cancelled() {
    let (_g, root) = temp();
    let token = CancelToken::new();
    token.cancel();
    let result = scan_repositories(
        &root,
        &ScanOptions {
            cancel: Some(&token),
            ..ScanOptions::default()
        },
    );
    assert_eq!(result, Err(ScanCancelled));
}

// ---- symbolic links (Unix; creating links needs a privilege on Windows) ----

#[cfg(unix)]
mod links {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn scan_follows_a_link_to_a_folder_of_repositories() {
        let (_g, root) = temp();
        let (_g2, elsewhere) = temp();
        make_repo(&elsewhere, &["linked-repo"]);
        symlink(&elsewhere, root.join("projects")).unwrap();
        assert_eq!(
            paths_of(&root, &ScanOptions::default()),
            vec![root.join("projects").join("linked-repo")]
        );
    }

    #[test]
    fn scan_does_not_loop_on_a_link_to_one_of_its_own_ancestors() {
        let (_g, root) = temp();
        let repo = make_repo(&root, &["a", "repo"]);
        symlink(&root, root.join("a").join("back-to-root")).unwrap();
        let result = scan_repositories(&root, &ScanOptions::default()).unwrap();
        assert_eq!(
            result
                .repositories
                .into_iter()
                .map(|r| r.path)
                .collect::<Vec<_>>(),
            vec![repo]
        );
        assert_eq!(result.truncated_by, None);
    }

    #[test]
    fn scan_lists_a_repository_once_when_two_routes_lead_to_it() {
        let (_g, root) = temp();
        make_repo(&root, &["real", "repo"]);
        symlink(root.join("real"), root.join("alias")).unwrap();
        assert_eq!(paths_of(&root, &ScanOptions::default()).len(), 1);
    }

    #[test]
    fn scan_skips_links_when_asked_not_to_follow_them() {
        let (_g, root) = temp();
        let (_g2, elsewhere) = temp();
        make_repo(&elsewhere, &["linked-repo"]);
        symlink(&elsewhere, root.join("projects")).unwrap();
        let options = ScanOptions {
            follow_symlinks: false,
            ..ScanOptions::default()
        };
        assert!(paths_of(&root, &options).is_empty());
    }

    #[test]
    fn scan_ignores_a_broken_link_and_a_link_to_a_file() {
        let (_g, root) = temp();
        symlink(root.join("nowhere"), root.join("broken")).unwrap();
        fs::write(root.join("file.txt"), "x").unwrap();
        symlink(root.join("file.txt"), root.join("to-file")).unwrap();
        let kept = make_repo(&root, &["real"]);
        assert_eq!(paths_of(&root, &ScanOptions::default()), vec![kept]);
    }
}

// ---- extra edge cases (not in `$SRC`) ----

#[test]
fn scan_orders_names_case_insensitively_with_lower_case_first_on_a_tie() {
    let (_g, root) = temp();
    // Case-sensitive byte order would give Zed, alpha; a locale compare gives alpha, Zed.
    let z = make_repo(&root, &["Zed"]);
    let a = make_repo(&root, &["alpha"]);
    assert_eq!(paths_of(&root, &ScanOptions::default()), vec![a, z]);
}

#[test]
fn scan_same_name_in_two_parents_sorts_by_path() {
    let (_g, root) = temp();
    let second = make_repo(&root, &["b", "app"]);
    let first = make_repo(&root, &["a", "app"]);
    assert_eq!(paths_of(&root, &ScanOptions::default()), vec![first, second]);
}

#[test]
fn scan_keeps_the_alphabetically_first_repository_when_it_cuts_at_max_results() {
    let (_g, root) = temp();
    // Many same-depth repositories created in reverse: which one survives must not depend on the file system's order.
    for index in (0..30).rev() {
        make_repo(&root, &[&format!("repo-{index:02}")]);
    }
    let result = scan_repositories(
        &root,
        &ScanOptions {
            max_results: 1,
            ..ScanOptions::default()
        },
    )
    .unwrap();
    assert_eq!(result.repositories[0].name, "repo-00");
}

#[cfg(target_os = "linux")]
#[test]
fn scan_puts_lower_case_before_upper_case_for_the_same_name() {
    let (_g, root) = temp();
    // Needs a case-sensitive file system, which Linux has.
    let upper = make_repo(&root, &["Repo"]);
    let lower = make_repo(&root, &["repo"]);
    assert_eq!(paths_of(&root, &ScanOptions::default()), vec![lower, upper]);
}
