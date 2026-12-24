//! E2E suite `dashboard` (card P5-06): the Dashboard's recent list, search, rail and the context menu of a repository row.
//!
//! Ported from the original's native-layout Dashboard cases: `native-dashboard.test.ts` (list order, search, the row menu and "Show in
//! folder", Pin / Unpin, Remove, a click opening the repository) and the cases of `dashboard.test.ts` that do not depend on the classic
//! layout (empty state, the menu's "Open"), plus the Categories flows of `dashboard.tsx` `repoMenu` / `addCategory`, whose original cases
//! are skipped in the native layout because they read group captions that layout does not draw.
//! Adaptations, each because of how the Rust window differs from the browser one:
//! - the history is made with `recent.recordOpened` (what opening a repository does), so no tab is open when the Dashboard shows;
//! - "Show in folder": the original stubs Electron's `shell.showItemInFolder`; the e2e build records what core asks the OS to reveal in
//!   the file named by `GITEXT_E2E_REVEAL_LOG`, so the Finder never opens;
//! - the native layout has no group captions, so a category shows only in the order of the list (categories first, alphabetical) and in
//!   the check mark of the cascade, which the Rust menu draws without a node: the order is what these cases read.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);
/// The left edge of the rail's column: rows left of it are the main list's, rows right of it the Pinned list's.
const RAIL_X: f64 = 988.0;

/// A started app, its repositories and the file its OS service records reveals in.
struct Session {
    app: App,
    /// `alpha-repo`, `beta-repo`, `gamma-repo`, opened in that order of age: alpha is the most recent.
    repos: Vec<PathBuf>,
    reveal_log: PathBuf,
    /// Keeps the isolated home alive for as long as the app runs.
    _home: TempRepo,
}

/// Runs `git <args>` in `dir` with the isolated environment.
fn git(env: &[(String, String)], dir: &Path, args: &[&str]) {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} in {dir:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A real repository (one commit) at `parent/<name>`.
fn init_repo(env: &[(String, String)], parent: &Path, name: &str) -> PathBuf {
    let dir = parent.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(&dir)
            .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?} in {dir:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    run(&["init", "-q", "-b", "main"]);
    run(&["config", "user.email", "e2e@example.com"]);
    run(&["config", "user.name", "E2E Tester"]);
    std::fs::write(dir.join("README.md"), format!("# {name}\n")).unwrap();
    run(&["add", "."]);
    run(&["commit", "-q", "-m", "Initial commit"]);
    dir
}

/// Starts the app and makes the history of `names` (the first is the most recent), leaving the Dashboard on screen. With no names the
/// history is empty.
fn launch(test: &str, names: &[&str]) -> Session {
    launch_with(test, names, false)
}

/// [`launch`]; with `in_home` the repositories are made under the app's home folder (`<home>/projects/<name>`), so their paths are
/// shown with a `~`. A name written `name@branch` is a repository on that branch.
fn launch_with(test: &str, names: &[&str], in_home: bool) -> Session {
    let data = temp_dir(&format!("{test}-data")).unwrap();
    let home = TempRepo::in_folder(&format!("gitext-e2e-{test}-home")).unwrap();
    let reveal_log = data.join("reveals.log");
    let mut env = home.env();
    env.push((
        "GITEXT_E2E_REVEAL_LOG".to_owned(),
        reveal_log.to_string_lossy().into_owned(),
    ));
    let parent = if in_home {
        let home_dir = env.iter().find(|(k, _)| k == "HOME").unwrap().1.clone();
        let parent = PathBuf::from(home_dir).join("projects");
        std::fs::create_dir_all(&parent).unwrap();
        parent
    } else {
        temp_dir(&format!("{test}-repos")).unwrap()
    };
    let repos: Vec<PathBuf> = names
        .iter()
        .map(|n| {
            let (name, branch) = n.split_once('@').map_or((*n, None), |(a, b)| (a, Some(b)));
            let dir = init_repo(&env, &parent, name);
            if let Some(branch) = branch {
                git(&env, &dir, &["checkout", "-q", "-b", branch]);
            }
            dir
        })
        .collect();
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env,
        args: vec![],
        data_dir: Some(data),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": WINDOW.0, "height": WINDOW.1 }))
        .unwrap();
    app.wait_for_id("dashboard").unwrap();
    // The oldest first: each one recorded is put at the head of the list, as opening a repository does.
    for repo in repos.iter().rev() {
        app.engine_execute("recent.recordOpened", json!(repo.to_string_lossy()))
            .unwrap();
        // Two records in the same millisecond would tie.
        std::thread::sleep(Duration::from_millis(5));
    }
    app.wait_idle().unwrap();
    Session {
        app,
        repos,
        reveal_log,
        _home: home,
    }
}

/// The text of a path as the rows are named by it.
fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The rows (`dashboard-repo`) of the main list, top to bottom, by path.
fn list_paths(nodes: &[Node]) -> Vec<String> {
    column(nodes, |left| left < RAIL_X)
}

/// The rows of the Pinned list, top to bottom, by path.
fn rail_paths(nodes: &[Node]) -> Vec<String> {
    column(nodes, |left| left >= RAIL_X)
}

fn column(nodes: &[Node], keep: impl Fn(f64) -> bool) -> Vec<String> {
    let mut rows: Vec<&Node> = nodes
        .iter()
        .filter(|n| n.id == "dashboard-repo" && keep(n.rect[0]))
        .collect();
    rows.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    rows.iter().filter_map(|n| n.label.clone()).collect()
}

/// Waits until the main list is `expected`, top to bottom.
fn wait_list(app: &mut App, expected: &[String]) {
    let what = format!("the list to be {expected:?}");
    app.wait_for(&what, |n| list_paths(n) == expected).unwrap();
}

/// The node `id`, which must be on screen once.
fn node(app: &mut App, id: &str) -> Node {
    let (nodes, _, _) = app.inspect().unwrap();
    let mut found: Vec<Node> = nodes.into_iter().filter(|n| n.id == id).collect();
    assert_eq!(found.len(), 1, "{id}: {} nodes", found.len());
    found.remove(0)
}

/// The one node `id` whose label is `label`.
fn node_labelled(app: &mut App, id: &str, label: &str) -> Node {
    let (nodes, _, _) = app.inspect().unwrap();
    let mut found: Vec<Node> = nodes
        .into_iter()
        .filter(|n| n.id == id && n.label.as_deref() == Some(label))
        .collect();
    assert_eq!(found.len(), 1, "{id} {label}: {} nodes", found.len());
    found.remove(0)
}

/// Replaces what the field `id` holds with `text`: a click, select all, then typing over it.
fn replace_text(app: &mut App, id: &str, text: &str) {
    app.click_id(id).unwrap();
    app.key("A", true, false, false).unwrap();
    app.key("Backspace", false, false, false).unwrap();
    if !text.is_empty() {
        app.call("ui.text", json!({ "text": text })).unwrap();
    }
    app.wait_settled().unwrap();
}

/// Right-clicks the row of `path` and waits for its menu.
fn open_menu(app: &mut App, path: &Path) {
    app.right_click_id_with_label("dashboard-repo", &text(path))
        .unwrap();
    app.wait_for_id("dashboard-menu").unwrap();
}

/// Right-clicks the row of `path` and picks `row` of its menu.
fn pick(app: &mut App, path: &Path, row: &str) {
    open_menu(app, path);
    app.click_id(&format!("dashboard-menu-{row}")).unwrap();
}

/// Right-clicks the row of `path`, opens "Categories" and picks `row` of the cascade.
fn pick_category(app: &mut App, path: &Path, row: &str) {
    open_menu(app, path);
    app.click_id("dashboard-menu-categories").unwrap();
    app.wait_for_id("dashboard-menu-cascade").unwrap();
    app.click_id(&format!("dashboard-menu-{row}")).unwrap();
}

/// Types `name` in the Prompt that "Add new…" opened and presses OK.
fn answer_category(app: &mut App, name: &str) {
    app.wait_for_id("prompt-dialog").unwrap();
    app.type_into("prompt-input", name).unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait("the prompt to close", |n| {
        !n.iter().any(|x| x.id == "prompt-dialog")
    });
}

trait Waits {
    fn wait(&mut self, what: &str, predicate: impl Fn(&[Node]) -> bool);
}

impl Waits for App {
    fn wait(&mut self, what: &str, predicate: impl Fn(&[Node]) -> bool) {
        self.wait_for(what, predicate).unwrap();
        self.wait_idle().unwrap();
    }
}

/// `dashboard.test.ts` "shows the empty state … when there is no history".
#[test]
fn dash_01_empty_state() {
    let mut s = launch("dash01", &[]);
    let app = &mut s.app;
    // 1. The list holds the empty sentence and no row (the original reads it from the list's text; here the sentence is the node
    //    `dashboard-empty`).
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(list_paths(&nodes).is_empty() && rail_paths(&nodes).is_empty());
    let sentence = app.labels_of_all("dashboard-empty").unwrap();
    assert_eq!(sentence.len(), 1, "the empty sentence: {sentence:?}");
    assert!(sentence[0].contains("No repositories yet"), "{sentence:?}");
    // 2. The search box and the three start links are there.
    for id in [
        "dashboard-search",
        "dashboard-open",
        "dashboard-clone",
        "dashboard-create",
    ] {
        assert!(app.has_id(id).unwrap(), "{id}");
    }
}

/// `native-dashboard.test.ts` "lists each repository as a row … the most recently opened one first".
#[test]
fn dash_02_the_most_recent_repository_is_listed_first() {
    let mut s = launch("dash02", &["alpha-repo", "beta-repo", "gamma-repo"]);
    let expected: Vec<String> = s.repos.iter().map(|p| text(p)).collect();
    wait_list(&mut s.app, &expected);
    let (nodes, _, _) = s.app.inspect().unwrap();
    assert!(rail_paths(&nodes).is_empty(), "nothing is pinned yet");
    assert!(expected[0].ends_with("alpha-repo"));
}

/// `dashboard.test.ts` "the search box filters by path, ignoring case, and shows the empty message when nothing matches".
#[test]
fn dash_03_the_search_filters_by_path_ignoring_case() {
    let mut s = launch("dash03", &["alpha-repo", "beta-repo", "gamma-repo"]);
    let all: Vec<String> = s.repos.iter().map(|p| text(p)).collect();
    wait_list(&mut s.app, &all);
    let app = &mut s.app;
    // 0. With rows listed there is no sentence.
    assert!(!app.has_id("dashboard-empty").unwrap());
    // 1. "BETA" keeps the one whose path holds "beta", in any case.
    replace_text(app, "dashboard-search", "BETA");
    wait_list(app, &[all[1].clone()]);
    // 2. Nothing matches: no row, and the list says so.
    replace_text(app, "dashboard-search", "zzz-none");
    wait_list(app, &[]);
    let sentence = app.labels_of_all("dashboard-empty").unwrap();
    assert!(
        sentence.len() == 1 && sentence[0].contains("No repositories yet"),
        "no empty sentence for a filter that matches nothing: {sentence:?}"
    );
    // 3. Cleared: everything is back.
    replace_text(app, "dashboard-search", "");
    wait_list(app, &all);
}

/// `dashboard.test.ts` / `native-dashboard.test.ts` "a row's menu has Open, Show in folder, Pin, Categories and Remove".
#[test]
fn dash_04_a_rows_menu_has_five_entries_and_escape_closes_it() {
    let mut s = launch("dash04", &["alpha-repo", "beta-repo"]);
    let alpha = s.repos[0].clone();
    let app = &mut s.app;
    open_menu(app, &alpha);
    for row in ["open", "show", "pin", "categories", "remove"] {
        let labels = app.labels_of_all(&format!("dashboard-menu-{row}")).unwrap();
        assert_eq!(labels.len(), 1, "{row}: {labels:?}");
    }
    let labels: Vec<String> = ["open", "show", "pin", "categories", "remove"]
        .iter()
        .map(|r| {
            app.labels_of_all(&format!("dashboard-menu-{r}"))
                .unwrap()
                .remove(0)
        })
        .collect();
    assert_eq!(
        labels,
        [
            "Open",
            "Show in folder",
            "Pin to top",
            "Categories",
            "Remove project from the list"
        ]
    );
    // Escape closes it and does nothing else.
    app.key("Escape", false, false, false).unwrap();
    app.wait("the menu to close", |n| {
        !n.iter().any(|x| x.id == "dashboard-menu")
    });
    assert_eq!(list_paths(&app.inspect().unwrap().0).len(), 2);
}

/// `native-dashboard.test.ts` "Show in folder reveals it" (`showItemInFolder`, stubbed there; recorded here).
#[test]
fn dash_05_show_in_folder_reveals_the_repository() {
    let mut s = launch("dash05", &["alpha-repo", "beta-repo"]);
    let alpha = s.repos[0].clone();
    let log = s.reveal_log.clone();
    assert!(!log.exists(), "nothing was revealed yet");
    pick(&mut s.app, &alpha, "show");
    // The menu closes, and the OS service was asked to show exactly that folder.
    s.app.wait("the menu to close", |n| {
        !n.iter().any(|x| x.id == "dashboard-menu")
    });
    let start = Instant::now();
    let asked = loop {
        if let Ok(text) = std::fs::read_to_string(&log) {
            break text;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "no reveal was asked of the OS"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(asked, format!("{}\n", text(&alpha)));
}

/// `native-dashboard.test.ts` "Pin moves a repository into the rail's Pinned list; Unpin returns it to the list".
#[test]
fn dash_06_pin_moves_a_repository_to_the_rail_and_unpin_returns_it() {
    let mut s = launch("dash06", &["alpha-repo", "beta-repo", "gamma-repo"]);
    let all: Vec<String> = s.repos.iter().map(|p| text(p)).collect();
    let beta = s.repos[1].clone();
    wait_list(&mut s.app, &all);
    let app = &mut s.app;
    // 1. Pin: the rail lists it, the main list no longer repeats it.
    pick(app, &beta, "pin");
    app.wait("beta in the rail", |n| rail_paths(n) == [all[1].clone()]);
    wait_list(app, &[all[0].clone(), all[2].clone()]);
    // 2. Its menu now offers Unpin, and doing it returns the row to the list, in its place by age.
    open_menu(app, &beta);
    assert_eq!(
        app.label_of("dashboard-menu-pin").unwrap().as_deref(),
        Some("Unpin from top")
    );
    app.click_id("dashboard-menu-pin").unwrap();
    app.wait("the rail to be empty", |n| rail_paths(n).is_empty());
    wait_list(app, &all);
}

/// `native-dashboard.test.ts` "Remove drops one entry from the list without touching the folder".
#[test]
fn dash_07_remove_drops_one_entry_and_keeps_the_folder() {
    let mut s = launch("dash07", &["alpha-repo", "beta-repo", "gamma-repo"]);
    let all: Vec<String> = s.repos.iter().map(|p| text(p)).collect();
    let beta = s.repos[1].clone();
    wait_list(&mut s.app, &all);
    pick(&mut s.app, &beta, "remove");
    wait_list(&mut s.app, &[all[0].clone(), all[2].clone()]);
    // The folder and its repository are untouched.
    assert!(beta.join(".git").is_dir() && beta.join("README.md").is_file());
}

/// `native-dashboard.test.ts` "clicking a row opens the repository in the browse window".
#[test]
fn dash_08_clicking_a_row_opens_the_repository() {
    let mut s = launch("dash08", &["alpha-repo", "beta-repo"]);
    let alpha = s.repos[0].clone();
    s.app
        .click_id_with_label("dashboard-repo", &text(&alpha))
        .unwrap();
    s.app.wait_for_id("toolbar-commit").unwrap();
    s.app.wait_idle().unwrap();
    assert!(!s.app.has_id("dashboard").unwrap(), "the Dashboard is gone");
    assert_eq!(s.app.label_of("repo-tab").unwrap().as_deref(), Some("alpha-repo"));
}

/// `dashboard.test.ts` "the context menu's Open entry opens the repository too".
#[test]
fn dash_09_the_menus_open_entry_opens_the_repository() {
    let mut s = launch("dash09", &["alpha-repo", "beta-repo"]);
    let beta = s.repos[1].clone();
    pick(&mut s.app, &beta, "open");
    s.app.wait_for_id("toolbar-commit").unwrap();
    s.app.wait_idle().unwrap();
    assert!(!s.app.has_id("dashboard").unwrap());
    assert_eq!(s.app.label_of("repo-tab").unwrap().as_deref(), Some("beta-repo"));
    assert!(!s.app.has_id("dashboard-menu").unwrap(), "the menu closed");
}

/// `dashboard.tsx` `repoMenu` / `addCategory`: "Categories ▸ Add new…" asks for a name and the repository joins that category (a
/// category's rows come before the others in the list); the cascade then offers the category, and "(none)" takes it out; a name that
/// exists is refused in the Prompt (its OK is off) and Escape creates nothing.
#[test]
fn dash_10_categories_group_the_list_and_a_duplicate_name_is_refused() {
    let mut s = launch("dash10", &["alpha-repo", "beta-repo", "gamma-repo"]);
    let all: Vec<String> = s.repos.iter().map(|p| text(p)).collect();
    let (alpha, beta, gamma) = (s.repos[0].clone(), s.repos[1].clone(), s.repos[2].clone());
    wait_list(&mut s.app, &all);
    let app = &mut s.app;
    // 1. "Add new…" on gamma: the Prompt, and after OK gamma is the first row (the "Work" category comes before the rest).
    pick_category(app, &gamma, "cat-add");
    app.wait_for_id("prompt-dialog").unwrap();
    assert!(
        !app.has_id("prompt-error").unwrap(),
        "nothing is said before typing"
    );
    answer_category(app, "Work");
    wait_list(app, &[all[2].clone(), all[0].clone(), all[1].clone()]);
    // 2. The cascade of another repository offers "Work"; picking it puts alpha with gamma, by age (alpha is the newer).
    pick_category(app, &alpha, "cat:Work");
    wait_list(app, &[all[0].clone(), all[2].clone(), all[1].clone()]);
    // 3. "(none)" takes alpha out again.
    pick_category(app, &alpha, "cat-none");
    wait_list(app, &[all[2].clone(), all[0].clone(), all[1].clone()]);
    // 4. "Add new…" on beta with the name "Work": refused in the Prompt, whose OK is off.
    pick_category(app, &beta, "cat-add");
    app.wait_for_id("prompt-dialog").unwrap();
    replace_text(app, "prompt-input", "Work");
    app.wait_for_id("prompt-error").unwrap();
    assert_eq!(
        app.label_of("prompt-error").unwrap().as_deref(),
        Some("That category already exists.")
    );
    assert!(
        !node(app, "dialog-ok").enabled,
        "OK is off for a name that exists"
    );
    // 5. Enter does not submit it either; Escape cancels and nothing changes.
    app.key("Enter", false, false, false).unwrap();
    assert!(
        app.has_id("prompt-dialog").unwrap(),
        "Enter on a refused name keeps the Prompt"
    );
    app.key("Escape", false, false, false).unwrap();
    app.wait("the prompt to close", |n| {
        !n.iter().any(|x| x.id == "prompt-dialog")
    });
    wait_list(app, &[all[2].clone(), all[0].clone(), all[1].clone()]);
    // 6. A name with other letters is accepted (the exact text is what is compared), and a blank one makes nothing.
    pick_category(app, &beta, "cat-add");
    answer_category(app, "work");
    // "work" sorts after "Work": gamma, then beta, then alpha.
    wait_list(app, &[all[2].clone(), all[1].clone(), all[0].clone()]);
}

/// `menu.tsx` `MenuPopup`: the menu opens with its corner at the pointer and slides inside the window; its submenu starts at the
/// "Categories" row's right edge, level with the row, and flips to the parent's left when there is no room on the right.
#[test]
fn dash_11_the_menu_opens_at_the_pointer_and_stays_inside_the_window() {
    let mut s = launch("dash11", &["alpha-repo", "beta-repo"]);
    let (alpha, beta) = (s.repos[0].clone(), s.repos[1].clone());
    let all: Vec<String> = s.repos.iter().map(|p| text(p)).collect();
    wait_list(&mut s.app, &all);
    let app = &mut s.app;
    // 1. In the list: the box's corner is where the pointer was (the middle of the row).
    let row = node_labelled(app, "dashboard-repo", &all[0]);
    open_menu(app, &alpha);
    let menu = node(app, "dashboard-menu");
    let (x, y) = (
        (row.rect[0] + row.rect[2]) / 2.0,
        (row.rect[1] + row.rect[3]) / 2.0,
    );
    assert!(
        (menu.rect[0] - x).abs() < 1.0 && (menu.rect[1] - y).abs() < 1.0,
        "corner {:?} but the pointer was at ({x}, {y})",
        &menu.rect[..2]
    );
    // 2. The cascade starts at the right edge of the "Categories" row, level with it.
    app.click_id("dashboard-menu-categories").unwrap();
    app.wait_for_id("dashboard-menu-cascade").unwrap();
    let row_categories = node(app, "dashboard-menu-categories");
    let cascade = node(app, "dashboard-menu-cascade");
    assert!(
        (cascade.rect[0] - row_categories.rect[2]).abs() < 1.0
            && (cascade.rect[1] - row_categories.rect[1]).abs() < 1.0,
        "cascade {:?} for the row {:?}",
        cascade.rect,
        row_categories.rect
    );
    app.key("Escape", false, false, false).unwrap();
    app.wait("the menus to close", |n| {
        !n.iter().any(|x| x.id.starts_with("dashboard-menu"))
    });
    // 3. In the rail, near the right edge: the box slides in, 4 px from the edge at most.
    pick(app, &beta, "pin");
    app.wait("beta in the rail", |n| rail_paths(n) == [all[1].clone()]);
    app.right_click_id_with_label("dashboard-repo", &all[1]).unwrap();
    app.wait_for_id("dashboard-menu").unwrap();
    let menu = node(app, "dashboard-menu");
    assert!(
        (menu.rect[2] - (WINDOW.0 - 4.0)).abs() < 1.0,
        "the box ends {} but the window is {} wide",
        menu.rect[2],
        WINDOW.0
    );
    // 4. Its cascade has no room on the right: it flips to the left of the box, level with its row.
    app.click_id("dashboard-menu-categories").unwrap();
    app.wait_for_id("dashboard-menu-cascade").unwrap();
    let cascade = node(app, "dashboard-menu-cascade");
    assert!(
        cascade.rect[2] <= menu.rect[0] + 1.0,
        "the cascade {:?} should end where the box {:?} begins",
        cascade.rect,
        menu.rect
    );
}

/// `settings-dashboard.test.ts` "goes back to the Dashboard and lists the repository as recent": a repository opened from the Dashboard
/// and closed again (its tab's × asks first) is listed on the Dashboard, which the original reaches through the menu's Close and the
/// same question.
#[test]
fn dash_12_a_repository_that_was_opened_and_closed_is_listed_as_recent() {
    let mut s = launch("dash12", &[]);
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "a\n", "Only commit").unwrap();
    let app = &mut s.app;
    // 1. Nothing is listed yet; open the repository from the Dashboard.
    assert!(list_paths(&app.inspect().unwrap().0).is_empty());
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("toolbar-commit").unwrap();
    app.wait_idle().unwrap();
    // 2. Closing its tab asks first; a yes returns to the Dashboard.
    app.click_id("repo-tab-close").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for_id("dashboard").unwrap();
    // 3. The repository is the one row of the recent list.
    app.wait("the repository to be listed", |n| list_paths(n).len() == 1);
    let listed = list_paths(&app.inspect().unwrap().0);
    assert!(
        listed[0].ends_with(&repo.path().file_name().unwrap().to_string_lossy().into_owned()),
        "{listed:?} for {:?}",
        repo.path()
    );
}

/// Opens the row of `path` and closes its tab again (the tab's question answered yes): the Dashboard comes back on screen, which is
/// when the core looks at the listed folders again.
fn open_and_close(app: &mut App, path: &Path) {
    app.click_id_with_label("dashboard-repo", &text(path)).unwrap();
    app.wait_for_id("toolbar-commit").unwrap();
    app.wait_idle().unwrap();
    app.click_id("repo-tab-close").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for_id("dashboard").unwrap();
    app.wait_idle().unwrap();
}

/// `native-dashboard.test.ts` "lists each repository as a row: its name over the path, branch and when it was opened": the caption is
/// the path with the home folder as `~`, the branch the repository is on, and when it was opened (`renderRepoText`).
#[test]
fn dash_13_the_caption_has_the_path_with_a_tilde_the_branch_and_when() {
    let mut s = launch_with("dash13", &["alpha-repo", "beta-repo@topic"], true);
    let app = &mut s.app;
    // The branches arrive from the core after the rows: wait for the second caption to hold one.
    app.wait("the captions with their branches", |n| {
        let captions = captions(n);
        captions.len() == 2
            && captions.iter().all(|c| c.contains(" · opened "))
            && captions.iter().filter(|c| c.contains(" · topic · ")).count() == 1
    });
    let captions = captions(&app.inspect().unwrap().0);
    assert_eq!(
        captions,
        [
            "~/projects/alpha-repo · main · opened just now",
            "~/projects/beta-repo · topic · opened just now"
        ]
    );
}

/// The caption of every row of the main list, top to bottom.
fn captions(nodes: &[Node]) -> Vec<String> {
    let mut found: Vec<&Node> = nodes
        .iter()
        .filter(|n| n.id == "dashboard-repo-caption" && n.rect[0] < RAIL_X)
        .collect();
    found.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    found.iter().filter_map(|n| n.label.clone()).collect()
}

/// `native-dashboard.test.ts` "a repository whose folder is gone gets a warning row with Locate…, and stays listed" (the row's menu is
/// the repository's own: Remove drops the stale entry).
#[test]
fn dash_14_a_folder_that_is_gone_gets_a_warning_row_with_locate() {
    let mut s = launch("dash14", &["alpha-repo", "beta-repo", "gamma-repo"]);
    let all: Vec<String> = s.repos.iter().map(|p| text(p)).collect();
    let (alpha, beta) = (s.repos[0].clone(), s.repos[1].clone());
    wait_list(&mut s.app, &all);
    let app = &mut s.app;
    // 1. Every folder is there: no warning row.
    assert!(!app.has_id("dashboard-repo-missing").unwrap());
    // 2. beta's folder is deleted; the next time the Dashboard comes on screen the core finds it missing.
    std::fs::remove_dir_all(&beta).unwrap();
    open_and_close(app, &alpha);
    app.wait("the warning row", |n| {
        n.iter().any(|x| x.id == "dashboard-repo-missing")
    });
    // 3. It is listed (as the warning row), the other two are rows as before, the warning row says why and offers Locate….
    let missing = app.labels_of_all("dashboard-repo-missing").unwrap();
    assert_eq!(missing, [text(&beta)]);
    wait_list(app, &[all[0].clone(), all[2].clone()]);
    let caption: Vec<String> = app
        .labels_of_all("dashboard-repo-caption")
        .unwrap()
        .into_iter()
        .filter(|c| c.ends_with("folder not found"))
        .collect();
    assert_eq!(caption, [format!("{} · folder not found", text(&beta))]);
    assert_eq!(app.labels_of_all("dashboard-locate").unwrap(), ["Locate…"]);
    // 4. Its context menu is the repository's: Remove drops the stale entry.
    app.right_click_id_with_label("dashboard-repo-missing", &text(&beta))
        .unwrap();
    app.wait_for_id("dashboard-menu").unwrap();
    app.click_id("dashboard-menu-remove").unwrap();
    app.wait("the warning row to go", |n| {
        !n.iter().any(|x| x.id == "dashboard-repo-missing")
    });
    assert!(!app.has_id("dashboard-locate").unwrap());
}

/// `dashboard.tsx` `locate`: "Locate…" asks for the folder the repository lives in now; the stale entry is replaced by it and it opens.
#[test]
fn dash_15_locate_replaces_the_stale_entry_with_the_folder_picked_and_opens_it() {
    let mut s = launch("dash15", &["alpha-repo", "beta-repo"]);
    let all: Vec<String> = s.repos.iter().map(|p| text(p)).collect();
    let (alpha, beta) = (s.repos[0].clone(), s.repos[1].clone());
    wait_list(&mut s.app, &all);
    let app = &mut s.app;
    // 1. beta moved: its old folder is gone, the repository is at a new place.
    let moved = beta.with_file_name("beta-moved");
    std::fs::rename(&beta, &moved).unwrap();
    open_and_close(app, &alpha);
    app.wait("the warning row", |n| {
        n.iter().any(|x| x.id == "dashboard-repo-missing")
    });
    // 2. Locate… and the dialog's folder picker (answered by the e2e build) says where: it opens, and the stale entry is gone.
    app.fake_pick_folder(&moved).unwrap();
    app.open_picked("dashboard-locate").unwrap();
    app.wait_for_id("toolbar-commit").unwrap();
    app.wait_idle().unwrap();
    assert_eq!(app.label_of("repo-tab").unwrap().as_deref(), Some("beta-moved"));
    // 3. Back on the Dashboard: the new place is listed, the old one is not.
    app.click_id("repo-tab-close").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for_id("dashboard").unwrap();
    wait_list(app, &[text(&moved), all[0].clone()]);
    assert!(!app.has_id("dashboard-repo-missing").unwrap());
}

/// "Locate…" with its dialog cancelled changes nothing: the warning row stays and the stale entry is kept.
#[test]
fn dash_16_a_cancelled_locate_changes_nothing() {
    let mut s = launch("dash16", &["alpha-repo", "beta-repo"]);
    let all: Vec<String> = s.repos.iter().map(|p| text(p)).collect();
    let (alpha, beta) = (s.repos[0].clone(), s.repos[1].clone());
    wait_list(&mut s.app, &all);
    let app = &mut s.app;
    std::fs::remove_dir_all(&beta).unwrap();
    open_and_close(app, &alpha);
    app.wait("the warning row", |n| {
        n.iter().any(|x| x.id == "dashboard-repo-missing")
    });
    app.click_id("dashboard-locate").unwrap();
    app.wait_for_id("open-directory-dialog").unwrap();
    app.click_id("dialog-cancel").unwrap();
    app.wait_idle().unwrap();
    assert!(app.has_id("dashboard").unwrap(), "still on the Dashboard");
    assert_eq!(
        app.labels_of_all("dashboard-repo-missing").unwrap(),
        [text(&beta)]
    );
}
