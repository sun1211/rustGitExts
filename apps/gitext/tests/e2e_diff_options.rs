//! P5-04c: how a diff is shown (`file-viewer.tsx`, `native-diff.test.ts`, `mac-design.test.ts`): Unified and Split, context lines, the
//! "unchanged lines" rows, whitespace, wrap, the hunk keys, and that the options are remembered.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

fn launch(repo: &TempRepo, data: &Path) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![repo.path().to_string_lossy().into_owned()],
        data_dir: Some(data.to_path_buf()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 900.0 }))
        .unwrap();
    app.wait_for_id("row-commit").unwrap();
    app.wait_idle().unwrap();
    app
}

/// `count` numbered lines; `edit` replaces some of them.
fn lines(count: usize, edit: &[(usize, &str)]) -> String {
    (1..=count)
        .map(|n| match edit.iter().find(|(at, _)| *at == n) {
            Some((_, text)) => format!("{text}\n"),
            None => format!("line {n}\n"),
        })
        .collect()
}

/// `a.txt` committed as `before` and changed to `after` in the working tree.
fn repo(name: &str, before: &str, after: &str) -> TempRepo {
    let repo = TempRepo::in_folder(name).unwrap();
    std::fs::write(repo.path().join("a.txt"), before).unwrap();
    repo.commit_file("other.txt", "other\n", "First").unwrap();
    std::fs::write(repo.path().join("a.txt"), after).unwrap();
    repo
}

fn open_file(app: &mut App) {
    app.wait_for_id("row-worktree").unwrap();
    app.click_id("row-worktree").unwrap();
    app.click_id("tab-diff").unwrap();
    app.click_id_with_label("diff-file-row", "a.txt").unwrap();
    app.wait_for_id("diff-hunk-0").unwrap();
}

/// Makes the lower pane as high as it goes: only the lines on show are widgets.
fn high_pane(app: &mut App) {
    app.drag_id("browse-splitter-bottom", 0.0, -600.0).unwrap();
}

fn is_line(node: &Node) -> bool {
    node.id.starts_with("diff-line-") && !node.id.contains("checkbox")
}

/// The line on show whose marker and text are `text`.
fn line(app: &mut App, text: &str) -> Node {
    let nodes = app
        .wait_for(&format!("line {text}"), |n| {
            n.iter().any(|x| is_line(x) && x.label.as_deref() == Some(text))
        })
        .unwrap();
    nodes
        .into_iter()
        .find(|x| is_line(x) && x.label.as_deref() == Some(text))
        .unwrap()
}

fn no_id(app: &mut App, id: &str) {
    app.wait_for(&format!("{id} gone"), |n| n.iter().all(|x| x.id != id))
        .unwrap();
}

#[test]
fn do_01_split_puts_the_old_line_beside_the_new_one_and_stages_from_there() {
    let repo = repo("do01", &lines(20, &[]), &lines(20, &[(5, "fifth")]));
    let mut app = launch(&repo, &temp_dir("diffopt").unwrap());
    high_pane(&mut app);
    open_file(&mut app);
    // 1. Unified: the removed line above the added one, both from the same left edge.
    let (old, new) = (line(&mut app, "-line 5"), line(&mut app, "+fifth"));
    assert!(new.rect[1] >= old.rect[3] - 0.5, "{old:?} {new:?}");
    assert_eq!(old.rect[0], new.rect[0]);
    // 2. Split: side by side, the old one on the left.
    app.click_id("diff-layout-split").unwrap();
    app.wait_for("side by side", |n| {
        let at = |text: &str| {
            n.iter()
                .find(|x| is_line(x) && x.label.as_deref() == Some(text))
                .map(|x| x.rect)
        };
        matches!((at("-line 5"), at("+fifth")), (Some(o), Some(w)) if o[1] == w[1] && o[2] <= w[0] + 0.5)
    })
    .unwrap();
    // 3. The added line alone is staged from its own box.
    let id = line(&mut app, "+fifth")
        .id
        .replace("diff-line-", "diff-line-checkbox-");
    app.click_id(&id).unwrap();
    app.click_id("diff-apply-lines").unwrap();
    let staged = || repo.git(&["diff", "--cached", "-U0"]).unwrap();
    for _ in 0..100 {
        if staged().contains("+fifth") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let staged = staged();
    assert!(
        staged.contains("+fifth") && !staged.contains("-line 5"),
        "{staged}"
    );
    assert!(app.quit().unwrap());
}

#[test]
fn do_02_context_lines_and_the_rows_between_hunks() {
    let repo = repo(
        "do02",
        &lines(40, &[]),
        &lines(40, &[(5, "fifth"), (30, "thirtieth")]),
    );
    let mut app = launch(&repo, &temp_dir("diffopt").unwrap());
    high_pane(&mut app);
    open_file(&mut app);
    // 1. Three lines around each change: lines 9 to 26 are left out.
    let gap = app.wait_for_id("diff-gap-1").unwrap();
    assert_eq!(gap.label.as_deref(), Some("⋯ 18 unchanged lines"));
    assert!(
        !app.has_id("diff-gap-0").unwrap(),
        "nothing before the first hunk"
    );
    // 2. One line more on each side, and back.
    app.click_id("toolbar-context-more").unwrap();
    app.wait_for("16 left out", |n| {
        n.iter()
            .any(|x| x.id == "diff-gap-1" && x.label.as_deref() == Some("⋯ 16 unchanged lines"))
    })
    .unwrap();
    app.click_id("toolbar-context-less").unwrap();
    app.wait_for("18 left out", |n| {
        n.iter()
            .any(|x| x.id == "diff-gap-1" && x.label.as_deref() == Some("⋯ 18 unchanged lines"))
    })
    .unwrap();
    // 3. A button of the row adds ten lines on each side: git joins the two hunks.
    app.click_id("diff-gap-down-1").unwrap();
    no_id(&mut app, "diff-hunk-1");
    line(&mut app, " line 17");
    // 4. The entire file and back to the default.
    app.click_id("toolbar-entire-file").unwrap();
    line(&mut app, " line 1");
    app.click_id("toolbar-entire-file").unwrap();
    app.wait_for_id("diff-gap-1").unwrap();
    assert!(app.quit().unwrap());
}

#[test]
fn do_03_whitespace_and_wrap_are_remembered_after_a_restart() {
    let long = "word ".repeat(80);
    let long = long.trim_end();
    // Line 2 only gains a space; line 18 becomes a long line.
    let repo = repo("do03", &lines(20, &[]), &lines(20, &[(2, " line 2"), (18, long)]));
    let data = temp_dir("diffopt").unwrap();
    let mut app = launch(&repo, &data);
    high_pane(&mut app);
    open_file(&mut app);
    app.wait_for_id("diff-hunk-1").unwrap();
    // 1. Wrap: the long line goes on in more rows.
    let added = format!("+{long}");
    let height = |node: &Node| node.rect[3] - node.rect[1];
    let one_row = height(&line(&mut app, &added));
    app.click_id("toolbar-wrap").unwrap();
    app.wait_for("wrapped", |n| {
        n.iter()
            .any(|x| is_line(x) && x.label.as_deref() == Some(added.as_str()) && height(x) >= 2.0 * one_row)
    })
    .unwrap();
    // 2. The menu: four modes; ignoring all whitespace leaves the long line's hunk only.
    app.click_id("toolbar-whitespace").unwrap();
    for id in ["ws-none", "ws-eol", "ws-change", "ws-all"] {
        assert!(app.wait_for_id(id).is_ok(), "{id}");
    }
    app.click_id("ws-all").unwrap();
    no_id(&mut app, "diff-hunk-1");
    no_id(&mut app, "ws-all");
    // 3. Both are there after a restart.
    app.wait_idle().unwrap();
    assert!(app.quit().unwrap());
    let mut app = launch(&repo, &data);
    high_pane(&mut app);
    open_file(&mut app);
    assert!(height(&line(&mut app, &added)) >= 2.0 * one_row);
    assert!(!app.has_id("diff-hunk-1").unwrap());
    // 4. Showing whitespace changes again brings the hunk back.
    app.click_id("toolbar-whitespace").unwrap();
    app.click_id("ws-none").unwrap();
    app.wait_for_id("diff-hunk-1").unwrap();
    assert!(app.quit().unwrap());
}

#[test]
fn do_04_a_change_of_spaces_only_leaves_no_differences() {
    let repo = repo("do04", "a\nb\n", "a\n b\n");
    let mut app = launch(&repo, &temp_dir("diffopt").unwrap());
    high_pane(&mut app);
    open_file(&mut app);
    app.click_id("toolbar-whitespace").unwrap();
    app.click_id("ws-all").unwrap();
    let said = app.wait_for_id("file-viewer-message").unwrap();
    assert_eq!(said.label.as_deref(), Some("No differences."));
    assert!(app.quit().unwrap());
}

#[test]
fn do_05_alt_and_the_arrows_go_from_hunk_to_hunk_under_the_pointer() {
    let edit: Vec<(usize, &str)> = (1..=9).map(|n| (n * 30, "changed")).collect();
    let repo = repo("do05", &lines(300, &[]), &lines(300, &edit));
    let mut app = launch(&repo, &temp_dir("diffopt").unwrap());
    high_pane(&mut app);
    open_file(&mut app);
    let top = app.wait_for_id("diff-hunk-0").unwrap().rect[1];
    app.hover_id("diff-hunk-0").unwrap();
    // A hunk starts at its "unchanged lines" row, so that row is what goes to the top.
    let at_top = |app: &mut App, id: &str| {
        app.wait_for(&format!("{id} at the top"), |n| {
            n.iter().any(|x| x.id == id && (x.rect[1] - top).abs() < 1.5)
        })
        .unwrap();
    };
    app.key("ArrowDown", false, false, true).unwrap();
    at_top(&mut app, "diff-gap-1");
    assert!(
        app.has_id("file-viewer-header").unwrap(),
        "the commit list's selection did not move"
    );
    app.key("ArrowDown", false, false, true).unwrap();
    at_top(&mut app, "diff-gap-2");
    app.key("ArrowUp", false, false, true).unwrap();
    at_top(&mut app, "diff-gap-1");
    assert!(app.quit().unwrap());
}
