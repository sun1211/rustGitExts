//! P8-04e: the card of the commit the pointer rests on (`commit-hover-card.tsx`; `revision-grid.test.ts` "hovering a commit for a moment shows
//! a card with its subject, author and id").
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

const MESSAGE: &str = "Bravo commit\n\n## Notes\n- a **bold** item with `code`\nthird\nfourth\nfifth\nsixth";

fn launch(repo: &TempRepo) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![repo.path().to_string_lossy().into_owned()],
        data_dir: Some(temp_dir("commit-hover").unwrap()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.wait_for_id("row-commit").unwrap();
    app.wait_idle().unwrap();
    app
}

fn rect(app: &mut App, id: &str) -> [f64; 4] {
    app.wait_for_id(id).unwrap().rect
}

fn gone(app: &mut App) {
    app.wait_for("the card closed", |n: &[Node]| {
        n.iter().all(|x| x.id != "commit-hover-card")
    })
    .unwrap();
}

#[test]
fn hc_01_resting_on_a_commit_shows_its_card_and_leaving_closes_it() {
    let repo = TempRepo::in_folder("commit-hover").unwrap();
    repo.git(&["commit", "-q", "--allow-empty", "-m", MESSAGE])
        .unwrap();
    repo.git(&["tag", "v1"]).unwrap();
    let short = repo.git(&["rev-parse", "HEAD"]).unwrap()[..8].to_owned();
    let mut app = launch(&repo);
    let row = rect(&mut app, "row-commit");
    app.hover_id("row-commit").unwrap();
    let card = rect(&mut app, "commit-hover-card");
    // 1. What it says.
    let mut said = |id: &str| app.label_of(id).unwrap().unwrap();
    assert_eq!(said("commit-hover-title"), "Bravo commit");
    assert!(said("commit-hover-author").starts_with("E2E Tester · "));
    assert_eq!(
        said("commit-hover-description"),
        "## Notes\n- a **bold** item with `code`\nthird\nfourth\nfifth…"
    );
    let summary = said("commit-hover-summary");
    assert!(summary.starts_with(&format!("{short} · ")), "{summary}");
    assert!(summary.contains("main") && summary.contains("v1"), "{summary}");
    // 2. 360 px wide, 6 px under the row.
    assert!((card[2] - card[0] - 360.0).abs() < 0.6, "{card:?}");
    assert!((card[1] - row[3] - 6.0).abs() < 0.6, "{card:?} under {row:?}");
    // 3. The pointer elsewhere: it closes.
    app.hover_id("toolbar-search").unwrap();
    gone(&mut app);
    assert!(app.quit().unwrap());
}

#[test]
fn hc_02_the_card_takes_no_click_and_a_menu_has_no_card_over_it() {
    let repo = TempRepo::in_folder("commit-hover").unwrap();
    for i in 0..8 {
        repo.commit_file("a.txt", &format!("{i}\n"), &format!("Commit {i}"))
            .unwrap();
    }
    let mut app = launch(&repo);
    // 1. A row that the first row's card covers is still selected by a click.
    app.hover_id("row-commit").unwrap();
    let card = rect(&mut app, "commit-hover-card");
    let (nodes, _, _) = app.inspect().unwrap();
    let covered = nodes
        .iter()
        .filter(|n| n.id == "row-commit")
        .find(|n| n.rect[1] > card[1] && n.rect[3] < card[3])
        .expect("a row under the card")
        .clone();
    let subject = covered.label.clone().unwrap();
    app.click_at(covered.rect[0] + 10.0, (covered.rect[1] + covered.rect[3]) / 2.0)
        .unwrap();
    app.wait_for("the clicked commit is the selected one", |n: &[Node]| {
        n.iter()
            .any(|x| x.id == "commit-info-message" && x.label.as_deref().is_some_and(|l| l.trim() == subject))
    })
    .unwrap();
    // 2. With the row's menu open the card is gone.
    app.right_click_id("row-commit").unwrap();
    app.wait_for_id("grid-menu").unwrap();
    gone(&mut app);
    assert!(app.quit().unwrap());
}
