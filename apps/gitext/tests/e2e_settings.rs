//! E2E suite `settings` (card P7-08, slice a): the Settings dialog's draft (OK, Apply, Cancel) and the five pages that the registry alone
//! describes (General, Appearance, Advanced, Confirmations, Browse repository window), driven through the real window and proven with the
//! file the app writes (`settings.json` in its data folder), never with what the window says about itself.
//!
//! Ported from `settings-pages.test.ts` ("the page tree", "every app setting") and `generic-page.tsx`; the cases that edit the git config
//! pages, the Colors, Revision links, Scripts and Hotkeys pages come with the next slices. Adaptations, each because of how the Rust window
//! differs from the browser one:
//! - the dialog opens from the toolbar's gear (the menu bar has no host);
//! - a control's value is not a node attribute, so what a control holds is proven by the stored file and by reopening the dialog (a select
//!   and a text box also name their value);
//! - a number outside what the schema takes is not applied (the original sends it and shows the core's refusal).
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::{json, Value};

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

/// A repository with one commit and a data folder of its own.
fn fixture(label: &str) -> (TempRepo, PathBuf) {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one\n", "First").unwrap();
    (repo, temp_dir(label).unwrap())
}

/// Starts the app on `data` and opens `repo`.
fn launch(repo: &TempRepo, data: &Path) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![],
        data_dir: Some(data.to_path_buf()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": WINDOW.0, "height": WINDOW.1 }))
        .unwrap();
    app.wait_for_id("dashboard").unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    app.click_id("dashboard-open").unwrap();
    app.wait_for_id("toolbar-commit").unwrap();
    app.wait_idle().unwrap();
    app
}

/// The settings the app has written: the object inside `gitext.settings` of `settings.json`, or an empty object before the first write.
fn stored(data: &Path) -> Value {
    let file = data.join("config").join("GitExt").join("settings.json");
    let Ok(text) = std::fs::read_to_string(file) else {
        return json!({});
    };
    let outer: Value = serde_json::from_str(&text).unwrap();
    match outer.get("gitext.settings").and_then(Value::as_str) {
        Some(inner) => serde_json::from_str(inner).unwrap(),
        None => json!({}),
    }
}

/// Waits (the write is made after the change is committed) until `predicate` holds for what is stored, and returns it.
fn wait_stored(data: &Path, what: &str, predicate: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let now = stored(data);
        if predicate(&now) {
            return now;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {what}; stored: {now}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// True when no node has `id`.
fn absent(nodes: &[Node], id: &str) -> bool {
    !nodes.iter().any(|n| n.id == id)
}

/// Whether the node `id` is there and enabled.
fn enabled(nodes: &[Node], id: &str) -> bool {
    nodes.iter().any(|n| n.id == id && n.enabled)
}

/// The node `id`.
fn node(app: &mut App, id: &str) -> Node {
    app.inspect()
        .unwrap()
        .0
        .into_iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("no node {id}"))
}

/// Whether the node `id` says `text`.
fn says(nodes: &[Node], id: &str, text: &str) -> bool {
    nodes
        .iter()
        .any(|n| n.id == id && n.label.as_deref() == Some(text))
}

/// Opens the Settings dialog from the gear and waits for it.
fn open_settings(app: &mut App) {
    app.click_id("toolbar-settings").unwrap();
    app.wait_for_id("settings-dialog").unwrap();
    app.wait_idle().unwrap();
}

/// Selects the page `id` and waits until the page node names it.
fn go_to(app: &mut App, id: &str) {
    app.click_id(&format!("settings-page-{id}")).unwrap();
    let want = id.to_owned();
    app.wait_for(&format!("the page is {id}"), move |n| {
        says(n, "settings-page", &want)
    })
    .unwrap();
    app.wait_idle().unwrap();
}

/// The id of the control of the setting `key`.
fn ctl(key: &str) -> String {
    format!("setting-{key}")
}

/// Picks `label` in the select of `key`: the list opens under it and the row is pressed.
fn choose(app: &mut App, key: &str, label: &str) {
    app.click_id(&ctl(key)).unwrap();
    app.wait_for_id("setting-option").unwrap();
    app.click_id_with_label("setting-option", label).unwrap();
    app.wait_for("the list closed", |n| absent(n, "setting-option"))
        .unwrap();
}

/// Replaces what is in the box `id` with `text` (select all, then type: an empty text event inserts nothing).
fn replace(app: &mut App, id: &str, text: &str) {
    app.click_id(id).unwrap();
    app.key("A", true, false, false).unwrap();
    app.key("Backspace", false, false, false).unwrap();
    app.type_into(id, text).unwrap();
}

/// Presses OK and waits for the dialog to close.
fn press_ok(app: &mut App) {
    app.click_id("settings-ok").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "settings-dialog"))
        .unwrap();
}

/// `settings-pages.test.ts` "lists every page of the registry with its parent/child structure": every page of the registry has its row,
/// the pages whose settings nothing reads were removed, and the Windows-only shell page is not there on macOS.
#[test]
fn st_01_the_tree_lists_every_page_of_the_registry() {
    let (repo, data) = fixture("settings-tree");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    let (nodes, _, _) = app.inspect().unwrap();
    for id in [
        "gitext",
        "general",
        "appearance",
        "colors",
        "links",
        "scripts",
        "hotkeys",
        "advanced",
        "confirmations",
        "browse",
        "git",
        "gitconfig",
        "gitadvanced",
    ] {
        assert!(!absent(&nodes, &format!("settings-page-{id}")), "page {id}");
    }
    for removed in [
        "sorting",
        "fonts",
        "console",
        "buildserver",
        "detailed",
        "commitdialog",
        "diffviewer",
        "blame",
        "ssh",
        "gitpaths",
        "plugins",
        "shell",
    ] {
        assert!(
            absent(&nodes, &format!("settings-page-{removed}")),
            "page {removed} must not be listed"
        );
    }
    assert!(app.quit().unwrap());
}

/// "pages that save instantly show the note that Cancel does not revert them": the first page has the note, General does not; the
/// footer's Apply is off, OK and Cancel are on.
#[test]
fn st_02_only_the_instant_page_has_the_note_and_apply_starts_off() {
    let (repo, data) = fixture("settings-note");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(!absent(&nodes, "settings-instant-note"));
    go_to(&mut app, "general");
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(absent(&nodes, "settings-instant-note"));
    assert!(enabled(&nodes, "settings-ok") && enabled(&nodes, "settings-cancel"));
    assert!(!enabled(&nodes, "settings-apply"), "nothing was changed");
    assert!(app.quit().unwrap());
}

/// "edits every enabled control on the general page and OK saves them": Behaviour's two controls. A press on the box and a pick in the
/// select turn Apply on; Apply writes both, stays open and turns itself off; the file holds the values; OK then closes; reopened, the select
/// shows the pick.
#[test]
fn st_03_general_edits_are_applied_then_saved_by_ok() {
    let (repo, data) = fixture("settings-general");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "general");
    app.click_id(&ctl("general.startWithRecent")).unwrap();
    app.wait_for("Apply is on", |n| enabled(n, "settings-apply"))
        .unwrap();
    choose(&mut app, "git.defaultPullAction", "Pull - rebase");
    // 1. Nothing is written before Apply (the dialog only edits a copy).
    assert_eq!(stored(&data), json!({}), "the copy is not saved yet");
    // 2. Apply writes, keeps the dialog and turns itself off.
    app.click_id("settings-apply").unwrap();
    app.wait_for("Apply is off again", |n| !enabled(n, "settings-apply"))
        .unwrap();
    let now = wait_stored(&data, "both values", |v| {
        v["values"]["general.startWithRecent"] == json!(true)
            && v["git"]["defaultPullAction"] == json!("rebase")
    });
    assert_eq!(now["values"]["general.startWithRecent"], json!(true));
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(!absent(&nodes, "settings-dialog"), "Apply keeps the dialog open");
    // 3. OK with nothing more to write closes.
    press_ok(&mut app);
    // 4. Reopened, the select shows what was saved.
    open_settings(&mut app);
    go_to(&mut app, "general");
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(says(&nodes, &ctl("git.defaultPullAction"), "Pull - rebase"));
    assert!(!enabled(&nodes, "settings-apply"), "a reopened dialog is clean");
    assert!(app.quit().unwrap());
}

/// "edits every enabled control on the appearance page and OK saves them": the date format and the interface style (selects), the font size
/// (a number box), the dock badge and the notifications (selects). OK alone saves and closes, and the file holds all five.
#[test]
fn st_04_appearance_selects_and_the_number_are_saved_by_ok() {
    let (repo, data) = fixture("settings-appearance");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "appearance");
    choose(&mut app, "appearance.dateFormat", "ISO 8601");
    replace(&mut app, &ctl("appearance.fontSizePx"), "15");
    choose(
        &mut app,
        "appearance.interfaceStyle",
        "Classic (Windows-style layout)",
    );
    choose(&mut app, "appearance.dockBadge", "Number of changed files");
    choose(
        &mut app,
        "appearance.notifications",
        "Only when GitExt is not the active app",
    );
    // 1. "Only when GitExt is not the active app" is the default: picking it again changes nothing in the file, the others do.
    press_ok(&mut app);
    let now = wait_stored(&data, "the appearance values", |v| {
        v["appearance"]["fontSizePx"] == json!(15)
    });
    assert_eq!(now["appearance"]["dateFormat"], json!("iso"));
    assert_eq!(now["values"]["appearance.interfaceStyle"], json!("classic"));
    assert_eq!(now["values"]["appearance.dockBadge"], json!("changes"));
    assert_eq!(now["values"]["appearance.notifications"], json!("inactive"));
    // 2. The font size is a whole number in the file, like the original writes it.
    assert!(now["appearance"]["fontSizePx"].is_i64(), "{now}");
    assert!(app.quit().unwrap());
}

/// "edits every enabled control on the confirmations page": seven boxes in three groups; pressing each flips it, and the section in the
/// file has all seven flipped.
#[test]
fn st_05_every_confirmation_can_be_switched() {
    let (repo, data) = fixture("settings-confirmations");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "confirmations");
    let keys = [
        ("amend", true),
        ("resetHard", true),
        ("cleanUntracked", true),
        ("push", false),
        ("deleteUnmergedBranch", true),
        ("forcePush", true),
        ("dropStash", true),
    ];
    for (key, _) in keys {
        app.click_id(&ctl(&format!("confirmations.{key}"))).unwrap();
    }
    press_ok(&mut app);
    let now = wait_stored(&data, "the confirmations", |v| v.get("confirmations").is_some());
    for (key, was) in keys {
        assert_eq!(now["confirmations"][key], json!(!was), "confirmations.{key}");
    }
    assert!(app.quit().unwrap());
}

/// "Browse repository window": the terminal application is a text box; typing a name and pressing OK stores it.
#[test]
fn st_06_the_terminal_application_is_a_text_setting() {
    let (repo, data) = fixture("settings-terminal");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "browse");
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(
        says(&nodes, &ctl("browse.terminalApp"), "Terminal"),
        "the default"
    );
    replace(&mut app, &ctl("browse.terminalApp"), "iTerm");
    app.wait_for("the box says iTerm", |n| {
        says(n, &ctl("browse.terminalApp"), "iTerm")
    })
    .unwrap();
    press_ok(&mut app);
    wait_stored(&data, "the terminal app", |v| {
        v["values"]["browse.terminalApp"] == json!("iTerm")
    });
    assert!(app.quit().unwrap());
}

/// "a control that depends on another is disabled until that one is ticked": "Check for release candidate versions" waits for "Check for
/// updates weekly", and goes back to waiting when that one is unticked (its own value stays what it was).
#[test]
fn st_07_a_dependent_box_waits_for_its_controller() {
    let (repo, data) = fixture("settings-dependency");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "advanced");
    let rc = ctl("advanced.checkForRc");
    let weekly = ctl("advanced.checkForUpdates");
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(!enabled(&nodes, &rc), "waits for the weekly check");
    assert!(enabled(&nodes, &weekly));
    // 1. The harness refuses to press a disabled widget, which is the proof that the box is disabled for a user too.
    let refused = app.click_id(&rc).unwrap_err();
    assert!(refused.contains("disabled"), "{refused}");
    assert!(!enabled(&app.inspect().unwrap().0, "settings-apply"));
    // 2. Ticking the weekly check frees it; tick it too.
    app.click_id(&weekly).unwrap();
    app.wait_for("the release candidate box is enabled", |n| enabled(n, &rc))
        .unwrap();
    app.click_id(&rc).unwrap();
    // 3. Unticking the weekly check holds the other back again, with its value as it was.
    app.click_id(&weekly).unwrap();
    app.wait_for("the release candidate box waits again", |n| !enabled(n, &rc))
        .unwrap();
    press_ok(&mut app);
    let now = wait_stored(&data, "the advanced values", |v| v.get("values").is_some());
    assert_eq!(now["values"]["advanced.checkForRc"], json!(true));
    assert_eq!(now["values"]["advanced.checkForUpdates"], json!(false));
    assert!(app.quit().unwrap());
}

/// "Cancel discards the edits of a non-instant page": Cancel, the close control and Escape each close without writing anything, and the
/// dialog reopened shows the old value.
#[test]
fn st_08_cancel_escape_and_the_close_control_discard_the_edits() {
    let (repo, data) = fixture("settings-cancel");
    let mut app = launch(&repo, &data);
    for how in ["cancel", "escape", "close"] {
        open_settings(&mut app);
        go_to(&mut app, "confirmations");
        app.click_id(&ctl("confirmations.amend")).unwrap();
        app.wait_for("Apply is on", |n| enabled(n, "settings-apply"))
            .unwrap();
        match how {
            "cancel" => app.click_id("settings-cancel").unwrap(),
            "escape" => app.key("Escape", false, false, false).unwrap(),
            _ => app.click_id("dialog-close").unwrap(),
        }
        app.wait_for("the dialog closed", |n| absent(n, "settings-dialog"))
            .unwrap();
    }
    // 1. Nothing was written, whichever way the dialog was left.
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(stored(&data), json!({}), "nothing was saved");
    // 2. Reopened, the box still has its old value: pressing it and Apply writes `false`, so the old value was `true`.
    open_settings(&mut app);
    go_to(&mut app, "confirmations");
    app.click_id(&ctl("confirmations.amend")).unwrap();
    app.click_id("settings-apply").unwrap();
    let now = wait_stored(&data, "the amend confirmation", |v| {
        v.get("confirmations").is_some()
    });
    assert_eq!(now["confirmations"]["amend"], json!(false));
    assert!(app.quit().unwrap());
}

/// "all of them are still there after the app is restarted": values saved by OK are what a new run of the app shows.
#[test]
fn st_09_saved_values_survive_a_restart() {
    let (repo, data) = fixture("settings-restart");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "appearance");
    choose(&mut app, "appearance.dateFormat", "Locale default");
    go_to(&mut app, "browse");
    replace(&mut app, &ctl("browse.terminalApp"), "Warp");
    press_ok(&mut app);
    wait_stored(&data, "both values", |v| {
        v["appearance"]["dateFormat"] == json!("locale") && v["values"]["browse.terminalApp"] == json!("Warp")
    });
    assert!(app.quit().unwrap());
    // 1. A new run of the app on the same data folder.
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "appearance");
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(says(&nodes, &ctl("appearance.dateFormat"), "Locale default"));
    go_to(&mut app, "browse");
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(says(&nodes, &ctl("browse.terminalApp"), "Warp"));
    assert!(app.quit().unwrap());
}

/// `generic-page.tsx` `NumberBox`: a number the schema takes (10 to 24, whole) is the draft's value; one it refuses is not applied (the box
/// is red and Apply stays off), and a refused number never reaches the file.
#[test]
fn st_10_a_number_outside_the_schema_is_not_applied() {
    let (repo, data) = fixture("settings-number");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "appearance");
    let font = ctl("appearance.fontSizePx");
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(says(&nodes, &font, "13"), "the default");
    for refused in ["9", "25", "13.5", "abc"] {
        replace(&mut app, &font, refused);
        app.wait_for("the box shows what was typed", |n| says(n, &font, refused))
            .unwrap();
        let (nodes, _, _) = app.inspect().unwrap();
        assert!(
            !enabled(&nodes, "settings-apply"),
            "{refused} must not turn Apply on"
        );
    }
    // 1. The edges are taken.
    replace(&mut app, &font, "24");
    app.wait_for("Apply is on", |n| enabled(n, "settings-apply"))
        .unwrap();
    press_ok(&mut app);
    let now = wait_stored(&data, "the font size", |v| v.get("appearance").is_some());
    assert_eq!(now["appearance"]["fontSizePx"], json!(24));
    assert!(app.quit().unwrap());
}

/// A select's list: it opens under the box with the registry's choices, a press outside or Escape closes only the list (the dialog stays),
/// and a pick closes it.
#[test]
fn st_11_a_select_list_closes_alone_and_picks() {
    let (repo, data) = fixture("settings-list");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "general");
    let pull = ctl("git.defaultPullAction");
    app.click_id(&pull).unwrap();
    app.wait_for_id("setting-option").unwrap();
    let rows = app.labels_of_all("setting-option").unwrap();
    assert_eq!(rows, ["Pull - merge", "Pull - rebase", "Fetch"]);
    // 1. Escape closes the list and leaves the dialog.
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the list closed", |n| absent(n, "setting-option"))
        .unwrap();
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(!absent(&nodes, "settings-dialog"), "Escape closed the list only");
    // 2. A second press on the box opens it and a third closes it.
    app.click_id(&pull).unwrap();
    app.wait_for_id("setting-option").unwrap();
    app.click_id(&pull).unwrap();
    app.wait_for("the list closed again", |n| absent(n, "setting-option"))
        .unwrap();
    // 3. A pick sets the value; the box names it.
    choose(&mut app, "git.defaultPullAction", "Fetch");
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(says(&nodes, &pull, "Fetch"));
    assert!(enabled(&nodes, "settings-apply"));
    assert!(app.quit().unwrap());
}

/// `settings-dialog.tsx` `onSubmit`: Enter saves what changed and closes, like OK.
#[test]
fn st_12_enter_saves_and_closes() {
    let (repo, data) = fixture("settings-enter");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "confirmations");
    app.click_id(&ctl("confirmations.forcePush")).unwrap();
    app.key("Enter", false, false, false).unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "settings-dialog"))
        .unwrap();
    let now = wait_stored(&data, "the confirmations", |v| v.get("confirmations").is_some());
    assert_eq!(now["confirmations"]["forcePush"], json!(false));
    assert!(app.quit().unwrap());
}

/// Whether `actual` is within `tolerance` of `expected`.
fn near(actual: f32, expected: f32, tolerance: f32) -> bool {
    (actual - expected).abs() <= tolerance
}

/// The rectangle of node `id` relative to the dialog body's corner (the search box sits 8 px right of it and 10 px under it).
fn body_rect(app: &mut App, id: &str, corner: (f32, f32)) -> [f32; 4] {
    let n = node(app, id);
    // 1. The window reports f64; the numbers compared are small, so f32 holds them exactly enough.
    let [left, top, right, bottom] = n.rect.map(|v| v as f32);
    [left - corner.0, top - corner.1, right - left, bottom - top]
}

/// Asserts that `actual` is where Chromium put the original's markup (`expected` is `[x, y, width, height]`; a width or height of 0 is not
/// compared: a label's width depends on the font).
fn assert_rect(what: &str, actual: [f32; 4], expected: [f32; 4], tolerance: f32) {
    for (index, name) in ["x", "y", "width", "height"].into_iter().enumerate() {
        if expected[index] == 0.0 && index >= 2 {
            continue;
        }
        assert!(
            near(actual[index], expected[index], tolerance),
            "{what}: {name} is {} where the original has {} ({actual:?} against {expected:?})",
            actual[index],
            expected[index]
        );
    }
}

/// Every position of the generic pages against the original's markup under its CSS in headless Chromium (the mac skin, a 1000 x 700
/// dialog): the title's box ends at 51.59; a group's legend is 14.84 high and its first row 22.85 below; boxes are 15 px at x 228 with
/// their rows 17.55 high and 8 px apart; a form row has its label column 230 px wide, its control at x 468 (a select 290, a number 60, a text
/// box 496 wide, all 24 high) and is 30 px high, or 38.38 when the label wraps; groups are 25 px apart.
#[test]
fn st_13_the_pages_sit_where_chromium_puts_them() {
    let (repo, data) = fixture("settings-layout");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    let search = node(&mut app, "settings-search");
    let corner = (search.rect[0] as f32 - 8.0, search.rect[1] as f32 - 10.0);
    // 1. General.
    go_to(&mut app, "general");
    let page = body_rect(&mut app, "settings-page", corner);
    assert!(near(page[0], 228.0, 0.6) && near(page[1], 51.59, 0.6), "{page:?}");
    let legend = body_rect(&mut app, "settings-group:Behaviour", corner);
    assert_rect("Behaviour legend", legend, [228.0, 51.59, 736.0, 14.84], 0.6);
    let check = body_rect(&mut app, &ctl("general.startWithRecent"), corner);
    assert!(
        near(check[0], 228.0, 0.6) && near(check[1], 75.7, 0.7),
        "check box {check:?}"
    );
    assert!(
        near(check[3], 17.55, 0.7) || near(check[3], 15.0, 0.7),
        "{check:?}"
    );
    let select = body_rect(&mut app, &ctl("git.defaultPullAction"), corner);
    assert_rect("pull select", select, [468.0, 102.98, 290.0, 24.0], 0.7);
    // 2. Appearance: the first select, the number box and the label that wraps (its select is lower by the extra line).
    go_to(&mut app, "appearance");
    let date = body_rect(&mut app, &ctl("appearance.dateFormat"), corner);
    assert_rect("date select", date, [468.0, 77.44, 290.0, 24.0], 0.7);
    let font = body_rect(&mut app, &ctl("appearance.fontSizePx"), corner);
    assert_rect("font size", font, [468.0, 115.44, 60.0, 24.0], 0.7);
    let wrapped = body_rect(&mut app, &ctl("appearance.notifications"), corner);
    assert_rect("notifications select", wrapped, [468.0, 233.63, 290.0, 24.0], 0.8);
    let label = body_rect(&mut app, "setting-label-appearance.notifications", corner);
    assert!(
        near(label[3], 32.38, 1.0),
        "the long label takes two lines of 16.19: {label:?}"
    );
    // 3. Confirmations: three groups 116.49 px apart at first.
    go_to(&mut app, "confirmations");
    let tops: Vec<f32> = ["Commits", "Branches", "Stash"]
        .into_iter()
        .map(|t| body_rect(&mut app, &format!("settings-group:{t}"), corner)[1])
        .collect();
    assert!(
        near(tops[0], 51.59, 0.6) && near(tops[1], 168.08, 0.7) && near(tops[2], 284.56, 0.8),
        "{tops:?}"
    );
    let amend = body_rect(&mut app, &ctl("confirmations.amend"), corner);
    assert!(near(amend[1], 75.7, 0.7), "{amend:?}");
    // 4. Browse: a text box 496 wide beside its label.
    go_to(&mut app, "browse");
    let terminal = body_rect(&mut app, &ctl("browse.terminalApp"), corner);
    assert_rect("terminal box", terminal, [468.0, 77.44, 496.0, 24.0], 0.7);
    assert!(app.quit().unwrap());
}
