//! Tests ported from `$SRC` `packages/node/test/git-discovery.test.ts` plus edge cases: the lookup behind a launcher is
//! driven by a table of answers instead of a real git, so every branch is reachable on any machine.
// Test code asserts with unwrap/expect/panic: a failure must stop the test with a message.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::RefCell;
use std::collections::HashMap;

use gx_platform::git_discovery::{
    discover_git, resolve_direct_git, windows_path_prepend_for, DiscoveredGit, DiscoveryDeps,
    DiscoveryPlatform, SystemDiscoveryDeps,
};

const EXEC_PATH: &str = "/Applications/Xcode.app/Contents/Developer/usr/libexec/git-core";

fn direct() -> String {
    format!("{EXEC_PATH}/git")
}

fn launcher() -> DiscoveredGit {
    DiscoveredGit {
        path: "git".into(),
        version: "git version 2.47.1".into(),
        launcher_path: None,
        path_prepend: Vec::new(),
    }
}

/// Answers what git would, from a table keyed by `<path> <args>`; anything not listed fails to run.
struct FakeDeps {
    answers: HashMap<String, String>,
    executable: Vec<String>,
    asked: RefCell<Vec<String>>,
}

impl DiscoveryDeps for FakeDeps {
    fn run(&self, git_path: &str, args: &[&str]) -> Option<String> {
        let key = format!("{git_path} {}", args.join(" "));
        self.asked.borrow_mut().push(key.clone());
        self.answers.get(&key).cloned()
    }

    fn is_executable(&self, path: &str) -> bool {
        self.executable.iter().any(|candidate| candidate == path)
    }
}

fn fake(answers: &[(String, &str)], executable: &[String]) -> FakeDeps {
    FakeDeps {
        answers: answers
            .iter()
            .map(|(k, v)| (k.clone(), (*v).to_owned()))
            .collect(),
        executable: executable.to_vec(),
        asked: RefCell::new(Vec::new()),
    }
}

/// The table where the candidate is the same git as the launcher.
fn matching() -> Vec<(String, &'static str)> {
    vec![
        ("git --exec-path".to_owned(), EXEC_PATH),
        (format!("{} --version", direct()), "git version 2.47.1"),
        (format!("{} --exec-path", direct()), EXEC_PATH),
    ]
}

fn no_env() -> HashMap<String, String> {
    HashMap::new()
}

fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn discovery_replaces_the_launcher_with_the_real_binary_when_it_is_the_same_git() {
    let resolved = resolve_direct_git(
        launcher(),
        DiscoveryPlatform::Mac,
        &fake(&matching(), &[direct()]),
        &no_env(),
    );
    assert_eq!(
        resolved,
        DiscoveredGit {
            path: direct(),
            version: "git version 2.47.1".into(),
            launcher_path: Some("git".into()),
            path_prepend: Vec::new()
        }
    );
}

#[test]
fn discovery_keeps_the_launcher_when_the_candidate_reports_a_different_version() {
    let mut table = matching();
    table[1].1 = "git version 2.39.0";
    assert_eq!(
        resolve_direct_git(
            launcher(),
            DiscoveryPlatform::Mac,
            &fake(&table, &[direct()]),
            &no_env()
        ),
        launcher()
    );
}

#[test]
fn discovery_keeps_the_launcher_when_the_candidate_reports_a_different_exec_path() {
    let mut table = matching();
    table[2].1 = "/somewhere/else/git-core";
    assert_eq!(
        resolve_direct_git(
            launcher(),
            DiscoveryPlatform::Mac,
            &fake(&table, &[direct()]),
            &no_env()
        ),
        launcher()
    );
}

#[test]
fn discovery_keeps_the_launcher_when_the_candidate_is_missing_or_not_executable() {
    assert_eq!(
        resolve_direct_git(
            launcher(),
            DiscoveryPlatform::Mac,
            &fake(&matching(), &[]),
            &no_env()
        ),
        launcher()
    );
}

#[test]
fn discovery_keeps_the_launcher_when_exec_path_fails_or_prints_nothing() {
    assert_eq!(
        resolve_direct_git(
            launcher(),
            DiscoveryPlatform::Mac,
            &fake(&[], &[direct()]),
            &no_env()
        ),
        launcher()
    );
    assert_eq!(
        resolve_direct_git(
            launcher(),
            DiscoveryPlatform::Mac,
            &fake(&[("git --exec-path".to_owned(), "")], &[direct()]),
            &no_env()
        ),
        launcher()
    );
}

#[test]
fn discovery_keeps_the_launcher_when_the_exec_path_is_relative() {
    let table = [
        ("git --exec-path".to_owned(), "libexec/git-core"),
        ("libexec/git-core/git --version".to_owned(), "git version 2.47.1"),
        ("libexec/git-core/git --exec-path".to_owned(), "libexec/git-core"),
    ];
    assert_eq!(
        resolve_direct_git(
            launcher(),
            DiscoveryPlatform::Mac,
            &fake(&table, &["libexec/git-core/git".to_owned()]),
            &no_env()
        ),
        launcher()
    );
}

#[test]
fn discovery_is_off_on_windows_by_default() {
    let deps = fake(&[], &[]);
    let found = DiscoveredGit {
        path: "git".into(),
        version: "v".into(),
        launcher_path: None,
        path_prepend: Vec::new(),
    };
    assert_eq!(
        resolve_direct_git(found.clone(), DiscoveryPlatform::Windows, &deps, &no_env()),
        found
    );
    assert!(deps.asked.borrow().is_empty(), "git must not even be asked");
}

#[test]
fn discovery_on_windows_with_the_opt_in_spawns_the_inner_binary_and_prepends_the_launchers_folders() {
    let exec = "C:\\Program Files\\Git\\mingw64\\libexec\\git-core";
    let inner = format!("{exec}\\git.exe");
    let table = [
        ("git --exec-path".to_owned(), exec),
        (format!("{inner} --version"), "v"),
        (format!("{inner} --exec-path"), exec),
    ];
    let found = DiscoveredGit {
        path: "git".into(),
        version: "v".into(),
        launcher_path: None,
        path_prepend: Vec::new(),
    };
    let resolved = resolve_direct_git(
        found,
        DiscoveryPlatform::Windows,
        &fake(&table, std::slice::from_ref(&inner)),
        &env(&[("GITEXT_DIRECT_GIT", "1")]),
    );
    assert_eq!(resolved.path, inner);
    assert_eq!(
        resolved.path_prepend,
        [
            "C:\\Program Files\\Git\\mingw64\\bin",
            "C:\\Program Files\\Git\\usr\\bin"
        ]
    );
}

#[test]
fn discovery_can_be_turned_off_everywhere() {
    assert_eq!(
        resolve_direct_git(
            launcher(),
            DiscoveryPlatform::Mac,
            &fake(&matching(), &[direct()]),
            &env(&[("GITEXT_DIRECT_GIT", "0")])
        ),
        launcher()
    );
}

#[test]
fn discovery_derives_mingw64_bin_and_usr_bin_from_the_exec_path() {
    assert_eq!(
        windows_path_prepend_for("D:\\tools\\Git\\mingw64\\libexec\\git-core"),
        ["D:\\tools\\Git\\mingw64\\bin", "D:\\tools\\Git\\usr\\bin"]
    );
}

#[test]
fn discovery_finds_a_working_git_binary_in_this_environment() {
    let discovered = discover_git(
        gx_platform::git_discovery::current_platform(),
        &SystemDiscoveryDeps,
        &std::env::vars().collect(),
    )
    .unwrap();
    assert!(discovered.version.contains("git version"), "{discovered:?}");
}

#[test]
fn discovery_edge_path_lookup_comes_first_and_well_known_paths_are_tried_in_order() {
    // `git` on PATH answers: nothing else is asked
    let on_path = fake(&[("git --version".to_owned(), "git version 2.50.0")], &[]);
    assert_eq!(
        discover_git(
            DiscoveryPlatform::Linux,
            &on_path,
            &env(&[("GITEXT_DIRECT_GIT", "0")])
        )
        .unwrap()
        .path,
        "git"
    );
    // PATH has no git: the first well-known location that exists AND answers wins; a non-executable one is skipped
    let table = [("/usr/local/bin/git --version".to_owned(), "git version 2.40.0")];
    let found = discover_git(
        DiscoveryPlatform::Linux,
        &fake(&table, &["/usr/local/bin/git".to_owned()]),
        &env(&[("GITEXT_DIRECT_GIT", "0")]),
    )
    .unwrap();
    assert_eq!(
        (found.path.as_str(), found.version.as_str()),
        ("/usr/local/bin/git", "git version 2.40.0")
    );
    // An existing file that fails to answer is skipped too; nothing at all gives None
    let silent = fake(&[], &["/usr/bin/git".to_owned(), "/usr/local/bin/git".to_owned()]);
    assert_eq!(discover_git(DiscoveryPlatform::Linux, &silent, &no_env()), None);
    // The macOS and Windows lists
    let mac = fake(
        &[("/opt/homebrew/bin/git --version".to_owned(), "git version 2.51.0")],
        &["/opt/homebrew/bin/git".to_owned()],
    );
    assert_eq!(
        discover_git(DiscoveryPlatform::Mac, &mac, &env(&[("GITEXT_DIRECT_GIT", "0")]))
            .unwrap()
            .path,
        "/opt/homebrew/bin/git"
    );
    let windows = fake(
        &[(
            "C:\\Program Files (x86)\\Git\\cmd\\git.exe --version".to_owned(),
            "git version 2.49.0",
        )],
        &["C:\\Program Files (x86)\\Git\\cmd\\git.exe".to_owned()],
    );
    assert_eq!(
        discover_git(DiscoveryPlatform::Windows, &windows, &no_env())
            .unwrap()
            .path,
        "C:\\Program Files (x86)\\Git\\cmd\\git.exe"
    );
}

#[test]
fn discovery_edge_posix_exec_path_is_normalized_before_the_check() {
    // `git --exec-path` may print a trailing slash or a doubled one; the candidate is the normalized join
    let table = [
        ("git --exec-path".to_owned(), "/usr/lib/git-core//"),
        ("/usr/lib/git-core/git --version".to_owned(), "git version 2.47.1"),
        (
            "/usr/lib/git-core/git --exec-path".to_owned(),
            "/usr/lib/git-core//",
        ),
    ];
    let resolved = resolve_direct_git(
        launcher(),
        DiscoveryPlatform::Linux,
        &fake(&table, &["/usr/lib/git-core/git".to_owned()]),
        &no_env(),
    );
    assert_eq!(resolved.path, "/usr/lib/git-core/git");
}

#[test]
fn discovery_edge_the_real_system_answers_for_the_trait_helpers() {
    let deps = SystemDiscoveryDeps;
    assert!(deps
        .run("git", &["--version"])
        .unwrap()
        .starts_with("git version"));
    assert_eq!(deps.run("git", &["definitely-not-a-subcommand"]), None);
    assert_eq!(deps.run("/definitely/not/here", &["--version"]), None);
    assert!(!deps.is_executable("/definitely/not/here"));
    assert!(
        !deps.is_executable("/tmp"),
        "a directory is not an executable file"
    );
}
