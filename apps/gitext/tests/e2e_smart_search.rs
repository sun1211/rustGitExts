//! Smart search on the real app (P7-13). Ported from the original `smart-search.test.ts` "Smart mode": the field's ✦ mode lists hits
//! above the grid; the witnesses are the panel's own rows, the grid's rows and the commit panel's hash. `ss_04` is the plain filter
//! (the same field with ✦ off, which narrows the grid); `ss_05` the toggles' tooltips. Not ported: the Find bar's button (no Find bar).

#![cfg(feature = "e2e")]
// Tests may panic with a message: that is how a failing case is reported.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

struct Fixture {
    repo: TempRepo,
    fetch: String,
    revert: String,
    side: String,
}

/// The original's history: five commits on `main` and one that only `side` has.
fn fixture() -> Fixture {
    let repo = TempRepo::in_folder("search").unwrap();
    let commit = |path: &str, message: &str| {
        repo.commit_file(path, &format!("{message}\n"), message).unwrap();
        repo.git(&["rev-parse", "HEAD"]).unwrap().trim().to_owned()
    };
    let fetch = commit(
        "src/net/fetch.ts",
        "Retry the fetch after a timeout\n\nUses exponential backoff between attempts.",
    );
    commit("src/ui/readme.md", "docs: describe retrying in the readme");
    let revert = commit("src/ui/filter.tsx", "Revert \"add quick filter bar\"");
    commit(
        "src/graph/layout.ts",
        "perf: cache the graph layout between pages",
    );
    commit("src/wip.ts", "wip: experiment with the retry helper");
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    let side = commit("src/side.ts", "feat: zebra stripes on a side branch");
    repo.git(&["checkout", "-q", "main"]).unwrap();
    Fixture {
        repo,
        fetch,
        revert,
        side,
    }
}

fn launch(label: &str, repo: &TempRepo) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![],
        data_dir: Some(temp_dir(label).unwrap()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("toolbar-commit").unwrap();
    app.wait_idle().unwrap();
    app
}

fn absent(nodes: &[Node], id: &str) -> bool {
    !nodes.iter().any(|n| n.id == id)
}

/// The hits on screen, top to bottom, as `<short id> <subject>`.
fn hits(nodes: &[Node]) -> Vec<String> {
    let mut rows: Vec<&Node> = nodes
        .iter()
        .filter(|n| n.id == "search-hit" || n.id == "search-hit-active")
        .collect();
    rows.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    rows.iter().filter_map(|n| n.label.clone()).collect()
}

fn subjects(app: &mut App) -> Vec<String> {
    let (nodes, _, _) = app.inspect().unwrap();
    hits(&nodes).iter().map(|h| h[9..].to_owned()).collect()
}

/// Empties the field and types `text` into it, then waits until the hits satisfy `done`.
fn search(app: &mut App, text: &str, what: &str, done: impl Fn(&[String]) -> bool) {
    app.click_id("toolbar-search").unwrap();
    app.call("ui.key", json!({ "key": "A", "cmd": true })).unwrap();
    app.wait_settled().unwrap();
    app.call("ui.text", json!({ "text": text })).unwrap();
    app.wait_settled().unwrap();
    wait_hits(app, what, done);
}

fn wait_hits(app: &mut App, what: &str, done: impl Fn(&[String]) -> bool) {
    app.wait_for(what, |nodes| {
        // An answered search: the status line counts it (never "Searching…").
        let answered = nodes.iter().any(|n| {
            n.id == "search-status" && n.label.as_deref().is_some_and(|l| l.contains("commits searched"))
        });
        let subjects: Vec<String> = hits(nodes).iter().map(|h| h[9..].to_owned()).collect();
        answered && done(&subjects)
    })
    .unwrap();
}

fn selected_is(app: &mut App, id: &str, what: &str) {
    let short = id[..10].to_owned();
    app.wait_for(what, |n| {
        n.iter()
            .any(|x| x.id == "commit-info-hash" && x.label.as_deref().is_some_and(|l| l.starts_with(&short)))
    })
    .unwrap();
}

fn key(app: &mut App, name: &str) {
    app.key(name, false, false, false).unwrap();
    app.wait_idle().unwrap();
}

const FETCH: &str = "Retry the fetch after a timeout";
const DOCS: &str = "docs: describe retrying in the readme";

/// "finds commits by keywords, ranks the best match first", "the matching message line", "exact signal", "clears the list when the
/// field is emptied"; the grid is not narrowed, Escape clears the field and ⌘K turns Smart back on with the cursor in the field.
#[test]
fn ss_01_keywords_exact_ids_escape_and_the_shortcut() {
    let f = fixture();
    let mut app = launch("ss01", &f.repo);
    app.click_id("toolbar-smart").unwrap();
    assert!(!app.has_id("search-panel").unwrap() && !app.has_id("search-status").unwrap());
    search(&mut app, "retry fetch", "the fetch commit first", |s| {
        s.first().is_some_and(|t| t == FETCH)
    });
    assert!(app.has_id("search-badge-0-keyword").unwrap());
    // Smart mode searches: the grid keeps every commit.
    assert_eq!(app.labels_of_all("row-commit").unwrap().len(), 6);
    search(&mut app, "exponential", "one hit for the body word", |s| {
        s == [FETCH]
    });
    search(&mut app, &f.fetch[..12], "the id names its commit", |s| {
        s.first().is_some_and(|t| t == FETCH)
    });
    assert!(app.has_id("search-badge-0-exact").unwrap());
    key(&mut app, "Escape");
    app.wait_for("the list closed", |n| absent(n, "search-status"))
        .unwrap();
    assert_eq!(app.label_of("toolbar-search").unwrap().as_deref(), Some(""));
    // ⌘K from elsewhere: Smart on again, the field has the keyboard.
    app.click_id("toolbar-smart").unwrap();
    app.click_id_with_label("row-commit", DOCS).unwrap();
    app.call("ui.key", json!({ "key": "K", "cmd": true })).unwrap();
    app.wait_idle().unwrap();
    app.call("ui.text", json!({ "text": "zebra" })).unwrap();
    wait_hits(&mut app, "typed straight into the field", |s| s.len() == 1);
    assert!(app.quit().unwrap());
}

/// "applies Match case to the hits", "applies Whole word to the hits", "finds a commit that says it in other words", "exclusions and
/// the path operator", "explains a part of the query it had to ignore".
#[test]
fn ss_02_toggles_meaning_operators_and_notices() {
    let f = fixture();
    let mut app = launch("ss02", &f.repo);
    app.click_id("toolbar-smart").unwrap();
    search(&mut app, "retry", "both spellings", |s| {
        s.iter().any(|t| t == FETCH) && s.iter().any(|t| t == DOCS)
    });
    app.click_id("toolbar-match-case").unwrap();
    wait_hits(&mut app, "the capital one is gone", |s| {
        !s.iter().any(|t| t == FETCH) && s.iter().any(|t| t == DOCS)
    });
    app.click_id("toolbar-match-case").unwrap();
    app.click_id("toolbar-whole-word").unwrap();
    wait_hits(&mut app, "retrying is gone", |s| {
        s.iter().any(|t| t == FETCH) && !s.iter().any(|t| t == DOCS)
    });
    app.click_id("toolbar-whole-word").unwrap();
    // No word of this query is in the revert commit.
    search(&mut app, "undo previous work", "found by meaning", |s| {
        s.first().is_some_and(|t| t.starts_with("Revert"))
    });
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(hits(&nodes)[0].starts_with(&f.revert[..8]));
    let badge = app
        .label_of("search-badge-0-semantic")
        .unwrap()
        .unwrap_or_default();
    assert!(badge.starts_with("semantic: rank 1, similarity"), "{badge}");
    app.click_id("toolbar-whole-word").unwrap();
    app.wait_for_id("search-empty").unwrap();
    app.click_id("toolbar-whole-word").unwrap();
    search(&mut app, "retry -wip", "no wip commit", |s| {
        !s.is_empty() && !s.iter().any(|t| t.starts_with("wip:"))
    });
    search(&mut app, "retry path:src/net", "only under the path", |s| {
        s == [FETCH]
    });
    search(&mut app, "retry path:../outside", "answered", |_| true);
    let notice = app.label_of("search-notice-0").unwrap().unwrap_or_default();
    assert!(notice.contains("../outside"), "{notice}");
    assert!(app.quit().unwrap());
}

/// "follows the grid's branch scope", "jumps the grid to the clicked result, and to the active one on Enter", "moves through the
/// results with the arrow keys".
#[test]
fn ss_03_scope_click_enter_and_arrows() {
    let f = fixture();
    let mut app = launch("ss03", &f.repo);
    app.click_id("toolbar-smart").unwrap();
    search(&mut app, "zebra", "the side branch's commit", |s| s.len() == 1);
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(hits(&nodes)[0].starts_with(&f.side[..8]));
    for (scope, what, count) in [("current", "nothing on main", 0usize), ("all", "found again", 1)] {
        app.click_id("toolbar-branch").unwrap();
        app.click_id(&format!("branch-popover-scope-{scope}")).unwrap();
        app.wait_idle().unwrap();
        // The popover may stay open after a choice; the original closes it with Escape.
        if app.has_id("branch-popover-scope-all").unwrap() {
            key(&mut app, "Escape");
        }
        wait_hits(&mut app, what, move |s| s.len() == count);
    }
    search(&mut app, "graph layout", "the perf commit", |s| {
        s.first().is_some_and(|t| t.starts_with("perf:"))
    });
    app.click_id("search-hit-active").unwrap();
    let perf = f
        .repo
        .git(&["log", "--all", "--format=%H", "--grep=cache the graph"])
        .unwrap();
    selected_is(&mut app, perf.trim(), "the clicked hit is selected");
    search(&mut app, "retry", "several hits", |s| s.len() > 1);
    let second = subjects(&mut app)[1].clone();
    // The field still has the keyboard (a second quick click on it would select the word).
    key(&mut app, "ArrowDown");
    let (nodes, _, _) = app.inspect().unwrap();
    let active = nodes.iter().find(|n| n.id == "search-hit-active").unwrap();
    assert_eq!(active.label.as_deref().map(|l| &l[9..]), Some(second.as_str()));
    let short = active.label.clone().unwrap()[..8].to_owned();
    key(&mut app, "Enter");
    let full = f.repo.git(&["rev-parse", &short]).unwrap();
    selected_is(&mut app, full.trim(), "Enter selects the active hit");
    // The keyboard stayed in the field: typing still edits it.
    app.call("ui.text", json!({ "text": "z" })).unwrap();
    app.wait_settled().unwrap();
    assert_eq!(app.label_of("toolbar-search").unwrap().as_deref(), Some("retryz"));
    assert!(app.quit().unwrap());
}

fn wait_grid(app: &mut App, what: &str, done: impl Fn(&[String]) -> bool) {
    app.wait_for(what, |n| {
        let rows: Vec<String> = n
            .iter()
            .filter(|x| x.id == "row-commit")
            .filter_map(|x| x.label.clone())
            .collect();
        done(&rows)
    })
    .unwrap();
}

fn type_filter(app: &mut App, text: &str) {
    app.click_id("toolbar-search").unwrap();
    app.call("ui.key", json!({ "key": "A", "cmd": true })).unwrap();
    app.wait_settled().unwrap();
    app.call("ui.text", json!({ "text": text })).unwrap();
    app.wait_settled().unwrap();
}

/// The plain filter's four cases: case-insensitive and literal by default, Match case, Whole word, Regex (a half-written expression is
/// explained, and "Clear Filter" recovers).
#[test]
fn ss_04_the_plain_filter_narrows_the_grid() {
    let f = fixture();
    let mut app = launch("ss04", &f.repo);
    let has = |rows: &[String], subject: &str| rows.iter().any(|r| r == subject);
    type_filter(&mut app, "RETRY");
    wait_grid(&mut app, "both spellings, not the revert", |r| {
        has(r, FETCH) && has(r, DOCS) && !r.iter().any(|t| t.starts_with("Revert"))
    });
    // A bracket is just a character.
    type_filter(&mut app, "(");
    wait_grid(&mut app, "no commit holds a bracket", |r| r.is_empty());
    assert!(!app.has_id("grid-filter-error").unwrap());
    type_filter(&mut app, "retry");
    wait_grid(&mut app, "found again", |r| has(r, FETCH) && has(r, DOCS));
    app.click_id("toolbar-match-case").unwrap();
    wait_grid(&mut app, "the capital one is gone", |r| {
        !has(r, FETCH) && has(r, DOCS)
    });
    app.click_id("toolbar-match-case").unwrap();
    app.click_id("toolbar-whole-word").unwrap();
    wait_grid(&mut app, "retrying is gone", |r| has(r, FETCH) && !has(r, DOCS));
    app.click_id("toolbar-whole-word").unwrap();
    type_filter(&mut app, "^(wip|perf):");
    wait_grid(&mut app, "read literally", |r| r.is_empty());
    app.click_id("toolbar-regex").unwrap();
    wait_grid(&mut app, "the two prefixes", |r| {
        r.len() == 2 && r.iter().all(|t| t.starts_with("wip:") || t.starts_with("perf:"))
    });
    type_filter(&mut app, "(wip");
    app.wait_for_id("grid-filter-error").unwrap();
    app.wait_idle().unwrap();
    app.click_id("grid-clear-filter").unwrap();
    wait_grid(&mut app, "everything again", |r| has(r, FETCH) && r.len() >= 5);
    assert!(!app.has_id("grid-filter-error").unwrap());
    assert_eq!(app.label_of("toolbar-search").unwrap().as_deref(), Some(""));
    assert!(app.quit().unwrap());
}

/// "gives every toggle a tooltip that says what it does, and the greyed-out Regex says why".
#[test]
fn ss_05_every_toggle_explains_itself() {
    let f = fixture();
    let mut app = launch("ss05", &f.repo);
    let tip = |app: &mut App, toggle: &str, starts: &str| {
        // Off the toggle first, so the next hover is a new one.
        app.hover_id("toolbar-commit").unwrap();
        app.wait_for("no tooltip", |n| absent(n, "tooltip")).unwrap();
        app.hover_id(&format!("toolbar-{toggle}")).unwrap();
        app.wait_for(&format!("the tooltip of {toggle}: {starts}"), |n| {
            n.iter()
                .any(|x| x.id == "tooltip" && x.label.as_deref().is_some_and(|l| l.contains(starts)))
        })
        .unwrap();
    };
    tip(&mut app, "match-case", "Match case");
    tip(&mut app, "whole-word", "Match whole word");
    tip(&mut app, "regex", "Use regular expression");
    tip(
        &mut app,
        "smart",
        "Smart search: rank commits by words and by meaning",
    );
    app.click_id("toolbar-smart").unwrap();
    tip(&mut app, "regex", "not to Smart search");
    assert!(app.quit().unwrap());
}
