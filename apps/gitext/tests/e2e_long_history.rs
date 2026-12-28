//! Port of `long-history.test.ts` and of `idle-release.test.ts` case 1: a history longer than one page (1,000 commits). Scrolling to
//! the end reads the next page; every row stands where it belongs. The third original case (the reply of one IPC call) has no
//! counterpart: pages grow inside the core (`gx-feature-revisions` tests).
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Write;
use std::time::{Duration, Instant};

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;

const COMMITS: usize = 2600;
const ROW: f64 = 32.0;

/// `count` commits on `main` ("Commit 1" is the oldest), written by one `git fast-import`.
fn long_history(count: usize) -> TempRepo {
    let repo = TempRepo::in_folder("long-history").unwrap();
    let mut script = String::new();
    for n in 1..=count {
        let subject = format!("Commit {n}");
        // Each commit continues the branch from the one before it in this import.
        script += &format!(
            "commit refs/heads/main\ncommitter T <t@example.com> {} +0000\ndata {}\n{subject}\n",
            1_700_000_000 + n,
            subject.len()
        );
        script += &format!("M 644 inline file.txt\ndata {}\n{n}\n\n", n.to_string().len());
    }
    let mut git = std::process::Command::new("git")
        .args(["fast-import", "--quiet", "--force"])
        .current_dir(repo.path())
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    git.stdin.as_mut().unwrap().write_all(script.as_bytes()).unwrap();
    assert!(git.wait().unwrap().success());
    // The import writes no files: check them out, so there are no uncommitted rows.
    repo.git(&["checkout", "-q", "-f", "main"]).unwrap();
    repo
}

fn launch(repo: &TempRepo, name: &str, extra: &[(&str, &str)]) -> App {
    let mut env = repo.env();
    env.extend(extra.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())));
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env,
        args: vec![repo.path().to_string_lossy().into_owned()],
        data_dir: Some(temp_dir(name).unwrap()),
    })
    .unwrap();
    app.wait_for_id("row-commit").unwrap();
    app
}

/// The numbers of the "Commit n" rows on screen, top to bottom.
fn numbers(nodes: &[Node]) -> Vec<usize> {
    let mut rows: Vec<(f64, usize)> = nodes
        .iter()
        .filter(|n| n.id == "row-commit")
        .filter_map(|n| {
            Some((
                n.rect[1],
                n.label.as_deref()?.strip_prefix("Commit ")?.parse().ok()?,
            ))
        })
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, n)| n).collect()
}

fn wait_row(app: &mut App, subject: &str) {
    app.wait_for(&format!("the row {subject}"), |n: &[Node]| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some(subject))
    })
    .unwrap();
}

/// Scrolls to the end again and again until the oldest commit shows.
fn scroll_to_the_oldest(app: &mut App) {
    for _ in 0..40 {
        app.scroll_id("grid-rows", 200_000.0).unwrap();
        app.wait_idle().unwrap();
        if numbers(&app.inspect().unwrap().0).contains(&1) {
            return;
        }
    }
    panic!("the oldest commit never showed");
}

/// Scrolls up until the first row, `top`, shows.
fn to_the_top(app: &mut App, top: &str) {
    app.scroll_id("grid-rows", -400_000.0).unwrap();
    wait_row(app, top);
    app.wait_idle().unwrap();
}

/// The rows around row `index` are the commits `total - row`, one after the other.
fn seam(app: &mut App, index: usize, total: usize, top: &str) {
    to_the_top(app, top);
    app.scroll_id("grid-rows", (index as f64 - 3.0) * ROW).unwrap();
    wait_row(app, &format!("Commit {}", total - index));
    let shown = numbers(&app.inspect().unwrap().0);
    assert!(shown.len() > 5, "{shown:?}");
    assert!(shown.windows(2).all(|w| w[0] == w[1] + 1), "{shown:?}");
}

#[test]
fn lh_01_scrolling_reads_page_after_page_and_a_terminal_commit_keeps_them_in_order() {
    let repo = long_history(COMMITS);
    let mut app = launch(&repo, "long-1", &[]);
    // 1. Three pages: the whole history is reached by scrolling.
    scroll_to_the_oldest(&mut app);
    // 2. Around both seams every row is in its place.
    for index in [1000, 2000] {
        seam(&mut app, index, COMMITS, "Commit 2600");
    }
    // 3. A row near the top is picked; a branch made in a terminal changes the history and the row stays picked.
    to_the_top(&mut app, "Commit 2600");
    app.click_id_with_label("row-commit", "Commit 2597").unwrap();
    repo.git(&["branch", "made-in-a-terminal", "main~10"]).unwrap();
    app.wait_for("the new branch's label", |n: &[Node]| {
        n.iter().any(|x| {
            x.label
                .as_deref()
                .is_some_and(|l| l.contains("made-in-a-terminal"))
        })
    })
    .unwrap();
    app.wait_idle().unwrap();
    assert_eq!(
        app.label_of("commit-info-message")
            .unwrap()
            .as_deref()
            .map(str::trim),
        Some("Commit 2597")
    );
    // 4. A commit made in a terminal shows on top, and scrolling brings back all older rows in order.
    repo.commit_file("file.txt", "terminal\n", "Made from a terminal")
        .unwrap();
    wait_row(&mut app, "Made from a terminal");
    scroll_to_the_oldest(&mut app);
    seam(&mut app, 2000, COMMITS + 1, "Made from a terminal");
    assert!(app.quit().unwrap());
}

// Spec `browse-window.tsx`: "HEAD is older than the loaded window (e.g. switched to a stale branch): widen it"; the selection starts on
// HEAD's row, which is brought into view.
#[test]
fn lh_02_a_checked_out_commit_beyond_the_first_page_is_found_and_shown() {
    let repo = long_history(COMMITS);
    repo.git(&["checkout", "-q", "-b", "stale", "main~1500"]).unwrap();
    let mut app = launch(&repo, "long-2", &[]);
    // 1. At the start.
    wait_row(&mut app, "Commit 1100");
    app.wait_for("its details", |n: &[Node]| {
        n.iter().any(|x| {
            x.id == "commit-info-message" && x.label.as_deref().is_some_and(|l| l.trim() == "Commit 1100")
        })
    })
    .unwrap();
    // 2. After a checkout in a terminal, back to the newest commit and to the old one again.
    repo.git(&["checkout", "-q", "main"]).unwrap();
    wait_row(&mut app, "Commit 2600");
    repo.git(&["checkout", "-q", "stale"]).unwrap();
    wait_row(&mut app, "Commit 1100");
    assert!(app.quit().unwrap());
}

/// Live `git` processes started by the process `root`, at any depth.
fn git_children(root: u32) -> usize {
    let out = std::process::Command::new("ps")
        .args(["-axo", "pid=,ppid=,comm="])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let rows: Vec<(u32, u32, &str)> = text
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            Some((
                words.next()?.parse().ok()?,
                words.next()?.parse().ok()?,
                words.next()?,
            ))
        })
        .collect();
    let mut tree = std::collections::BTreeSet::from([root]);
    // A parent is not always listed before its child: walk until nothing new joins.
    loop {
        let before = tree.len();
        for (pid, parent, _) in &rows {
            if tree.contains(parent) {
                tree.insert(*pid);
            }
        }
        if tree.len() == before {
            break;
        }
    }
    rows.iter()
        .filter(|(pid, _, name)| tree.contains(pid) && name.rsplit('/').next() == Some("git"))
        .count()
}

fn wait_children(root: u32, what: &str, ok: impl Fn(usize) -> bool) {
    let start = Instant::now();
    while !ok(git_children(root)) {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "{what}: {}",
            git_children(root)
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[test]
fn lh_03_an_idle_app_stops_the_paused_git_log_and_a_scroll_reads_on() {
    // Core reads 256 KB ahead of the page: the rest of the history must be longer for git to wait.
    let repo = long_history(8000);
    let mut app = launch(&repo, "long-3", &[("GITEXT_IDLE_RELEASE_MS", "4000")]);
    let root = app.pid();
    // 1. The history read is open, paused after the first page.
    wait_children(root, "a paused git log", |n| n >= 1);
    // 2. Idle past the delay: none is left.
    wait_children(root, "no git after the idle delay", |n| n == 0);
    // 3. In use again: the rest of the history is read.
    scroll_to_the_oldest(&mut app);
    assert!(app.quit().unwrap());
}

/// The row `subject` is on screen and it is the selected one: the details show its message.
fn wait_shown_and_selected(app: &mut App, subject: &str) {
    app.wait_for(&format!("{subject} is selected and on screen"), |n: &[Node]| {
        let is_on_screen = n
            .iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some(subject));
        let is_selected = n.iter().any(|x| {
            x.id == "commit-info-message" && x.label.as_deref().is_some_and(|l| l.trim() == subject)
        });
        is_on_screen && is_selected
    })
    .unwrap_or_else(|e| {
        let (nodes, _, _) = app.inspect().unwrap();
        let details = app.label_of("commit-info-message").unwrap();
        panic!(
            "{e}; the details show {details:?}, the rows are {:?}",
            numbers(&nodes)
        );
    });
}

// Bug: a project opened with its checked-out commit below the first rows selected that commit but stayed at the top until Refresh.
// Spec `browse-window.tsx`: the first settled HEAD "has to be loaded and revealed".
#[test]
fn lh_04_opening_a_project_shows_the_commit_of_its_current_branch() {
    let first = long_history(300);
    first.git(&["checkout", "-q", "-b", "older", "main~200"]).unwrap();
    let second = long_history(400);
    second
        .git(&["checkout", "-q", "-b", "older", "main~250"])
        .unwrap();
    // 1. The project the app starts with.
    let mut app = launch(&first, "long-4", &[]);
    wait_shown_and_selected(&mut app, "Commit 100");
    // 2. Another project opened in the same window.
    app.fake_pick_folder(second.path()).unwrap();
    app.open_picked("repo-tab-add").unwrap();
    wait_shown_and_selected(&mut app, "Commit 150");
    assert!(app.quit().unwrap());
}

// `left-panel.test.ts` "clicking a branch or a tag jumps the grid to its commit", the tag half; `repo-objects-tree.tsx` `handleSelect`.
#[test]
fn lh_05_a_click_on_a_tag_goes_to_its_commit() {
    let repo = long_history(1300);
    repo.git(&["tag", "v-light", "main~300"]).unwrap();
    // An annotated tag is an object of its own: the grid must go to the commit it names.
    repo.git(&["tag", "-a", "-m", "Release", "v-annotated", "main~600"])
        .unwrap();
    // Older than the first page of 1,000.
    repo.git(&["tag", "rel/deep", "main~1200"]).unwrap();
    // A tag of a file has no row at all.
    repo.git(&["tag", "v-file", "main:file.txt"]).unwrap();
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap();
    let mut app = launch(&repo, "long-5", &[]);
    wait_shown_and_selected(&mut app, "Commit 1300");
    if !app.has_id("tag:v-light").unwrap() {
        app.click_id("twisty:root:tags").unwrap();
    }
    app.wait_for_id("tag:v-light").unwrap();
    // 1. A plain tag and an annotated one.
    app.click_id("tag:v-light").unwrap();
    wait_shown_and_selected(&mut app, "Commit 1000");
    app.click_id("tag:v-annotated").unwrap();
    wait_shown_and_selected(&mut app, "Commit 700");
    // 2. The same tag again, after the grid was scrolled away.
    app.scroll_id("grid-rows", -400_000.0).unwrap();
    wait_row(&mut app, "Commit 1300");
    app.click_id("tag:v-annotated").unwrap();
    wait_shown_and_selected(&mut app, "Commit 700");
    // 3. A tag in a folder, beyond the loaded page.
    app.click_id("twisty:folder:tag:rel").unwrap();
    app.wait_for_id("tag:rel/deep").unwrap();
    app.wait_idle().unwrap();
    app.click_id("tag:rel/deep").unwrap();
    wait_shown_and_selected(&mut app, "Commit 100");
    // 4. No commit to go to: said in a notice, and the selection stays.
    app.click_id("tag:v-file").unwrap();
    app.wait_for("the notice", |n: &[Node]| {
        n.iter().any(|x| {
            x.label
                .as_deref()
                .is_some_and(|l| l.contains("That revision is not in the list with the current filter."))
        })
    })
    .unwrap();
    wait_shown_and_selected(&mut app, "Commit 100");
    // 5. Looking is not checking out.
    assert_eq!(repo.git(&["rev-parse", "HEAD"]).unwrap(), head);
    assert_eq!(repo.git(&["branch", "--show-current"]).unwrap().trim(), "main");
    assert!(app.quit().unwrap());
}

// `left-panel.test.ts` "clicking a branch or a tag jumps the grid to its commit", the branch half; `refForNode` (local and remote ones).
#[test]
fn lh_06_a_click_on_a_remote_or_local_branch_goes_to_its_commit() {
    let repo = long_history(1300);
    repo.git(&["remote", "add", "origin", "/nowhere/origin.git"])
        .unwrap();
    // The same name here and on the remote, at different commits: each row goes to its own.
    repo.git(&["branch", "topic", "main~150"]).unwrap();
    for (name, at) in [("topic", "main~300"), ("feature/deep", "main~1200")] {
        repo.git(&["update-ref", &format!("refs/remotes/origin/{name}"), at])
            .unwrap();
    }
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap();
    let mut app = launch(&repo, "long-6", &[]);
    wait_shown_and_selected(&mut app, "Commit 1300");
    app.wait_for_id("remote:origin").unwrap();
    app.wait_idle().unwrap();
    // 1. The remote itself names no commit: the graph stays.
    app.click_id("remote:origin").unwrap();
    app.wait_idle().unwrap();
    wait_shown_and_selected(&mut app, "Commit 1300");
    // 2. A remote branch, then the local one of the same name.
    if !app.has_id("remote-branch:origin/topic").unwrap() {
        app.click_id("twisty:remote:origin").unwrap();
    }
    app.wait_for_id("remote-branch:origin/topic").unwrap();
    app.wait_idle().unwrap();
    app.click_id("remote-branch:origin/topic").unwrap();
    wait_shown_and_selected(&mut app, "Commit 1000");
    app.click_id("branch:topic").unwrap();
    wait_shown_and_selected(&mut app, "Commit 1150");
    // 3. A remote branch in a folder, beyond the loaded page.
    app.click_id("twisty:folder:remote-origin:feature").unwrap();
    app.wait_for_id("remote-branch:origin/feature/deep").unwrap();
    app.wait_idle().unwrap();
    app.click_id("remote-branch:origin/feature/deep").unwrap();
    wait_shown_and_selected(&mut app, "Commit 100");
    // 4. Looking is not checking out.
    assert_eq!(repo.git(&["rev-parse", "HEAD"]).unwrap(), head);
    assert_eq!(repo.git(&["branch", "--show-current"]).unwrap().trim(), "main");
    assert!(app.quit().unwrap());
}
