//! E2E suite `grep` (card P7-04): the Grep dialog "Find in files (git grep)", opened from the revision grid's menu, driven through the
//! real window and proven with real git in a real repository.
//!
//! Ported from the original `grep.test.ts` (four cases: "finds a pattern in the files at the chosen revision", "respects case sensitivity
//! via the Ignore case checkbox", "reports no matches for a pattern that doesn't exist", "scopes the search to the revision it was opened
//! from"); `misc-components` has no grep case. Adaptations, each because of how the Rust window differs from the browser one:
//! - the original reads the DOM text of `grep-results`; here the box is named by its message ("No matches.", "Searching…", git's failure)
//!   and each listed match is a node `grep-result-line` named by its text, and the lines are compared with what `git grep` itself prints
//!   (`git grep -n [-i] <pattern> <commit>`);
//! - the original's "Close" button is `dialog-cancel` in both; the original opens the View submenu by a click on `view` too;
//! - only the rows in view are drawn, so the 5000-match cap is proven by scrolling to the end of the list (`ui.scrollId`);
//! - the original has no case for a blank pattern or for git refusing the pattern; both are here, from the spec (`search()` returns at once
//!   for a blank pattern; the error text replaces the lines).
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

/// Starts the app on a fresh data folder at the reference size, with the repository's own git environment (nothing of the person's
/// global or system configuration, no keychain).
fn launch(label: &str, repo: &TempRepo) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![],
        data_dir: Some(temp_dir(label).unwrap()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": WINDOW.0, "height": WINDOW.1 }))
        .unwrap();
    app.wait_for_id("dashboard").unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("toolbar-commit").unwrap();
    app.wait_idle().unwrap();
    app
}

/// Runs `git <args>` in the repository and returns trimmed stdout.
fn git(repo: &TempRepo, args: &[&str]) -> String {
    repo.git(args).unwrap_or_else(|e| panic!("git {args:?}: {e}"))
}

/// True when no node has `id`.
fn absent(nodes: &[Node], id: &str) -> bool {
    nodes.iter().all(|n| n.id != id)
}

/// The first node with `id`.
fn node(app: &mut App, id: &str) -> Node {
    app.inspect()
        .unwrap()
        .0
        .into_iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("no node {id}"))
}

/// "Add a.ts" and "Add b.ts": `src/a.ts` holds `NeedleValue`, `src/b.ts` (added later) holds `other`. Returns the repository and the two ids.
fn grep_repo() -> (TempRepo, String, String) {
    let repo = TempRepo::new().unwrap();
    let first = repo
        .commit_file("src/a.ts", "export const NeedleValue = 1;\n", "Add a.ts")
        .unwrap();
    let second = repo
        .commit_file("src/b.ts", "export const other = 2;\n", "Add b.ts")
        .unwrap();
    (repo, first, second)
}

/// The line the dialog lists for a match of `commit`'s file (`<commit>:path:line: text`).
fn listed(commit: &str, path: &str, line: u32, text: &str) -> String {
    format!("{commit}:{path}:{line}: {text}")
}

/// Right-clicks the row `subject`, opens "View ▸" and picks "Find in this commit's files…".
fn open_grep(app: &mut App, subject: &str) {
    app.wait_for("the commit row", |n| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some(subject))
    })
    .unwrap();
    app.right_click_id_with_label("row-commit", subject).unwrap();
    app.wait_for_id("grid-menu").unwrap();
    app.click_id("grid-menu-view").unwrap();
    app.wait_for_id("grid-menu-view-grep").unwrap();
    app.click_id("grid-menu-view-grep").unwrap();
    app.wait_for_id("grep-dialog").unwrap();
    app.wait_for("the box has the keyboard", |n| {
        n.iter().any(|x| x.id == "grep-pattern" && x.focused)
    })
    .unwrap();
}

/// Replaces what the pattern box holds (select all, then type) and presses Enter.
fn search(app: &mut App, pattern: &str) {
    app.click_id("grep-pattern").unwrap();
    app.key("A", true, false, false).unwrap();
    // An empty text event inserts nothing, so a blank pattern is typed as spaces and a cleared box by Backspace.
    app.key("Backspace", false, false, false).unwrap();
    app.call("ui.text", json!({ "text": pattern })).unwrap();
    app.wait_idle().unwrap();
    app.key("Enter", false, false, false).unwrap();
    app.wait_idle().unwrap();
}

/// What the box shows: the listed matches, top to bottom, or its message when there are none.
fn shown(app: &mut App) -> Vec<String> {
    let nodes = app.inspect().unwrap().0;
    let mut lines: Vec<&Node> = nodes.iter().filter(|n| n.id == "grep-result-line").collect();
    lines.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    if !lines.is_empty() {
        return lines
            .iter()
            .map(|n| n.label.clone().unwrap_or_default())
            .collect();
    }
    nodes
        .iter()
        .filter(|n| n.id == "grep-results")
        .map(|n| n.label.clone().unwrap_or_default())
        .collect()
}

/// Waits until the box shows exactly `want`.
fn wait_for_shown(app: &mut App, want: &[&str]) {
    let want: Vec<String> = want.iter().map(|w| (*w).to_owned()).collect();
    let what = format!("the box shows exactly {want:?}");
    app.wait_for(&what, |n| {
        let mut lines: Vec<&Node> = n.iter().filter(|x| x.id == "grep-result-line").collect();
        lines.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
        let got: Vec<String> = if lines.is_empty() {
            n.iter()
                .filter(|x| x.id == "grep-results")
                .map(|x| x.label.clone().unwrap_or_default())
                .collect()
        } else {
            lines
                .iter()
                .map(|x| x.label.clone().unwrap_or_default())
                .collect()
        };
        got == want
    })
    .unwrap_or_else(|e| panic!("{e}; the box shows {:?}", shown(app)));
}

/// `git grep -n <flags> <pattern> <commit>` as the dialog lists it. The original's parser leaves the `<commit>:` that git puts before the
/// path when a revision is searched (`parseGrepOutput`: "the path is prefixed `<revision>:`"), so a line reads
/// `<commit>:path:line: text`: git's `<commit>:path:line:text` with a space after the line number.
fn git_lines(repo: &TempRepo, commit: &str, pattern: &str, ignore_case: bool) -> Vec<String> {
    let mut args = vec!["grep", "-n"];
    if ignore_case {
        args.push("-i");
    }
    args.extend([pattern, commit]);
    // git grep exits 1 when nothing matches, which `TempRepo::git` reports as an error: that is "no lines".
    let out = repo.git(&args).unwrap_or_default();
    out.lines()
        .map(|l| {
            let rest = l.strip_prefix(&format!("{commit}:")).unwrap();
            let (path, rest) = rest.split_once(':').unwrap();
            let (number, text) = rest.split_once(':').unwrap();
            format!("{commit}:{path}:{number}: {text}")
        })
        .collect()
}

/// `grep.test.ts` "finds a pattern in the files at the chosen revision": the dialog opens from View ▸ "Find in this commit's files…" with
/// the keyboard in the pattern box, says "No matches." before anything was searched, and Enter lists what `git grep` finds.
#[test]
fn gr_01_finds_a_pattern_in_the_files_at_the_chosen_revision() {
    let (repo, _, second) = grep_repo();
    let mut app = launch("gr01", &repo);
    open_grep(&mut app, "Add b.ts");
    assert_eq!(
        shown(&mut app),
        ["No matches."],
        "before any search the box says so"
    );
    search(&mut app, "NeedleValue");
    let expected = git_lines(&repo, &second, "NeedleValue", true);
    assert_eq!(
        expected,
        [listed(&second, "src/a.ts", 1, "export const NeedleValue = 1;")]
    );
    let want: Vec<&str> = expected.iter().map(String::as_str).collect();
    wait_for_shown(&mut app, &want);
    // Close ends it; nothing else changed.
    app.click_id("dialog-cancel").unwrap();
    app.wait_for("closed", |n| absent(n, "grep-dialog")).unwrap();
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
    assert!(app.quit().unwrap());
}

/// `grep.test.ts` "respects case sensitivity via the Ignore case checkbox": on at first (so `needlevalue` finds it), unticked it does not,
/// ticked again Enter finds it. Each answer equals git's (`-i` or not).
#[test]
fn gr_02_the_ignore_case_box_decides_whether_case_matters() {
    let (repo, _, second) = grep_repo();
    let mut app = launch("gr02", &repo);
    open_grep(&mut app, "Add b.ts");
    // 1. Ignore case is ticked when the dialog opens: the lower-case pattern finds the line.
    search(&mut app, "needlevalue");
    let found = listed(&second, "src/a.ts", 1, "export const NeedleValue = 1;");
    assert_eq!(
        git_lines(&repo, &second, "needlevalue", true),
        std::slice::from_ref(&found)
    );
    wait_for_shown(&mut app, &[&found]);
    // 2. Unticked, the same pattern finds nothing (git without `-i` agrees).
    app.click_id("grep-ignore-case").unwrap();
    app.key("Enter", false, false, false).unwrap();
    assert!(git_lines(&repo, &second, "needlevalue", false).is_empty());
    wait_for_shown(&mut app, &["No matches."]);
    // 3. Ticked again, Enter finds it again.
    app.click_id("grep-ignore-case").unwrap();
    app.key("Enter", false, false, false).unwrap();
    wait_for_shown(&mut app, &[&found]);
    assert!(app.quit().unwrap());
}

/// `grep.test.ts` "reports no matches for a pattern that doesn't exist".
#[test]
fn gr_03_a_pattern_that_is_nowhere_says_no_matches() {
    let (repo, _, second) = grep_repo();
    let mut app = launch("gr03", &repo);
    open_grep(&mut app, "Add b.ts");
    search(&mut app, "ThisPatternDoesNotExistAnywhere");
    assert!(git_lines(&repo, &second, "ThisPatternDoesNotExistAnywhere", true).is_empty());
    wait_for_shown(&mut app, &["No matches."]);
    assert!(app.quit().unwrap());
}

/// `grep.test.ts` "scopes the search to the revision it was opened from": `b.ts` does not exist at "Add a.ts", so `other` misses there and
/// is found from "Add b.ts" (the positive control the original lacks).
#[test]
fn gr_04_the_search_is_scoped_to_the_commit_it_was_opened_from() {
    let (repo, first, second) = grep_repo();
    let mut app = launch("gr04", &repo);
    open_grep(&mut app, "Add a.ts");
    search(&mut app, "other");
    assert!(git_lines(&repo, &first, "other", true).is_empty());
    wait_for_shown(&mut app, &["No matches."]);
    app.click_id("dialog-cancel").unwrap();
    app.wait_for("closed", |n| absent(n, "grep-dialog")).unwrap();
    open_grep(&mut app, "Add b.ts");
    search(&mut app, "other");
    let found = listed(&second, "src/b.ts", 1, "export const other = 2;");
    assert_eq!(
        git_lines(&repo, &second, "other", true),
        std::slice::from_ref(&found)
    );
    wait_for_shown(&mut app, &[&found]);
    assert!(app.quit().unwrap());
}

/// `search()` returns at once for a blank pattern: pressing Enter on spaces or on an emptied box sends nothing, so the matches of the
/// earlier search stay on screen (a search for nothing would have answered "No matches.").
#[test]
fn gr_05_a_blank_pattern_sends_nothing_and_keeps_what_is_on_screen() {
    let (repo, _, second) = grep_repo();
    let found = listed(&second, "src/a.ts", 1, "export const NeedleValue = 1;");
    let mut app = launch("gr05", &repo);
    open_grep(&mut app, "Add b.ts");
    search(&mut app, "NeedleValue");
    wait_for_shown(&mut app, &[&found]);
    // Spaces only.
    search(&mut app, "   ");
    app.wait_idle().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(800));
    assert_eq!(shown(&mut app), std::slice::from_ref(&found));
    // An emptied box.
    app.click_id("grep-pattern").unwrap();
    app.key("A", true, false, false).unwrap();
    app.key("Backspace", false, false, false).unwrap();
    app.key("Enter", false, false, false).unwrap();
    app.wait_idle().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(800));
    assert_eq!(shown(&mut app), std::slice::from_ref(&found));
    assert!(app.quit().unwrap());
}

/// A pattern git refuses (`\(`: an unmatched parenthesis) shows the failure where the matches would be, and a later good search replaces it
/// (`setError(undefined)`, `setResults`). The words are the engine's: `git grep exited with code <git's own exit code>`.
#[test]
fn gr_06_a_pattern_git_refuses_is_reported_and_the_next_search_replaces_it() {
    let (repo, _, second) = grep_repo();
    // The witness: git itself refuses the pattern, with this exit code.
    let refused = std::process::Command::new("git")
        .args(["grep", "-n", "\\("])
        .current_dir(repo.path())
        .envs(repo.env())
        .output()
        .unwrap();
    let code = refused.status.code().unwrap();
    assert!(
        code > 1,
        "git grep reports a bad pattern by an exit code above 1, not 1: {code}"
    );
    let mut app = launch("gr06", &repo);
    open_grep(&mut app, "Add b.ts");
    search(&mut app, "\\(");
    wait_for_shown(&mut app, &[&format!("git grep exited with code {code}")]);
    search(&mut app, "NeedleValue");
    wait_for_shown(
        &mut app,
        &[&listed(&second, "src/a.ts", 1, "export const NeedleValue = 1;")],
    );
    assert!(app.quit().unwrap());
}

/// `MAX_RENDERED_LINES`: 5200 matching lines list the first 5000, and the last line says how many were left out. Only the rows in view are
/// drawn, so the list is scrolled to its end.
#[test]
fn gr_07_matches_past_5000_are_cut_with_a_note() {
    let repo = TempRepo::new().unwrap();
    let body: String = (1..=5200).map(|n| format!("hit {n}\n")).collect();
    let id = repo.commit_file("big.txt", &body, "Add a big file").unwrap();
    // The witness: git finds 5200 lines.
    assert_eq!(git_lines(&repo, &id, "hit", true).len(), 5200);
    let mut app = launch("gr07", &repo);
    open_grep(&mut app, "Add a big file");
    search(&mut app, "hit");
    app.wait_for("the first match", |n| {
        n.iter().any(|x| {
            x.id == "grep-result-line" && x.label.as_deref() == Some(&listed(&id, "big.txt", 1, "hit 1"))
        })
    })
    .unwrap();
    assert!(shown(&mut app).len() < 60, "only the rows in view are drawn");
    app.scroll_id("grep-results", 400_000.0).unwrap();
    app.wait_for("the note", |n| {
        n.iter().any(|x| {
            x.id == "grep-result-line"
                && x.label.as_deref() == Some("… 200 more matches not shown (narrow the pattern)")
        })
    })
    .unwrap();
    let lines = shown(&mut app);
    assert_eq!(
        lines.last().map(String::as_str),
        Some("… 200 more matches not shown (narrow the pattern)")
    );
    assert_eq!(
        lines[lines.len() - 2],
        listed(&id, "big.txt", 5000, "hit 5000"),
        "the line before the note is the 5000th"
    );
    assert!(app.quit().unwrap());
}

/// The CSS numbers (`.ui-form-row`, `.grep-results`), measured: the panel is 760 x 520; the page starts 13 points inside it (1 border,
/// 12 padding) and 51 under its top (a 38-point title bar, its rule, 12 padding); the label column is 32 % of the 734-point page, the box
/// 10 points after it and 24 high, 3 points under the page's top; the results box starts 3 points under the field and is 34 points
/// shorter than the page.
#[test]
fn gr_08_the_dialog_has_the_originals_measures() {
    let (repo, _, _) = grep_repo();
    let mut app = launch("gr08", &repo);
    open_grep(&mut app, "Add b.ts");
    let near =
        |got: f64, want: f64, what: &str| assert!((got - want).abs() < 0.6, "{what}: {got} is not {want}");
    let panel = node(&mut app, "grep-dialog").rect;
    near(panel[2] - panel[0], 760.0, "panel width");
    near(panel[3] - panel[1], 520.0, "panel height");
    let page_left = panel[0] + 13.0;
    let page_top = panel[1] + 51.0;
    let field = node(&mut app, "grep-pattern").rect;
    near(
        field[0] - page_left,
        734.0 * 0.32 + 10.0,
        "the box starts after the label column and its gap",
    );
    near(
        field[2] - page_left,
        734.0,
        "the box ends at the page's right edge",
    );
    near(field[3] - field[1], 24.0, "box height");
    near(field[1] - page_top, 3.0, "the form row's top margin");
    let results = node(&mut app, "grep-results").rect;
    near(
        results[0] - page_left,
        0.0,
        "the results box is as wide as the page: left",
    );
    near(
        results[2] - page_left,
        734.0,
        "the results box is as wide as the page: right",
    );
    near(
        results[1] - field[3],
        3.0,
        "the results box starts under the row's bottom margin",
    );
    // The page is 399 high (520 less 2 borders, the 38-point title bar and its rule, the 57-point footer and 24 of padding).
    near(
        results[3] - results[1],
        399.0 - 34.0,
        "the results box is 34 points shorter than the page",
    );
    // The footer holds "Ignore case" at its left and the two buttons at its right.
    let ignore = node(&mut app, "grep-ignore-case").rect;
    let find = node(&mut app, "dialog-ok").rect;
    let close = node(&mut app, "dialog-cancel").rect;
    assert!(
        ignore[0] < close[0] && close[2] < find[0],
        "Ignore case, then Close, then Find"
    );
    assert!(app.quit().unwrap());
}

/// "File history of the selected path…" is in the View submenu but disabled (`disabled: true`; `revision-grid.test.ts` asserts
/// `aria-disabled`), and "Find in this commit's files…" is enabled. A press on the disabled row does nothing.
#[test]
fn gr_09_the_view_submenu_has_a_disabled_file_history_row_and_the_grep_row() {
    let (repo, _, _) = grep_repo();
    let mut app = launch("gr09", &repo);
    app.wait_for("the commit row", |n| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some("Add b.ts"))
    })
    .unwrap();
    app.right_click_id_with_label("row-commit", "Add b.ts").unwrap();
    app.wait_for_id("grid-menu").unwrap();
    app.click_id("grid-menu-view").unwrap();
    app.wait_for_id("grid-menu-view-grep").unwrap();
    let nodes = app.inspect().unwrap().0;
    let row = |id: &str| nodes.iter().find(|n| n.id == id).cloned().unwrap();
    assert_eq!(
        row("grid-menu-view-history").label.as_deref(),
        Some("File history of the selected path…")
    );
    assert!(!row("grid-menu-view-history").enabled, "the row is disabled");
    assert_eq!(
        row("grid-menu-view-grep").label.as_deref(),
        Some("Find in this commit's files…")
    );
    assert!(row("grid-menu-view-grep").enabled);
    // Pressing the disabled row opens nothing: the call is refused, and the Grep dialog does not appear.
    assert!(app.click_id("grid-menu-view-history").is_err());
    assert!(absent(&app.inspect().unwrap().0, "grep-dialog"));
    assert!(app.quit().unwrap());
}

/// The dialog's ways out: Escape closes it as Close does, and Escape in a dialog with a search on screen still closes it.
#[test]
fn gr_10_escape_closes_the_dialog() {
    let (repo, _, second) = grep_repo();
    let mut app = launch("gr10", &repo);
    open_grep(&mut app, "Add b.ts");
    search(&mut app, "NeedleValue");
    wait_for_shown(
        &mut app,
        &[&listed(&second, "src/a.ts", 1, "export const NeedleValue = 1;")],
    );
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("closed by Escape", |n| absent(n, "grep-dialog"))
        .unwrap();
    // Opened again, it starts empty and says so (the search belongs to the dialog that made it).
    open_grep(&mut app, "Add b.ts");
    assert_eq!(shown(&mut app), ["No matches."]);
    assert!(app.quit().unwrap());
}
