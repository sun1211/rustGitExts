//! E2E suite `layout`: in the real window at 1280 x 773, the widgets sit where the Electron reference pictures put them.
//!
//! The expected rectangles are read from the reference dumps (`docs/plan/05-rust-migration/parity/electron-native/
//! <state>.layout.json`: the `data-testid` rect of every element), never from the Rust code. A tolerance of 2 logical px
//! covers rounding of the browser's fractional layout. Each case names the cards of `parity/PLAN.md` it proves.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::path::PathBuf;

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use serde_json::{json, Value};

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

/// Allowed difference between the reference rectangle and the Rust one, in logical pixels. The reference rectangles are
/// whole numbers, so 1 only absorbs anti-aliased widths such as the search field (858 wide in the reference).
const TOLERANCE: f64 = 1.0;

fn reference(state: &str) -> Vec<Value> {
    // Why: the dumps live next to the pictures, in the repository.
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/plan/05-rust-migration/parity/electron-native")
        .join(format!("{state}.layout.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// `[x, y, w, h]` of the nth element with this test id in a reference dump.
fn expected_rect(dump: &[Value], test_id: &str, nth: usize) -> [f64; 4] {
    let row = dump
        .iter()
        .filter(|e| e["testid"] == json!(test_id))
        .nth(nth)
        .unwrap_or_else(|| panic!("the reference has no {test_id} #{nth}"));
    ["x", "y", "w", "h"].map(|k| row[k].as_f64().unwrap())
}

fn launch(data_dir: &std::path::Path) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: vec![],
        args: vec![],
        data_dir: Some(data_dir.to_path_buf()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": WINDOW.0, "height": WINDOW.1 }))
        .unwrap();
    app.wait_idle().unwrap();
    app
}

/// `[x, y, w, h]` of a Rust node.
fn rect_of(node: &Node) -> [f64; 4] {
    [
        node.rect[0],
        node.rect[1],
        node.rect[2] - node.rect[0],
        node.rect[3] - node.rect[1],
    ]
}

/// Asserts that every listed test id sits at its reference rectangle; the message names the id, both rects and the state.
fn assert_layout(app: &mut App, state: &str, ids: &[(&str, usize)]) {
    let dump = reference(state);
    for (id, nth) in ids {
        let want = expected_rect(&dump, id, *nth);
        let nodes = app.wait_for(&format!("{id} on screen"), |n| n.iter().any(|x| x.id == *id));
        let nodes = nodes.unwrap();
        let got = rect_of(nodes.iter().filter(|n| n.id == *id).nth(*nth).unwrap());
        for (axis, (g, w)) in ["x", "y", "w", "h"].iter().zip(got.iter().zip(want.iter())) {
            assert!(
                (g - w).abs() <= TOLERANCE,
                "{state}: {id} {axis}: Rust {g:.1}, Electron {w:.1} (rect Rust {got:?}, Electron {want:?})"
            );
        }
    }
}

/// UI-S5: the dashboard's three start buttons and its list area sit where the reference puts them.
#[test]
fn ui_s5_01_dashboard_start_buttons_and_list() {
    let data = temp_dir("layout-dashboard").unwrap();
    let mut app = launch(&data);
    app.wait_for_id("dashboard").unwrap();
    assert_layout(
        &mut app,
        "001-dashboard-empty",
        &[
            ("dashboard-open", 0),
            ("dashboard-clone", 0),
            ("dashboard-create", 0),
            ("dashboard-search", 0),
            ("dashboard-list", 0),
        ],
    );
    assert!(app.quit().unwrap());
}

/// UI-S5: the three start buttons carry the reference labels, in the reference order.
#[test]
fn ui_s5_02_dashboard_button_labels() {
    let data = temp_dir("layout-dashboard-labels").unwrap();
    let mut app = launch(&data);
    app.wait_for_id("dashboard").unwrap();
    let dump = reference("001-dashboard-empty");
    for id in ["dashboard-open", "dashboard-clone", "dashboard-create"] {
        let want = dump
            .iter()
            .find(|e| e["testid"] == json!(id))
            .and_then(|e| e["text"].as_str())
            .unwrap()
            .to_owned();
        assert_eq!(app.label_of(id).unwrap().as_deref(), Some(want.as_str()), "{id}");
    }
    assert!(app.quit().unwrap());
}
