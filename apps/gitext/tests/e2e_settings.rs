//! E2E suite `settings` (card P7-08, slice a): the Settings dialog's draft (OK, Apply, Cancel) and the five pages that the registry alone
//! describes (General, Appearance, Advanced, Confirmations, Browse repository window), driven through the real window and proven with the
//! file the app writes (`settings.json` in its data folder), never with what the window says about itself.
//!
//! Ported from `settings-pages.test.ts` ("the page tree", "every app setting", "git pages") and `generic-page.tsx`; the Colors, Revision
//! links, Scripts and Hotkeys pages and the Browse buttons come with the next slices. Adaptations, each because of how the Rust window
//! differs from the browser one:
//! - the dialog opens from the toolbar's gear (the menu bar has no host);
//! - a control's value is not a node attribute, so what a control holds is proven by the stored file and by reopening the dialog (a select
//!   and a text box also name their value);
//! - a number outside what the schema takes is not applied (the original sends it and shows the core's refusal);
//! - the original's "a failed git write" case makes `.git/config` read-only, which git does not mind (it writes a lock file and renames it
//!   over the config), so that case passes there whatever happens; here the failure is made for real with a stale `.git/config.lock`.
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
    app.open_picked("dashboard-open").unwrap();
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

/// Owner, 2026-12-25: with the keyboard in the page list Enter does nothing, as in the original.
#[test]
fn st_12b_enter_in_the_page_list_does_nothing() {
    let (repo, data) = fixture("settings-enter-tree");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "confirmations");
    app.key("Enter", false, false, false).unwrap();
    app.wait_idle().unwrap();
    assert!(app.has_id("settings-dialog").unwrap());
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

/// The path of the global git config of this repository's environment (`GIT_CONFIG_GLOBAL`).
fn global_config(repo: &TempRepo) -> PathBuf {
    repo.env()
        .into_iter()
        .find(|(k, _)| k == "GIT_CONFIG_GLOBAL")
        .map(|(_, v)| PathBuf::from(v))
        .expect("GIT_CONFIG_GLOBAL")
}

/// `git config --local --get <key>` of the repository: the value, or `None` when the key is not set.
fn local_value(repo: &TempRepo, key: &str) -> Option<String> {
    repo.git(&["config", "--local", "--get", key]).ok()
}

/// What the file `path` holds for `key` (`git config --file`), or `None`.
fn file_value(repo: &TempRepo, path: &Path, key: &str) -> Option<String> {
    repo.git(&["config", "--file", &path.to_string_lossy(), "--get", key])
        .ok()
}

/// The ids of the controls on the page that edit git config (`setting-git:...`), in the order the page lists them.
fn git_controls(app: &mut App) -> Vec<Node> {
    let (nodes, _, _) = app.inspect().unwrap();
    let mut found: Vec<Node> = nodes
        .into_iter()
        .filter(|n| n.id.starts_with("setting-git:"))
        .collect();
    found.sort_by(|a, b| {
        a.rect[1]
            .partial_cmp(&b.rect[1])
            .unwrap()
            .then(a.rect[0].partial_cmp(&b.rect[0]).unwrap())
    });
    found
}

/// Picks the source `scope` (`effective`, `local`, `global`, `system`) and waits until the page shows it.
fn pick_source(app: &mut App, scope: &str) {
    app.click_id(&format!("settings-source-{scope}")).unwrap();
    app.wait_idle().unwrap();
}

/// Scrolls the page until the control `id` is fully inside it (the page scrolls when it is taller than the dialog).
fn reveal(app: &mut App, id: &str) {
    for _ in 0..8 {
        let (nodes, _, _) = app.inspect().unwrap();
        let page = nodes.iter().find(|n| n.id == "settings-page").expect("page").rect;
        let control = nodes
            .iter()
            .find(|n| n.id == id)
            .unwrap_or_else(|| panic!("no node {id}"))
            .rect;
        if control[1] >= page[1] && control[3] <= page[3] {
            return;
        }
        // 1. Down when the control is below the page's bottom, up when it is above its top.
        let dy = if control[3] > page[3] {
            control[3] - page[3] + 8.0
        } else {
            control[1] - page[1] - 8.0
        };
        app.scroll_id("settings-page", dy).unwrap();
        app.wait_idle().unwrap();
    }
    panic!("could not scroll {id} into view");
}

/// Edits the text box `id`: scrolls it into view first, then replaces its text.
fn edit(app: &mut App, id: &str, text: &str) {
    reveal(app, id);
    replace(app, id, text);
}

/// "the Git page introduces its subpages": its page is a paragraph, with no Settings source strip.
#[test]
fn st_14_the_git_page_is_an_introduction_without_a_source_strip() {
    let (repo, data) = fixture("settings-intro");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "git");
    app.wait_for("the paragraph", |n| {
        says(
            n,
            "settings-intro",
            "Select one of the subnodes to view or edit the Git settings",
        )
    })
    .unwrap();
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(absent(&nodes, "settings-source"));
    // The sub pages do have it.
    go_to(&mut app, "gitconfig");
    assert!(!absent(&app.inspect().unwrap().0, "settings-source"));
    assert!(app.quit().unwrap());
}

/// "Effective and System scopes are read-only; Local for current repository is editable": the strip lists the four sources with their
/// words; the merged view is the one shown first, it and System offer nothing to edit, Local and Global do; the controls show what git holds
/// at the source (the repository's own identity at Local and in the merged view, the user's file at Global).
#[test]
fn st_15_effective_and_system_are_read_only_and_each_source_shows_its_own_values() {
    let (repo, data) = fixture("settings-scopes");
    // 1. The user's file holds a name and an editor the repository does not.
    std::fs::write(
        global_config(&repo),
        "[user]\n\tname = Global Dev\n[core]\n\teditor = vim-global\n",
    )
    .unwrap();
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "gitconfig");
    let (nodes, _, _) = app.inspect().unwrap();
    for (scope, label) in [
        ("effective", "Effective"),
        ("local", "Local for current repository"),
        ("global", "Global for all repositories"),
        ("system", "System"),
    ] {
        assert!(
            says(&nodes, &format!("settings-source-{scope}"), label),
            "{scope}"
        );
    }
    // 2. Each "?" carries the words of its source.
    for (scope, start) in [
        ("effective", "The merged view git actually uses here"),
        ("local", "This repository's own .git/config."),
        ("global", "Your user-wide ~/.gitconfig."),
        ("system", "The machine-wide git config file"),
    ] {
        let help = nodes
            .iter()
            .find(|n| n.id == format!("help-scope-{scope}"))
            .expect("help");
        assert!(
            help.label.as_deref().unwrap_or("").starts_with(start),
            "{scope}: {:?}",
            help.label
        );
    }
    // 3. The merged view: the repository's name over the user's, the user's editor; nothing can be edited.
    app.wait_for("the merged view is read", |n| {
        says(n, &ctl("git:user.name"), "E2E Tester")
    })
    .unwrap();
    assert!(says(
        &app.inspect().unwrap().0,
        &ctl("git:core.editor"),
        "vim-global"
    ));
    let controls = git_controls(&mut app);
    assert!(
        controls.len() >= 13,
        "the page lists its settings: {}",
        controls.len()
    );
    assert!(
        controls.iter().all(|c| !c.enabled),
        "the merged view is read-only"
    );
    // 4. System: read-only too. A press on its "?" picks it as a press on the row does (the "?" is inside the radio's label).
    pick_source(&mut app, "local");
    app.wait_for("the local file is read", |n| enabled(n, &ctl("git:user.name")))
        .unwrap();
    app.click_id("help-scope-system").unwrap();
    app.wait_for("the system source is shown", |n| {
        !enabled(n, &ctl("git:user.name"))
    })
    .unwrap();
    assert!(git_controls(&mut app).iter().all(|c| !c.enabled));
    // 5. Local: the repository's own value; its controls can be edited.
    pick_source(&mut app, "local");
    app.wait_for("the local file is read", |n| {
        says(n, &ctl("git:user.name"), "E2E Tester")
    })
    .unwrap();
    assert!(
        says(&app.inspect().unwrap().0, &ctl("git:core.editor"), ""),
        "the repository sets no editor"
    );
    assert!(git_controls(&mut app).iter().any(|c| c.enabled));
    // 6. Global: the user's file.
    pick_source(&mut app, "global");
    app.wait_for("the global file is read", |n| {
        says(n, &ctl("git:user.name"), "Global Dev")
    })
    .unwrap();
    assert!(says(
        &app.inspect().unwrap().0,
        &ctl("git:core.editor"),
        "vim-global"
    ));
    assert!(git_controls(&mut app).iter().any(|c| c.enabled));
    assert!(app.quit().unwrap());
}

/// "edits every control of gitconfig and gitadvanced at the local scope and writes real git config values": every enabled control is
/// changed (a text gets a value, the select another choice, a box is flipped), OK writes, and `git config --local --get` is the witness.
#[test]
fn st_16_every_git_control_is_written_at_the_local_source() {
    let (repo, data) = fixture("settings-git-local");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    // 1. Config: every text box and the line-endings select.
    go_to(&mut app, "gitconfig");
    pick_source(&mut app, "local");
    app.wait_for("the local file is read", |n| {
        says(n, &ctl("git:user.name"), "E2E Tester")
    })
    .unwrap();
    let mut expected: Vec<(String, String)> = Vec::new();
    for control in git_controls(&mut app) {
        let key = control.id.trim_start_matches("setting-git:").to_owned();
        if key == "core.autocrlf" {
            continue;
        }
        let text = format!("e2e-{}", key.replace('.', "-"));
        edit(&mut app, &control.id, &text);
        expected.push((key, text));
    }
    assert!(expected.len() >= 12, "{expected:?}");
    reveal(&mut app, &ctl("git:core.autocrlf"));
    choose(
        &mut app,
        "git:core.autocrlf",
        "Checkout as-is, commit Unix-style (\"core.autocrlf\" is set to \"input\")",
    );
    expected.push(("core.autocrlf".to_owned(), "input".to_owned()));
    // 2. Advanced: every box is flipped.
    go_to(&mut app, "gitadvanced");
    pick_source(&mut app, "local");
    app.wait_for("the boxes are enabled", |n| enabled(n, &ctl("git:pull.rebase")))
        .unwrap();
    for control in git_controls(&mut app) {
        let key = control.id.trim_start_matches("setting-git:").to_owned();
        app.click_id(&control.id).unwrap();
        expected.push((key, "true".to_owned()));
    }
    // 3. Nothing is written before OK.
    assert_eq!(local_value(&repo, "pull.rebase"), None);
    press_ok(&mut app);
    for (key, want) in &expected {
        assert_eq!(
            local_value(&repo, key).as_deref(),
            Some(want.as_str()),
            "git config {key}"
        );
    }
    assert!(app.quit().unwrap());
}

/// "clearing a text value unsets the key; unsetting a key that was never set is not an error": the name is removed from the repository's
/// file; the path to the merge tool, which was never set, is cleared without a complaint and the dialog closes.
#[test]
fn st_17_clearing_a_text_removes_the_key_and_a_key_never_set_is_no_error() {
    let (repo, data) = fixture("settings-git-clear");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "gitconfig");
    pick_source(&mut app, "local");
    app.wait_for("the local file is read", |n| {
        says(n, &ctl("git:user.name"), "E2E Tester")
    })
    .unwrap();
    // 1. Typing into a box that was never set and clearing it again leaves a pending edit with an empty value.
    edit(&mut app, &ctl("git:mergetool.path"), "x");
    edit(&mut app, &ctl("git:mergetool.path"), "");
    edit(&mut app, &ctl("git:user.name"), "");
    press_ok(&mut app);
    assert_eq!(local_value(&repo, "user.name"), None, "the key is gone");
    assert_eq!(local_value(&repo, "mergetool.path"), None);
    assert_eq!(
        local_value(&repo, "user.email").as_deref(),
        Some("e2e@example.com"),
        "other keys stay"
    );
    assert!(app.quit().unwrap());
}

/// "a failed git write is reported in the dialog with the keys that failed, and the dialog stays open": git refuses while `.git/config.lock`
/// exists; the banner says so with the key, the dialog stays and keeps the edit; once the lock is gone OK writes it.
#[test]
fn st_18_a_failed_git_write_is_reported_and_the_edit_is_kept() {
    let (repo, data) = fixture("settings-git-fail");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "gitconfig");
    pick_source(&mut app, "local");
    app.wait_for("the local file is read", |n| {
        says(n, &ctl("git:user.name"), "E2E Tester")
    })
    .unwrap();
    edit(&mut app, &ctl("git:user.email"), "blocked@example.com");
    let lock = repo.path().join(".git").join("config.lock");
    std::fs::write(&lock, "").unwrap();
    app.click_id("settings-ok").unwrap();
    let nodes = app
        .wait_for("the failure is shown", |n| !absent(n, "settings-error"))
        .unwrap();
    let words = nodes
        .iter()
        .find(|n| n.id == "settings-error")
        .and_then(|n| n.label.clone())
        .unwrap();
    assert!(
        words.starts_with("Failed to save all settings: git:user.email: "),
        "{words}"
    );
    // 0. They are git's own words, as the original's `stderr.trim()`.
    assert!(words.contains("could not lock config file"), "{words}");
    assert!(!absent(&nodes, "settings-dialog"), "the dialog stays open");
    assert_eq!(
        local_value(&repo, "user.email").as_deref(),
        Some("e2e@example.com"),
        "nothing was written"
    );
    // 1. The edit is still in the box, and the buttons are back.
    assert!(says(&nodes, &ctl("git:user.email"), "blocked@example.com"));
    assert!(enabled(&nodes, "settings-ok") && enabled(&nodes, "settings-apply"));
    // 2. With the lock gone the same press writes it, closes the dialog and the banner is gone.
    std::fs::remove_file(&lock).unwrap();
    press_ok(&mut app);
    assert_eq!(
        local_value(&repo, "user.email").as_deref(),
        Some("blocked@example.com")
    );
    assert!(app.quit().unwrap());
}

/// "Apply" with git edits: it writes, the dialog stays, Apply turns off, and the page shows what git now holds; edits made at two sources
/// are both written, each to its own file, the repository's before the user's (the order they were first edited in); app settings and git
/// config are written in one press.
#[test]
fn st_19_apply_writes_edits_of_two_sources_and_the_app_settings_together() {
    let (repo, data) = fixture("settings-git-apply");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    // 1. An app setting, then a local edit, then a global one.
    go_to(&mut app, "general");
    app.click_id(&ctl("general.startWithRecent")).unwrap();
    go_to(&mut app, "gitconfig");
    pick_source(&mut app, "local");
    app.wait_for("the local file is read", |n| enabled(n, &ctl("git:user.name")))
        .unwrap();
    edit(&mut app, &ctl("git:user.name"), "Local Dev");
    pick_source(&mut app, "global");
    app.wait_for("the global file is read", |n| enabled(n, &ctl("git:user.email")))
        .unwrap();
    edit(&mut app, &ctl("git:user.email"), "global@example.com");
    // 2. An edit made at one source is not shown at the other.
    assert!(!says(
        &app.inspect().unwrap().0,
        &ctl("git:user.name"),
        "Local Dev"
    ));
    // 3. Apply writes all three; the dialog stays and Apply is off again.
    app.click_id("settings-apply").unwrap();
    app.wait_for("Apply is off again", |n| {
        !enabled(n, "settings-apply") && !absent(n, "settings-dialog")
    })
    .unwrap();
    wait_stored(&data, "the app setting", |v| {
        v["values"]["general.startWithRecent"] == json!(true)
    });
    assert_eq!(local_value(&repo, "user.name").as_deref(), Some("Local Dev"));
    assert_eq!(
        file_value(&repo, &global_config(&repo), "user.email").as_deref(),
        Some("global@example.com")
    );
    // 4. The page shows what git now holds at the source being shown.
    app.wait_for("the written value is shown", |n| {
        says(n, &ctl("git:user.email"), "global@example.com")
    })
    .unwrap();
    pick_source(&mut app, "local");
    app.wait_for("the local file is read", |n| {
        says(n, &ctl("git:user.name"), "Local Dev")
    })
    .unwrap();
    assert!(app.quit().unwrap());
}

/// "Cancel discards": a git edit that was not written is gone with the dialog, and nothing reaches git.
#[test]
fn st_20_cancel_leaves_git_config_alone() {
    let (repo, data) = fixture("settings-git-cancel");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "gitconfig");
    pick_source(&mut app, "local");
    app.wait_for("the local file is read", |n| enabled(n, &ctl("git:user.name")))
        .unwrap();
    edit(&mut app, &ctl("git:user.name"), "Never Written");
    assert!(
        enabled(&app.inspect().unwrap().0, "settings-apply"),
        "an edit turns Apply on"
    );
    app.click_id("settings-cancel").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "settings-dialog"))
        .unwrap();
    assert_eq!(local_value(&repo, "user.name").as_deref(), Some("E2E Tester"));
    // A reopened dialog is clean.
    open_settings(&mut app);
    assert!(!enabled(&app.inspect().unwrap().0, "settings-apply"));
    assert!(app.quit().unwrap());
}

/// The strip and the two git pages against the original's markup rendered by headless Chromium (mac skin): the strip starts 8 px under the
/// title, is 119.06 high, its four radios 21.55 apart with their "?" after the label; Config has a 170 px label column, rows 38 apart and
/// text boxes 556 wide; Advanced is two columns of 359 px, 377 apart, with the long labels on two lines.
#[test]
fn st_21_the_git_pages_sit_where_chromium_puts_them() {
    let (repo, data) = fixture("settings-git-layout");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    let search = node(&mut app, "settings-search");
    let corner = (search.rect[0] as f32 - 8.0, search.rect[1] as f32 - 10.0);
    go_to(&mut app, "gitconfig");
    pick_source(&mut app, "local");
    app.wait_for("the page is drawn", |n| !absent(n, &ctl("git:user.name")))
        .unwrap();
    // 1. The strip.
    let strip = body_rect(&mut app, "settings-source", corner);
    assert_rect("strip", strip, [228.0, 59.59, 742.0, 119.06], 0.7);
    for (index, scope) in ["effective", "local", "global", "system"].into_iter().enumerate() {
        let radio = body_rect(&mut app, &format!("settings-source-{scope}"), corner);
        let want_y = 83.47 + index as f32 * 21.55;
        assert!(
            near(radio[0], 228.0, 0.6) && near(radio[1], want_y, 0.8),
            "{scope}: {radio:?}"
        );
        let help = body_rect(&mut app, &format!("help-scope-{scope}"), corner);
        assert!(
            near(help[1], want_y + 1.76, 0.8) && near(help[2], 14.0, 0.5),
            "{scope} help {help:?}"
        );
    }
    // 2. Config: the page starts 14 px under the strip.
    let page = body_rect(&mut app, "settings-page", corner);
    assert!(
        near(page[0], 228.0, 0.6) && near(page[1], 192.66, 0.8),
        "{page:?}"
    );
    let name_box = body_rect(&mut app, &ctl("git:user.name"), corner);
    assert_rect("user name", name_box, [408.0, 195.66, 556.0, 24.0], 0.8);
    let email = body_rect(&mut app, &ctl("git:user.email"), corner);
    assert!(near(email[1], 233.66, 0.8), "rows are 38 apart: {email:?}");
    let label = body_rect(&mut app, "setting-label-git:user.name", corner);
    assert!(
        near(label[0], 228.0, 0.6) && near(label[2], 170.0, 0.6),
        "170 px label column: {label:?}"
    );
    // 3. The select takes 290 px, wherever the page has scrolled to.
    reveal(&mut app, &ctl("git:core.autocrlf"));
    let crlf = node(&mut app, &ctl("git:core.autocrlf"));
    assert!(
        near(crlf.rect[2] as f32 - crlf.rect[0] as f32, 290.0, 0.7),
        "{:?}",
        crlf.rect
    );
    // 4. Advanced: two columns.
    go_to(&mut app, "gitadvanced");
    app.wait_for("the boxes are drawn", |n| !absent(n, &ctl("git:pull.rebase")))
        .unwrap();
    let first = body_rect(&mut app, &ctl("git:pull.rebase"), corner);
    let second = body_rect(&mut app, &ctl("git:fetch.prune"), corner);
    let third = body_rect(&mut app, &ctl("git:merge.autostash"), corner);
    assert!(
        near(first[0], 228.0, 0.6) && near(second[0], 605.0, 0.8),
        "columns: {first:?} {second:?}"
    );
    // The first label wraps on two lines (the item is 35.09 high) and its neighbour's stays on one (17.55); the next row starts 41.09 under the
    // first, and an item is as wide as the text it holds, at most the column.
    assert!(
        near(first[1], 192.66, 0.8) && near(first[3], 35.09, 0.8),
        "two lines: {first:?}"
    );
    assert!(
        near(second[1], 193.92, 0.8) && near(second[3], 15.0, 0.8),
        "one line (the item is its 15 px box, 1.27 under the row's top): {second:?}"
    );
    assert!(
        near(third[1], 233.75, 1.0) && near(third[3], 35.09, 0.8),
        "second row: {third:?}"
    );
    assert!(
        first[2] <= 359.5 && second[2] <= 359.5,
        "within the column: {first:?} {second:?}"
    );
    assert!(app.quit().unwrap());
}

/// `settings-help.test.ts` "the options on %s carry no help icon; only the Settings source choices do": on both git pages the only "?"
/// icons are the four of the strip.
#[test]
fn st_22_only_the_source_choices_carry_a_help_icon() {
    let (repo, data) = fixture("settings-help");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    for page in ["gitconfig", "gitadvanced"] {
        go_to(&mut app, page);
        pick_source(&mut app, "local");
        let (nodes, _, _) = app.inspect().unwrap();
        let helps: Vec<&str> = nodes
            .iter()
            .filter(|n| n.id.starts_with("help-"))
            .map(|n| n.id.as_str())
            .collect();
        assert_eq!(
            helps,
            [
                "help-scope-effective",
                "help-scope-local",
                "help-scope-global",
                "help-scope-system"
            ],
            "{page}"
        );
    }
    assert!(app.quit().unwrap());
}

/// `settings-help.test.ts` "each Settings source option has its own help icon, stacked one under the other": four radios at four different
/// heights, each with a "?" that says what its source is.
#[test]
fn st_23_each_source_has_its_own_help_stacked_one_under_the_other() {
    let (repo, data) = fixture("settings-help-words");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "gitconfig");
    let (nodes, _, _) = app.inspect().unwrap();
    for (scope, phrase) in [
        ("effective", "merged view"),
        ("local", ".git/config"),
        ("global", "~/.gitconfig"),
        ("system", "machine-wide"),
    ] {
        let help = nodes
            .iter()
            .find(|n| n.id == format!("help-scope-{scope}"))
            .expect("help");
        assert!(
            help.label.as_deref().unwrap_or("").contains(phrase),
            "help-scope-{scope}: {:?}",
            help.label
        );
    }
    let mut tops: Vec<i64> = ["effective", "local", "global", "system"]
        .iter()
        .map(|scope| {
            nodes
                .iter()
                .find(|n| n.id == format!("settings-source-{scope}"))
                .expect("radio")
                .rect[1]
                .round() as i64
        })
        .collect();
    tops.dedup();
    assert_eq!(tops.len(), 4, "four rows one under the other: {tops:?}");
    assert!(app.quit().unwrap());
}

/// An executable shell script in the app's data folder: the file the fake picker answers with.
fn make_script(data: &Path, name: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = data.join(name);
    std::fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// Opens Config at the local source and waits until the repository's own file is shown.
fn open_config_local(app: &mut App) {
    open_settings(app);
    go_to(app, "gitconfig");
    pick_source(app, "local");
    app.wait_for("the local file is read", |n| enabled(n, &ctl("git:user.name")))
        .unwrap();
}

/// Presses Apply and waits until it is off again (the save is written and the page shows what git holds).
fn press_apply(app: &mut App) {
    app.click_id("settings-apply").unwrap();
    app.wait_for("Apply is off again", |n| {
        !enabled(n, "settings-apply") && !absent(n, "settings-dialog")
    })
    .unwrap();
}

/// The Browse buttons on the page, by id.
fn browse_buttons(app: &mut App) -> Vec<String> {
    let (nodes, _, _) = app.inspect().unwrap();
    nodes
        .into_iter()
        .filter(|n| n.id.starts_with("browse-git:") || n.id.starts_with("tool-browse-"))
        .map(|n| n.id)
        .collect()
}

/// `external-tools.test.ts` "picking an executable for the mergetool names the tool and writes its command": the file the picker answers
/// with names the tool (its file name) and becomes the command git runs; nothing is written before Apply.
#[test]
fn st_24_picking_an_executable_for_the_mergetool_names_it_and_writes_its_command() {
    let (repo, data) = fixture("settings-browse-merge");
    let script = make_script(&data, "e2e-merge.sh");
    let mut app = launch(&repo, &data);
    open_config_local(&mut app);
    app.fake_pick_folder(&script).unwrap();
    reveal(&mut app, "tool-browse-mergetool");
    app.click_id("tool-browse-mergetool").unwrap();
    app.wait_for("the tool is named", |n| {
        says(n, &ctl("git:merge.tool"), "e2e-merge")
    })
    .unwrap();
    let nodes = app.inspect().unwrap().0;
    assert!(
        nodes.iter().any(|n| n.id == ctl("git:mergetool.cmd")
            && n.label
                .as_deref()
                .is_some_and(|l| l.contains(&*script.to_string_lossy()))),
        "the command runs the file"
    );
    assert!(enabled(&nodes, "settings-apply"), "a pick is an edit");
    assert_eq!(local_value(&repo, "merge.tool"), None, "nothing before Apply");
    press_apply(&mut app);
    assert_eq!(local_value(&repo, "merge.tool").as_deref(), Some("e2e-merge"));
    let cmd = local_value(&repo, "mergetool.cmd").expect("a command");
    assert!(cmd.contains(&*script.to_string_lossy()), "{cmd}");
    assert!(app.quit().unwrap());
}

/// "picking an executable for the difftool does the same for diff.tool": the same, with the diff tool's keys and arguments.
#[test]
fn st_25_picking_an_executable_for_the_difftool_does_the_same() {
    let (repo, data) = fixture("settings-browse-diff");
    let script = make_script(&data, "e2e-diff.sh");
    let mut app = launch(&repo, &data);
    open_config_local(&mut app);
    app.fake_pick_folder(&script).unwrap();
    reveal(&mut app, "tool-browse-difftool");
    app.click_id("tool-browse-difftool").unwrap();
    app.wait_for("the tool is named", |n| {
        says(n, &ctl("git:diff.tool"), "e2e-diff")
    })
    .unwrap();
    press_apply(&mut app);
    assert_eq!(local_value(&repo, "diff.tool").as_deref(), Some("e2e-diff"));
    let cmd = local_value(&repo, "difftool.cmd").expect("a command");
    assert!(cmd.contains(&*script.to_string_lossy()), "{cmd}");
    assert_eq!(
        local_value(&repo, "merge.tool"),
        None,
        "the other tool is left alone"
    );
    assert!(app.quit().unwrap());
}

/// "keeps an already chosen tool name and, for a built-in one, only sets its path": with `merge.tool = meld` the pick goes into the path
/// box and the name and the command stay as they are.
#[test]
fn st_26_a_chosen_built_in_tool_keeps_its_name_and_only_takes_the_path() {
    let (repo, data) = fixture("settings-browse-builtin");
    repo.git(&["config", "--local", "merge.tool", "meld"]).unwrap();
    let script = make_script(&data, "my-meld-wrapper.sh");
    let mut app = launch(&repo, &data);
    open_config_local(&mut app);
    app.fake_pick_folder(&script).unwrap();
    reveal(&mut app, "tool-browse-mergetool");
    app.click_id("tool-browse-mergetool").unwrap();
    let want = script.to_string_lossy().into_owned();
    app.wait_for("the path is set", move |n| {
        says(n, &ctl("git:mergetool.path"), &want)
    })
    .unwrap();
    press_apply(&mut app);
    assert_eq!(local_value(&repo, "merge.tool").as_deref(), Some("meld"));
    assert_eq!(
        local_value(&repo, "mergetool.path").as_deref(),
        Some(&*script.to_string_lossy())
    );
    assert_eq!(local_value(&repo, "mergetool.cmd"), None);
    assert!(app.quit().unwrap());
}

/// "offers no Browse button on the read-only Effective view, only once Local or Global is chosen": none at Effective or System; six at
/// Local and at Global (the editor, the two tool paths, the commit template and the two tool rows).
#[test]
fn st_27_only_a_source_that_can_be_written_offers_browse() {
    let (repo, data) = fixture("settings-browse-offered");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "gitconfig");
    app.wait_for("the merged view is read", |n| {
        says(n, &ctl("git:user.name"), "E2E Tester")
    })
    .unwrap();
    assert_eq!(browse_buttons(&mut app), Vec::<String>::new(), "effective");
    assert!(absent(&app.inspect().unwrap().0, "tool-browse-mergetool"));
    pick_source(&mut app, "system");
    app.wait_idle().unwrap();
    assert_eq!(browse_buttons(&mut app), Vec::<String>::new(), "system");
    for scope in ["local", "global"] {
        pick_source(&mut app, scope);
        app.wait_for("the source is writable", |n| enabled(n, &ctl("git:user.name")))
            .unwrap();
        let mut ids = browse_buttons(&mut app);
        ids.sort();
        assert_eq!(
            ids,
            [
                "browse-git:commit.template",
                "browse-git:core.editor",
                "browse-git:difftool.path",
                "browse-git:mergetool.path",
                "tool-browse-difftool",
                "tool-browse-mergetool"
            ],
            "{scope}"
        );
    }
    assert!(app.quit().unwrap());
}

/// "cancelling the picker changes nothing": no answer is queued, the picker is cancelled, the tool name stays and Apply stays off.
#[test]
fn st_28_cancelling_the_picker_changes_nothing() {
    let (repo, data) = fixture("settings-browse-cancel");
    let mut app = launch(&repo, &data);
    open_config_local(&mut app);
    reveal(&mut app, "tool-browse-mergetool");
    app.click_id("tool-browse-mergetool").unwrap();
    app.wait_idle().unwrap();
    let nodes = app.inspect().unwrap().0;
    assert!(
        says(&nodes, &ctl("git:merge.tool"), ""),
        "the name is still empty"
    );
    assert!(!enabled(&nodes, "settings-apply"));
    app.click_id("browse-git:core.editor").unwrap();
    app.wait_idle().unwrap();
    let nodes = app.inspect().unwrap().0;
    assert!(says(&nodes, &ctl("git:core.editor"), ""));
    assert!(!enabled(&nodes, "settings-apply"));
    assert!(app.quit().unwrap());
}

/// The Browse button of a path setting (`renderExtras`): the file picked goes into that box, is written by Apply, and a pick into one box
/// leaves the others alone.
#[test]
fn st_29_browse_after_a_path_puts_the_file_into_its_box() {
    let (repo, data) = fixture("settings-browse-path");
    let editor = make_script(&data, "my-editor.sh");
    let template = data.join("message.txt");
    std::fs::write(&template, "subject\n").unwrap();
    let mut app = launch(&repo, &data);
    open_config_local(&mut app);
    app.fake_pick_folder(&editor).unwrap();
    reveal(&mut app, "browse-git:core.editor");
    app.click_id("browse-git:core.editor").unwrap();
    let want = editor.to_string_lossy().into_owned();
    app.wait_for("the editor is set", move |n| {
        says(n, &ctl("git:core.editor"), &want)
    })
    .unwrap();
    app.fake_pick_folder(&template).unwrap();
    reveal(&mut app, "browse-git:commit.template");
    app.click_id("browse-git:commit.template").unwrap();
    let want = template.to_string_lossy().into_owned();
    app.wait_for("the template is set", move |n| {
        says(n, &ctl("git:commit.template"), &want)
    })
    .unwrap();
    assert!(says(&app.inspect().unwrap().0, &ctl("git:mergetool.path"), ""));
    press_apply(&mut app);
    assert_eq!(
        local_value(&repo, "core.editor").as_deref(),
        Some(&*editor.to_string_lossy())
    );
    assert_eq!(
        local_value(&repo, "commit.template").as_deref(),
        Some(&*template.to_string_lossy())
    );
    assert_eq!(local_value(&repo, "mergetool.path"), None);
    assert!(app.quit().unwrap());
}

/// A Browse button against the original's markup in headless Chromium: 26 px high, flush with the row's right edge, 8 px after its text
/// box (which is shorter by the button and the gap), centred on the 30 px row; the tool rows' label ends in an ellipsis.
#[test]
fn st_30_a_browse_button_sits_where_chromium_puts_it() {
    let (repo, data) = fixture("settings-browse-layout");
    let mut app = launch(&repo, &data);
    open_config_local(&mut app);
    let search = node(&mut app, "settings-search");
    let corner = (search.rect[0] as f32 - 8.0, search.rect[1] as f32 - 10.0);
    reveal(&mut app, "browse-git:core.editor");
    let button = body_rect(&mut app, "browse-git:core.editor", corner);
    let editor = body_rect(&mut app, &ctl("git:core.editor"), corner);
    let user_name = body_rect(&mut app, &ctl("git:user.name"), corner);
    // 1. Height, the right edge (Chromium: 26 high, right edge at 964 of the dialog's body) and the top (2 px under the row's: 308.66).
    assert!(near(button[3], 26.0, 0.6), "{button:?}");
    assert!(near(button[0] + button[2], 964.0, 0.8), "{button:?}");
    // 2. The width is the label's and its padding: 69.55 in Chromium's font, a few pixels more in the app's.
    assert!((60.0..=80.0).contains(&button[2]), "{button:?}");
    // 3. The box ends 8 px before the button and starts where every box starts; it is centred on the row like the button.
    assert!(
        near(editor[0] + editor[2] + 8.0, button[0], 0.6),
        "{editor:?} {button:?}"
    );
    assert!(near(editor[0], user_name[0], 0.6), "{editor:?} {user_name:?}");
    assert!(
        near(editor[1] + editor[3] / 2.0, button[1] + button[3] / 2.0, 0.6),
        "{editor:?} {button:?}"
    );
    // 4. A row without a button keeps its full 556 px.
    assert!(near(user_name[2], 556.0, 0.6), "{user_name:?}");
    // 5. The tool row's button says "Browse…".
    reveal(&mut app, "tool-browse-mergetool");
    let nodes = app.inspect().unwrap().0;
    assert!(says(&nodes, "tool-browse-mergetool", "Browse\u{2026}"));
    assert!(says(&nodes, "browse-git:core.editor", "Browse"));
    assert!(app.quit().unwrap());
}

/// The window's colour at a logical position (x, y), read from a real screenshot (the picture may be scaled on a retina display).
fn window_pixel(app: &mut App, data: &Path, x: f64, y: f64) -> [u8; 3] {
    let path = data.join("probe.png");
    app.screenshot(&path).unwrap();
    let picture = image::open(&path).unwrap().to_rgba8();
    let scale = f64::from(picture.width()) / WINDOW.0;
    let p = picture.get_pixel((x * scale) as u32, (y * scale) as u32);
    [p[0], p[1], p[2]]
}

/// Whether a colour is dark (the three channels average below 100) or light (above 200).
fn is_dark(pixel: [u8; 3]) -> bool {
    pixel.iter().map(|c| u32::from(*c)).sum::<u32>() < 300
}

fn is_light(pixel: [u8; 3]) -> bool {
    pixel.iter().map(|c| u32::from(*c)).sum::<u32>() > 600
}

/// `settings-pages.test.ts` "Colors page" (the registry group): the five revision-graph options are there under their caption, the theme
/// select lists System, Light, Light+, Dark and Dark+ in that order, and what is changed is saved by OK (an option left alone stays out of
/// the file).
#[test]
fn st_31_the_colors_page_edits_the_graph_options_the_theme_and_colorblind() {
    let (repo, data) = fixture("settings-colors");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "colors");
    let nodes = app.inspect().unwrap().0;
    for key in [
        "colors.alternateBackground",
        "colors.nonRelativesGray",
        "colors.nonRelativesTextGray",
        "colors.highlightAuthored",
        "colors.fillRefLabels",
        "colors.colorblind",
    ] {
        assert!(enabled(&nodes, &ctl(key)), "{key}");
    }
    assert!(says(&nodes, "settings-group:Revision graph", "Revision graph"));
    assert!(says(&nodes, "settings-group:Theme", "Theme"));
    assert!(says(&nodes, &ctl("appearance.theme"), "System"));
    // 1. The theme's list.
    app.click_id(&ctl("appearance.theme")).unwrap();
    app.wait_for_id("setting-option").unwrap();
    let (nodes, _, _) = app.inspect().unwrap();
    let mut options: Vec<&Node> = nodes.iter().filter(|n| n.id == "setting-option").collect();
    options.sort_by(|a, b| a.rect[1].partial_cmp(&b.rect[1]).unwrap());
    let labels: Vec<&str> = options.iter().filter_map(|n| n.label.as_deref()).collect();
    assert_eq!(labels, ["System", "Light", "Light+", "Dark", "Dark+"]);
    app.click_id_with_label("setting-option", "Light+").unwrap();
    app.wait_for("the list closed", |n| absent(n, "setting-option"))
        .unwrap();
    // 2. One graph option off, Colorblind on; nothing is written before OK.
    app.click_id(&ctl("colors.fillRefLabels")).unwrap();
    app.click_id(&ctl("colors.colorblind")).unwrap();
    assert_eq!(stored(&data)["appearance"]["theme"], json!(null));
    press_ok(&mut app);
    let value = wait_stored(&data, "the colours", |v| {
        v["appearance"]["theme"] == json!("light+")
    });
    assert_eq!(value["values"]["colors.fillRefLabels"], json!(false));
    assert_eq!(value["values"]["colors.colorblind"], json!(true));
    assert_eq!(
        value["values"]["colors.alternateBackground"],
        json!(null),
        "an option left alone stays out"
    );
    assert!(app.quit().unwrap());
}

/// "the theme select ... and the choice applies when OK is pressed": picking Dark changes nothing in the window until OK, then the window
/// is drawn dark (read from a real screenshot); picking Light and OK brings it back; a new run starts dark again.
#[test]
fn st_32_the_theme_applies_when_ok_is_pressed_and_survives_a_restart() {
    let (repo, data) = fixture("settings-theme");
    let mut app = launch(&repo, &data);
    assert!(
        is_light(window_pixel(&mut app, &data, 20.0, 600.0)),
        "starts light"
    );
    open_settings(&mut app);
    go_to(&mut app, "colors");
    // The dialog dims the window behind it: what is read now is the light window under the scrim.
    let under_scrim = window_pixel(&mut app, &data, 20.0, 600.0);
    choose(&mut app, "appearance.theme", "Dark");
    // 1. Still the same: the choice is a draft.
    app.wait_idle().unwrap();
    let after_choice = window_pixel(&mut app, &data, 20.0, 600.0);
    assert!(
        under_scrim
            .iter()
            .zip(after_choice.iter())
            .all(|(a, b)| a.abs_diff(*b) <= 2),
        "not before OK: {under_scrim:?} then {after_choice:?}"
    );
    press_ok(&mut app);
    // 2. Dark once the setting is written.
    wait_stored(&data, "the theme", |v| v["appearance"]["theme"] == json!("dark"));
    app.wait_for("the window is dark", |_| true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !is_dark(window_pixel(&mut app, &data, 20.0, 600.0)) {
        assert!(Instant::now() < deadline, "the window never turned dark");
        std::thread::sleep(Duration::from_millis(200));
    }
    // 3. Back to light.
    open_settings(&mut app);
    go_to(&mut app, "colors");
    choose(&mut app, "appearance.theme", "Light");
    press_ok(&mut app);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !is_light(window_pixel(&mut app, &data, 20.0, 600.0)) {
        assert!(Instant::now() < deadline, "the window never turned light");
        std::thread::sleep(Duration::from_millis(200));
    }
    // 4. Dark is kept for the next run.
    open_settings(&mut app);
    go_to(&mut app, "colors");
    choose(&mut app, "appearance.theme", "Dark+");
    press_ok(&mut app);
    wait_stored(&data, "the theme", |v| v["appearance"]["theme"] == json!("dark+"));
    assert!(app.quit().unwrap());
    let mut app = launch(&repo, &data);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !is_dark(window_pixel(&mut app, &data, 20.0, 600.0)) {
        assert!(Instant::now() < deadline, "the new run did not start dark");
        std::thread::sleep(Duration::from_millis(200));
    }
    assert!(app.quit().unwrap());
}

/// The Colors page against the original's markup in headless Chromium: the registry group's boxes 25.55 apart from y 75.7, the Theme group
/// 23 px under it with its select at x 473.52 (a 290 x 24 box) and the Colorblind box at y 277.98.
#[test]
fn st_33_the_colors_page_sits_where_chromium_puts_it() {
    let (repo, data) = fixture("settings-colors-layout");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    let search = node(&mut app, "settings-search");
    let corner = (search.rect[0] as f32 - 8.0, search.rect[1] as f32 - 10.0);
    go_to(&mut app, "colors");
    for (index, key) in [
        "colors.alternateBackground",
        "colors.nonRelativesGray",
        "colors.nonRelativesTextGray",
        "colors.highlightAuthored",
        "colors.fillRefLabels",
    ]
    .into_iter()
    .enumerate()
    {
        let rect = body_rect(&mut app, &ctl(key), corner);
        // A check box's node holds the box and its label, so only where it starts and how high it is are compared.
        assert_rect(key, rect, [228.0, 75.7 + index as f32 * 25.545, 0.0, 15.0], 0.8);
    }
    let select = body_rect(&mut app, &ctl("appearance.theme"), corner);
    assert_rect("theme select", select, [473.52, 249.72, 290.0, 24.0], 0.8);
    let colorblind = body_rect(&mut app, &ctl("colors.colorblind"), corner);
    assert_rect("colorblind", colorblind, [228.0, 277.98, 0.0, 15.0], 0.8);
    assert!(app.quit().unwrap());
}

/// The rules the app has stored for the Revision links page: the text of `values["links.definitions"]` parsed, or an empty list.
fn stored_links(data: &Path) -> Vec<Value> {
    let value = stored(data);
    match value["values"]["links.definitions"].as_str() {
        Some(text) => serde_json::from_str(text).unwrap(),
        None => vec![],
    }
}

/// `settings-pages.test.ts` "Revision links page ... adds a rule, edits its fields, persists it, and deletes it": nothing is selected on an
/// empty page and its fields are off; "Add GitHub issue" adds the starter rule and selects it; the fields edit it; OK stores it (the
/// file is the witness); a new opening lists "Tracker" and selecting it shows its fields; Remove and OK delete it.
#[test]
fn st_34_a_revision_link_rule_is_added_edited_stored_and_removed() {
    let (repo, data) = fixture("settings-links");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "links");
    // 1. The empty page.
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(!absent(&nodes, "links-page"));
    assert!(!absent(&nodes, "links-list"));
    assert!(absent(&nodes, "links-item-0"), "no rule yet");
    assert!(!enabled(&nodes, "links-remove"), "nothing to remove");
    for id in [
        "link-name",
        "link-category",
        "link-pattern",
        "link-nested",
        "link-url",
        "link-enabled",
    ] {
        assert!(!enabled(&nodes, id), "{id} is off without a rule");
    }
    assert!(enabled(&nodes, "links-add-0") && enabled(&nodes, "links-add-1"));
    // 2. Add GitHub issue: its starter values fill the fields, and it is the selected rule.
    app.click_id("links-add-0").unwrap();
    app.wait_for("the rule is listed and selected", |n| {
        says(n, "link-name", "GitHub issue") && enabled(n, "link-name")
    })
    .unwrap();
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(says(&nodes, "links-item-0", "GitHub issue GitHub"));
    assert!(says(&nodes, "link-category", "GitHub"));
    assert!(says(&nodes, "link-pattern", "#\\d+"));
    assert!(says(
        &nodes,
        "link-url",
        "https://github.com/OWNER/REPO/issues/{0}"
    ));
    assert!(enabled(&nodes, "links-remove"));
    // 3. Edit three fields; nothing is stored before OK.
    replace(&mut app, "link-name", "Tracker");
    replace(&mut app, "link-pattern", "T-(\\d+)");
    replace(&mut app, "link-url", "https://tracker.example/{0}");
    assert!(stored_links(&data).is_empty(), "nothing before OK");
    press_ok(&mut app);
    let rules = {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let rules = stored_links(&data);
            if !rules.is_empty() {
                break rules;
            }
            assert!(Instant::now() < deadline, "the rule was never stored");
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0]["name"], json!("Tracker"));
    assert_eq!(rules[0]["searchPattern"], json!("T-(\\d+)"));
    assert_eq!(rules[0]["urlTemplate"], json!("https://tracker.example/{0}"));
    assert_eq!(rules[0]["category"], json!("GitHub"));
    // 4. A new opening lists the rule and selecting it shows its fields.
    open_settings(&mut app);
    go_to(&mut app, "links");
    app.wait_for("the rule is listed", |n| {
        says(n, "links-item-0", "Tracker GitHub")
    })
    .unwrap();
    // The page starts on the first rule.
    assert!(says(&app.inspect().unwrap().0, "link-pattern", "T-(\\d+)"));
    app.click_id("links-item-0").unwrap();
    app.wait_idle().unwrap();
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(says(&nodes, "link-url", "https://tracker.example/{0}"));
    // 5. Remove and OK delete it.
    app.click_id("links-remove").unwrap();
    app.wait_for("the list is empty", |n| absent(n, "links-item-0"))
        .unwrap();
    assert!(
        !enabled(&app.inspect().unwrap().0, "link-name"),
        "nothing is selected after Remove"
    );
    press_ok(&mut app);
    let deadline = Instant::now() + Duration::from_secs(15);
    while !stored_links(&data).is_empty() {
        assert!(Instant::now() < deadline, "the rule was never removed");
        std::thread::sleep(Duration::from_millis(100));
    }
    open_settings(&mut app);
    go_to(&mut app, "links");
    assert!(absent(&app.inspect().unwrap().0, "links-item-0"));
    assert!(app.quit().unwrap());
}

/// The rest of the fields and the list's selection (`update`, `toggleTarget`): with two rules the row pressed is the one edited, the
/// places to search are ticked and unticked in the order they were ticked, "Enabled" and the nested pattern are stored, and nothing
/// changes in a rule that was not selected.
#[test]
fn st_35_each_field_edits_the_selected_rule_only() {
    let (repo, data) = fixture("settings-links-fields");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "links");
    app.click_id("links-add-0").unwrap();
    app.click_id("links-add-1").unwrap();
    app.wait_for("both rules are listed", |n| !absent(n, "links-item-1"))
        .unwrap();
    // 1. The second rule (Jira) is the selected one: Message and Local branch are searched.
    assert!(says(&app.inspect().unwrap().0, "link-name", "Jira issue"));
    app.click_id("link-search-remoteBranch").unwrap();
    app.click_id("link-search-message").unwrap();
    app.click_id("link-enabled").unwrap();
    replace(&mut app, "link-nested", "\\d+");
    replace(&mut app, "link-category", "Tracker");
    // 2. The first rule is untouched and shows its own fields when pressed.
    app.click_id("links-item-0").unwrap();
    app.wait_for("the first rule's fields", |n| {
        says(n, "link-name", "GitHub issue")
    })
    .unwrap();
    assert!(says(&app.inspect().unwrap().0, "link-category", "GitHub"));
    // 3. Entering the page again starts on the first rule, whichever was being edited when it was left.
    app.click_id("links-item-1").unwrap();
    app.wait_for("the second rule's fields", |n| says(n, "link-name", "Jira issue"))
        .unwrap();
    go_to(&mut app, "general");
    go_to(&mut app, "links");
    app.wait_for("the page starts on the first rule", |n| {
        says(n, "link-name", "GitHub issue")
    })
    .unwrap();
    press_ok(&mut app);
    let deadline = Instant::now() + Duration::from_secs(15);
    let rules = loop {
        let rules = stored_links(&data);
        if rules.len() == 2 {
            break rules;
        }
        assert!(Instant::now() < deadline, "the rules were never stored");
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(rules[0]["name"], json!("GitHub issue"));
    assert_eq!(rules[0]["searchIn"], json!(["message"]));
    assert_eq!(rules[0]["enabled"], json!(true));
    assert_eq!(rules[0]["category"], json!("GitHub"));
    assert_eq!(rules[1]["name"], json!("Jira issue"));
    assert_eq!(rules[1]["searchIn"], json!(["localBranch", "remoteBranch"]));
    assert_eq!(rules[1]["enabled"], json!(false));
    assert_eq!(rules[1]["nestedPattern"], json!("\\d+"));
    assert_eq!(rules[1]["category"], json!("Tracker"));
    assert!(app.quit().unwrap());
}

/// Cancel throws the rules away: a rule added and edited and then cancelled is not stored. Remove selects nothing: with two rules, the
/// first removed, the other is still listed but its fields are off until it is pressed.
#[test]
fn st_36_cancel_keeps_a_new_rule_out_of_the_file() {
    let (repo, data) = fixture("settings-links-cancel");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "links");
    app.click_id("links-add-1").unwrap();
    app.wait_for("the rule is listed", |n| !absent(n, "links-item-0"))
        .unwrap();
    assert!(
        enabled(&app.inspect().unwrap().0, "settings-apply"),
        "an added rule is an edit"
    );
    // Two rules, the first selected and removed: the second is listed (as the first now) and nothing is selected.
    app.click_id("links-add-0").unwrap();
    app.wait_for("both rules are listed", |n| !absent(n, "links-item-1"))
        .unwrap();
    app.click_id("links-item-0").unwrap();
    app.click_id("links-remove").unwrap();
    app.wait_for("one rule is left", |n| {
        !absent(n, "links-item-0") && absent(n, "links-item-1")
    })
    .unwrap();
    let nodes = app.inspect().unwrap().0;
    assert!(says(&nodes, "links-item-0", "GitHub issue GitHub"));
    assert!(!enabled(&nodes, "link-name"), "nothing is selected after Remove");
    assert!(!enabled(&nodes, "links-remove"));
    app.click_id("settings-cancel").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "settings-dialog"))
        .unwrap();
    assert!(stored_links(&data).is_empty());
    open_settings(&mut app);
    go_to(&mut app, "links");
    assert!(absent(&app.inspect().unwrap().0, "links-item-0"));
    assert!(app.quit().unwrap());
}

/// The Revision links page against the original's markup in headless Chromium (empty and with a rule): the description at the page's
/// top left, the list 122.16 under the page's top and 220 wide, a row 30 high; the buttons in two rows at the left column's bottom (the
/// first at y 505, the second 38 lower); on the right the boxes 362 wide at x 594 and the checks at 466.
#[test]
fn st_37_the_revision_links_page_sits_where_chromium_puts_it() {
    let (repo, data) = fixture("settings-links-layout");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    let search = node(&mut app, "settings-search");
    let corner = (search.rect[0] as f32 - 8.0, search.rect[1] as f32 - 10.0);
    go_to(&mut app, "links");
    // 1. The empty page: the list and the buttons.
    let list = body_rect(&mut app, "links-list", corner);
    assert_rect("list", list, [236.0, 122.16, 220.0, 369.84], 1.5);
    let add_github = body_rect(&mut app, "links-add-0", corner);
    assert_rect("Add GitHub issue", add_github, [236.0, 505.0, 0.0, 32.0], 0.8);
    let add_jira = body_rect(&mut app, "links-add-1", corner);
    assert_rect("Add Jira issue", add_jira, [236.0, 543.0, 0.0, 32.0], 0.8);
    let remove = body_rect(&mut app, "links-remove", corner);
    // Where Remove starts across depends on the width of "Add Jira issue" (checked next); its row and height are Chromium's.
    assert!(
        near(remove[1], 543.0, 0.8) && near(remove[3], 32.0, 0.6),
        "{remove:?}"
    );
    assert!(
        near(remove[0], add_jira[0] + add_jira[2] + 6.0, 0.6),
        "Remove follows Add Jira issue 6 px later: {remove:?} {add_jira:?}"
    );
    // 2. The right column, with its boxes.
    for (id, y) in [
        ("link-name", 62.59),
        ("link-category", 102.59),
        ("link-pattern", 214.69),
        ("link-nested", 254.69),
        ("link-url", 294.69),
    ] {
        let rect = body_rect(&mut app, id, corner);
        assert_rect(id, rect, [594.0, y, 362.0, 24.0], 0.8);
    }
    let enabled_box = body_rect(&mut app, "link-enabled", corner);
    assert_rect("Enabled", enabled_box, [466.0, 140.86, 0.0, 15.0], 0.8);
    let message = body_rect(&mut app, "link-search-message", corner);
    assert!(near(message[1], 181.41, 0.8), "{message:?}");
    let local = body_rect(&mut app, "link-search-localBranch", corner);
    let remote = body_rect(&mut app, "link-search-remoteBranch", corner);
    assert!(
        near(local[0], message[0] + message[2] + 8.0, 0.8),
        "{message:?} {local:?}"
    );
    assert!(
        near(remote[0], local[0] + local[2] + 8.0, 0.8),
        "{local:?} {remote:?}"
    );
    // 3. With a rule: a row is 30 high inside the list's border, with its name 10 px in.
    app.click_id("links-add-0").unwrap();
    app.wait_for("the rule is listed", |n| !absent(n, "links-item-0"))
        .unwrap();
    let item = body_rect(&mut app, "links-item-0", corner);
    assert_rect("item", item, [237.0, 123.16, 218.0, 30.0], 0.8);
    assert!(app.quit().unwrap());
}

// ---- The Hotkeys page (card P7-09, slice a) ------------------------------------------------------------------------------------------
//
// Ported from `settings-pages.test.ts` "Hotkeys page" (the two cases that run in the native layout; the third one, "a rebound key shows in
// the menu strip", is classic-only there). The keymap is the macOS one, as the original runs these cases on a Mac: Refresh has two keys
// (⌘R and F5), Pull is ⌥⌘↓. A chord is pressed with the real key events of the window; what is stored is read from `hotkeys.json`.

/// The overrides the app has stored in `hotkeys.json`: the array inside `gitext.hotkeys`, or none before the first write.
fn stored_hotkeys(data: &Path) -> Vec<Value> {
    let Ok(text) = std::fs::read_to_string(data.join("config").join("GitExt").join("hotkeys.json")) else {
        return vec![];
    };
    let outer: Value = serde_json::from_str(&text).unwrap();
    match outer.get("gitext.hotkeys").and_then(Value::as_str) {
        Some(inner) => serde_json::from_str(inner).unwrap(),
        None => vec![],
    }
}

/// Waits until what is stored satisfies `predicate` and returns it.
fn wait_hotkeys(data: &Path, what: &str, predicate: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let now = stored_hotkeys(data);
        if predicate(&now) {
            return now;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {what}; stored: {now:?}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The rows of the grid: each row's node id and what it says ("Refresh F5"), in the order they are drawn.
fn hotkey_rows(nodes: &[Node]) -> Vec<(String, String)> {
    let mut rows: Vec<(usize, String, String)> = nodes
        .iter()
        .filter_map(|n| {
            let index: usize = n.id.strip_prefix("hotkey-row-")?.parse().ok()?;
            Some((index, n.id.clone(), n.label.clone().unwrap_or_default()))
        })
        .collect();
    rows.sort();
    rows.into_iter().map(|(_, id, label)| (id, label)).collect()
}

/// The labels of the grid's rows.
fn hotkey_labels(nodes: &[Node]) -> Vec<String> {
    hotkey_rows(nodes).into_iter().map(|(_, label)| label).collect()
}

/// Whether the grid has a row that says exactly `label`.
fn has_row(nodes: &[Node], label: &str) -> bool {
    hotkey_labels(nodes).iter().any(|l| l == label)
}

/// Scrolls the control `id` into view (the 27 rows of Browse make the page scroll) and presses it.
fn press_revealed(app: &mut App, id: &str) {
    reveal(app, id);
    app.click_id(id).unwrap();
}

/// Presses the row that says `label` and waits until the box under the grid is on (a command is chosen).
fn pick_row(app: &mut App, label: &str) {
    let (nodes, _, _) = app.inspect().unwrap();
    let id = hotkey_rows(&nodes)
        .into_iter()
        .find(|(_, l)| l == label)
        .unwrap_or_else(|| panic!("no row {label}: {:?}", hotkey_labels(&nodes)))
        .0;
    press_revealed(app, &id);
    app.wait_for("the box is on", |n| enabled(n, "hotkey-recorder"))
        .unwrap();
}

/// How this platform writes a key: `mac` on a Mac, `other` elsewhere (`keymap.ts` `formatBinding`).
fn shown(mac: &'static str, other: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        mac
    } else {
        other
    }
}

/// Presses a key with ⌘ held, Ctrl off a Mac (and Shift and Alt when asked) while the recording box has the keyboard.
fn press_chord(app: &mut App, key: &str, shift: bool, alt: bool) {
    app.call(
        "ui.key",
        json!({ "key": key, "cmd": true, "shift": shift, "alt": alt }),
    )
    .unwrap();
    app.wait_idle().unwrap();
}

/// Presses a key with no modifier.
fn press_plain(app: &mut App, key: &str) {
    app.key(key, false, false, false).unwrap();
}

/// Presses the box and waits until it has the keyboard.
fn focus_recorder(app: &mut App) {
    press_revealed(app, "hotkey-recorder");
    app.wait_for("the box has the keyboard", |n| {
        n.iter().any(|x| x.id == "hotkey-recorder" && x.focused)
    })
    .unwrap();
}

/// What the message under the box says ("" when it says nothing).
fn hotkey_message(nodes: &[Node]) -> String {
    nodes
        .iter()
        .find(|n| n.id == "hotkey-error")
        .and_then(|n| n.label.clone())
        .unwrap_or_default()
}

/// "lists the scopes, shows each command's key, records a new key, applies it and resets all to defaults": the scopes and commands are
/// listed with their keys, the box is off until a command is chosen, a recorded chord is applied to the chosen command (the file is the
/// witness), Reset brings the defaults back, and Clear leaves the command without a key.
#[test]
fn st_38_a_chord_is_recorded_applied_cleared_and_reset() {
    let (repo, data) = fixture("settings-hotkeys");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "hotkeys");
    // 1. The four scopes, and the commands of the first with their keys; nothing is chosen, so the box is off.
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(!absent(&nodes, "hotkeys-page"));
    for scope in ["Browse", "RevisionGrid", "Commit", "FileViewer"] {
        assert!(
            says(&nodes, &format!("hotkey-scope-{scope}"), scope),
            "no scope {scope}"
        );
    }
    assert!(
        has_row(&nodes, shown("Pull ⌥⌘↓", "Pull Ctrl+Down")),
        "{:?}",
        hotkey_labels(&nodes)
    );
    assert!(!enabled(&nodes, "hotkey-recorder"));
    assert!(!enabled(&nodes, "hotkey-clear"));
    assert!(!enabled(&nodes, "hotkey-apply"));
    assert!(says(&nodes, "hotkey-recorder", "None"));
    // 2. Refresh has two keys on a Mac, each in a row of its own; elsewhere F5 alone.
    let mac = cfg!(target_os = "macos");
    assert!(has_row(&nodes, "Refresh ⌘R") == mac && has_row(&nodes, "Refresh F5"));
    // 3. Choose Refresh, record ⌥⇧⌘J: the box shows it and Apply is on; nothing is stored yet.
    pick_row(&mut app, "Refresh F5");
    focus_recorder(&mut app);
    press_chord(&mut app, "J", true, true);
    app.wait_for("the box shows the chord", |n| {
        says(n, "hotkey-recorder", shown("⌥⇧⌘J", "Ctrl+Alt+Shift+J"))
    })
    .unwrap();
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(enabled(&nodes, "hotkey-apply"));
    assert_eq!(hotkey_message(&nodes), "");
    assert!(stored_hotkeys(&data).is_empty(), "nothing before Apply");
    // 4. Apply stores it for Refresh (the new binding replaces both of its default keys) and empties the box.
    press_revealed(&mut app, "hotkey-apply");
    app.wait_for("the grid shows the new key", |n| {
        has_row(n, shown("Refresh ⌥⇧⌘J", "Refresh Ctrl+Alt+Shift+J"))
    })
    .unwrap();
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(!has_row(&nodes, "Refresh F5") && !has_row(&nodes, "Refresh ⌘R"));
    assert!(says(&nodes, "hotkey-recorder", "None"), "the box is emptied");
    let overrides = wait_hotkeys(&data, "the override", |o| o.len() == 1);
    assert_eq!(
        overrides[0],
        json!({"scope":"Browse","command":"refresh","binding":{"key":"J","mod":true,"shift":true,"alt":true}})
    );
    // 5. Reset all brings the defaults back and the file holds no override.
    press_revealed(&mut app, "hotkeys-reset");
    app.wait_for("the defaults are back", |n| {
        has_row(n, "Refresh F5") && has_row(n, "Refresh ⌘R") == mac
    })
    .unwrap();
    wait_hotkeys(&data, "no override", |o| o.is_empty());
    // 6. Clear leaves Refresh without a key (one row that says None) and stores a binding without a key; Reset brings it back.
    pick_row(&mut app, "Refresh F5");
    press_revealed(&mut app, "hotkey-clear");
    app.wait_for("Refresh has no key", |n| has_row(n, "Refresh None"))
        .unwrap();
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(!has_row(&nodes, "Refresh F5") && !has_row(&nodes, "Refresh ⌘R"));
    let overrides = wait_hotkeys(&data, "the cleared binding", |o| o.len() == 1);
    assert_eq!(
        overrides[0],
        json!({"scope":"Browse","command":"refresh","binding":{"key":""}})
    );
    press_revealed(&mut app, "hotkeys-reset");
    app.wait_for("the defaults are back", |n| has_row(n, "Refresh F5"))
        .unwrap();
    wait_hotkeys(&data, "no override", |o| o.is_empty());
    assert!(app.quit().unwrap());
}

/// "a key already used in the scope is flagged as a conflict and cannot be applied": Pull's key on Refresh names Pull and leaves Apply off
/// (nothing is stored); a key macOS keeps for itself says so; a free key clears the message and turns Apply on.
#[test]
fn st_39_a_chord_another_command_uses_or_macos_keeps_cannot_be_applied() {
    let (repo, data) = fixture("settings-hotkeys-conflict");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "hotkeys");
    pick_row(&mut app, "Refresh F5");
    focus_recorder(&mut app);
    // 1. ⌥⌘↓ is Pull's (Ctrl+↓ off a Mac).
    let alt = cfg!(target_os = "macos");
    app.call("ui.key", json!({ "key": "ArrowDown", "cmd": true, "alt": alt }))
        .unwrap();
    app.wait_idle().unwrap();
    app.wait_for("the conflict is named", |n| {
        hotkey_message(n) == "Already used by Pull."
    })
    .unwrap();
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(says(&nodes, "hotkey-recorder", shown("⌥⌘↓", "Ctrl+Down")));
    assert!(!enabled(&nodes, "hotkey-apply"), "a conflict cannot be applied");
    // 2. ⌘C is text editing on a Mac: not a conflict, but kept by macOS. No other system keeps a key.
    press_chord(&mut app, "C", false, false);
    let (message, can_apply) = if cfg!(target_os = "macos") {
        (
            "macOS uses this shortcut for text editing or the system; pick another one.",
            false,
        )
    } else {
        ("", true)
    };
    app.wait_for("the answer to ⌘C", |n| {
        hotkey_message(n) == message && enabled(n, "hotkey-apply") == can_apply
    })
    .unwrap();
    // 3. A free chord clears the message and turns Apply on.
    press_chord(&mut app, "J", true, true);
    app.wait_for("the message is gone", |n| {
        hotkey_message(n).is_empty() && enabled(n, "hotkey-apply")
    })
    .unwrap();
    // 4. Nothing was stored along the way.
    assert!(stored_hotkeys(&data).is_empty());
    assert!(app.quit().unwrap());
}

/// "findConflict": a chord clashes inside its scope, and across Browse and RevisionGrid (the grid lies over the browse window); the other
/// scopes are their own. Choosing another scope clears the chosen command, and choosing a command empties the box.
#[test]
fn st_40_scopes_clash_across_browse_and_the_grid_only_and_choosing_resets_the_box() {
    let (repo, data) = fixture("settings-hotkeys-scopes");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "hotkeys");
    // 1. The grid scope lists its three commands.
    press_revealed(&mut app, "hotkey-scope-RevisionGrid");
    app.wait_for("the grid scope is shown", |n| {
        has_row(n, shown("Cherry Pick ⇧⌘C", "Cherry Pick Ctrl+Shift+C"))
    })
    .unwrap();
    let (nodes, _, _) = app.inspect().unwrap();
    assert_eq!(
        hotkey_labels(&nodes),
        vec![
            shown("Cherry Pick ⇧⌘C", "Cherry Pick Ctrl+Shift+C"),
            shown("Revert Commit ⇧⌘R", "Revert Commit Ctrl+Shift+R"),
            shown("Checkout Revision ⇧⌘K", "Checkout Revision Ctrl+Shift+K")
        ]
    );
    assert!(!enabled(&nodes, "hotkey-recorder"), "the choice was cleared");
    // 2. Fetch's key (a Browse key) on a grid command clashes.
    pick_row(&mut app, shown("Cherry Pick ⇧⌘C", "Cherry Pick Ctrl+Shift+C"));
    focus_recorder(&mut app);
    press_chord(&mut app, "F", true, false);
    app.wait_for("Fetch is named", |n| {
        hotkey_message(n) == "Already used by Fetch."
    })
    .unwrap();
    // 3. Choosing another command empties the box and the message.
    pick_row(&mut app, shown("Revert Commit ⇧⌘R", "Revert Commit Ctrl+Shift+R"));
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(says(&nodes, "hotkey-recorder", "None"));
    assert_eq!(hotkey_message(&nodes), "");
    // 4. A grid key on a Browse command clashes the other way round.
    press_revealed(&mut app, "hotkey-scope-Browse");
    app.wait_for("Browse is shown", |n| {
        has_row(n, shown("Fetch ⇧⌘F", "Fetch Ctrl+Shift+F"))
    })
    .unwrap();
    pick_row(&mut app, shown("Fetch ⇧⌘F", "Fetch Ctrl+Shift+F"));
    focus_recorder(&mut app);
    press_chord(&mut app, "C", true, false);
    app.wait_for("Cherry Pick is named", |n| {
        hotkey_message(n) == "Already used by Cherry Pick."
    })
    .unwrap();
    // 5. The Commit scope is its own: Fetch's key is free there.
    press_revealed(&mut app, "hotkey-scope-Commit");
    app.wait_for("Commit is shown", |n| {
        has_row(n, shown("Commit Current ⌘⏎", "Commit Current Ctrl+Enter"))
    })
    .unwrap();
    pick_row(&mut app, shown("Commit Current ⌘⏎", "Commit Current Ctrl+Enter"));
    focus_recorder(&mut app);
    press_chord(&mut app, "F", true, false);
    app.wait_for("the chord is shown", |n| {
        says(n, "hotkey-recorder", shown("⇧⌘F", "Ctrl+Shift+F"))
    })
    .unwrap();
    let (nodes, _, _) = app.inspect().unwrap();
    assert_eq!(hotkey_message(&nodes), "", "no clash in another scope");
    assert!(enabled(&nodes, "hotkey-apply"));
    // 6. Leaving the page and coming back starts it afresh: the Browse scope, nothing chosen, an empty box.
    go_to(&mut app, "general");
    go_to(&mut app, "hotkeys");
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(
        has_row(&nodes, shown("Fetch ⇧⌘F", "Fetch Ctrl+Shift+F")),
        "Browse is shown again"
    );
    assert!(!enabled(&nodes, "hotkey-recorder"), "nothing is chosen");
    assert!(says(&nodes, "hotkey-recorder", "None"));
    assert!(app.quit().unwrap());
}

/// "Apply ... persists": a stored override is listed after the dialog is closed and opened again, and after the app is started again on the
/// same folder.
#[test]
fn st_41_an_applied_key_stays_after_reopening_and_after_a_restart() {
    let (repo, data) = fixture("settings-hotkeys-persist");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "hotkeys");
    pick_row(&mut app, shown("Pull ⌥⌘↓", "Pull Ctrl+Down"));
    focus_recorder(&mut app);
    press_chord(&mut app, "J", true, true);
    app.wait_for("the chord is shown", |n| {
        says(n, "hotkey-recorder", shown("⌥⇧⌘J", "Ctrl+Alt+Shift+J"))
    })
    .unwrap();
    press_revealed(&mut app, "hotkey-apply");
    app.wait_for("Pull has the new key", |n| {
        has_row(n, shown("Pull ⌥⇧⌘J", "Pull Ctrl+Alt+Shift+J"))
    })
    .unwrap();
    wait_hotkeys(&data, "the override", |o| o.len() == 1);
    // 1. Close the dialog and open it again: the page starts on Browse and lists the new key.
    app.click_id("settings-cancel").unwrap();
    app.wait_for("closed", |n| absent(n, "settings-dialog")).unwrap();
    open_settings(&mut app);
    go_to(&mut app, "hotkeys");
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(
        has_row(&nodes, shown("Pull ⌥⇧⌘J", "Pull Ctrl+Alt+Shift+J")),
        "{:?}",
        hotkey_labels(&nodes)
    );
    assert!(says(&nodes, "hotkey-recorder", "None"), "the page starts afresh");
    assert!(!enabled(&nodes, "hotkey-recorder"), "no command is chosen");
    assert!(app.quit().unwrap());
    // 2. A new run of the app reads it from the file.
    let mut again = launch(&repo, &data);
    open_settings(&mut again);
    go_to(&mut again, "hotkeys");
    let (nodes, _, _) = again.inspect().unwrap();
    assert!(
        has_row(&nodes, shown("Pull ⌥⇧⌘J", "Pull Ctrl+Alt+Shift+J")),
        "{:?}",
        hotkey_labels(&nodes)
    );
    assert!(!has_row(&nodes, shown("Pull ⌥⌘↓", "Pull Ctrl+Down")));
    assert!(again.quit().unwrap());
}

/// The recording box takes every key, as the original's keydown handler does (`event.preventDefault()`, which the dialog's Escape handler
/// respects): Escape and Enter are chords to record, they neither close the dialog nor save it.
#[test]
fn st_42_escape_and_enter_are_recorded_in_the_box_and_do_not_close_or_save_the_dialog() {
    let (repo, data) = fixture("settings-hotkeys-keys");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    go_to(&mut app, "hotkeys");
    pick_row(&mut app, "Refresh F5");
    focus_recorder(&mut app);
    press_plain(&mut app, "Escape");
    app.wait_for("Escape is recorded", |n| {
        says(n, "hotkey-recorder", shown("⎋", "Escape"))
    })
    .unwrap();
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(
        !absent(&nodes, "settings-dialog"),
        "Escape did not close the dialog"
    );
    press_plain(&mut app, "Enter");
    app.wait_for("Enter is recorded", |n| {
        says(n, "hotkey-recorder", shown("⏎", "Enter"))
    })
    .unwrap();
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(!absent(&nodes, "settings-dialog"), "Enter did not save and close");
    // Outside the box the keys are the dialog's again: Escape closes it.
    press_revealed(&mut app, "hotkeys-reset");
    app.wait_idle().unwrap();
    press_plain(&mut app, "Escape");
    app.wait_for("the dialog closed", |n| absent(n, "settings-dialog"))
        .unwrap();
    assert!(app.quit().unwrap());
}

/// Where the original's markup puts the page, measured in headless Chromium under the mac skin (`.hotkeys-page`, `.two-pane`, `.push-grid`,
/// `.kbd`, `.inline-row`, `.field-error`): the three-row grid scope that does not scroll, and the 27-row Browse scope that does. Widths
/// that depend on the font (the key column, the buttons) are compared through what must hold between them.
#[test]
fn st_43_the_hotkeys_page_sits_where_chromium_puts_it() {
    let (repo, data) = fixture("settings-hotkeys-layout");
    let mut app = launch(&repo, &data);
    open_settings(&mut app);
    let search = node(&mut app, "settings-search");
    let corner = (search.rect[0] as f32 - 8.0, search.rect[1] as f32 - 10.0);
    go_to(&mut app, "hotkeys");
    // 1. The grid scope: no scroll bar, so the page is 736 wide and the grid 410.
    press_revealed(&mut app, "hotkey-scope-RevisionGrid");
    app.wait_for("the grid scope", |n| {
        has_row(n, shown("Cherry Pick ⇧⌘C", "Cherry Pick Ctrl+Shift+C"))
    })
    .unwrap();
    app.wait_idle().unwrap();
    assert_rect(
        "scopes",
        body_rect(&mut app, "hotkey-scopes", corner),
        [236.0, 59.59, 300.0, 483.41],
        1.0,
    );
    assert_rect(
        "reset",
        body_rect(&mut app, "hotkeys-reset", corner),
        [236.0, 547.0, 300.0, 32.0],
        0.8,
    );
    assert_rect(
        "grid",
        body_rect(&mut app, "hotkey-commands", corner),
        [546.0, 59.59, 410.0, 102.47],
        1.0,
    );
    for (index, y) in [83.94_f32, 109.81, 135.69].into_iter().enumerate() {
        let row = body_rect(&mut app, &format!("hotkey-row-{index}"), corner);
        assert_rect(&format!("row {index}"), row, [546.5, y, 409.0, 25.88], 0.8);
    }
    pick_row(&mut app, shown("Cherry Pick ⇧⌘C", "Cherry Pick Ctrl+Shift+C"));
    let recorder = body_rect(&mut app, "hotkey-recorder", corner);
    assert_rect("recorder", recorder, [recorder[0], 189.06, 160.0, 24.0], 0.8);
    let apply = body_rect(&mut app, "hotkey-apply", corner);
    let clear = body_rect(&mut app, "hotkey-clear", corner);
    assert_rect("apply", apply, [apply[0], 185.06, 0.0, 32.0], 0.8);
    assert_rect("clear", clear, [clear[0], 185.06, 0.0, 32.0], 0.8);
    assert!(
        near(apply[0], recorder[0] + recorder[2] + 8.0, 0.8)
            && near(clear[0], apply[0] + apply[2] + 8.0, 0.8),
        "8 px between the box and the buttons: {recorder:?} {apply:?} {clear:?}"
    );
    assert!(
        near(recorder[0], 546.0 + 42.7 + 8.0, 6.0),
        "the box follows the word 'Hotkey' 8 px later: {recorder:?}"
    );
    let error = body_rect(&mut app, "hotkey-error", corner);
    assert_rect("message", error, [546.0, 234.06, 410.0, 0.0], 0.8);
    // 2. The Browse scope: 27 rows, so the page scrolls and gives 12 px of its width to the bar; the grid is 398 wide and 723.47 high.
    press_revealed(&mut app, "hotkey-scope-Browse");
    app.wait_for("Browse is shown", |n| {
        has_row(n, shown("Fetch ⇧⌘F", "Fetch Ctrl+Shift+F"))
    })
    .unwrap();
    app.wait_idle().unwrap();
    // The Windows/Linux keymap has 15 rows there (12 x 25.875 px less), which fit: no bar takes the 12 px.
    let (width, less, last_row) = if cfg!(target_os = "macos") {
        (398.0, 0.0, "hotkey-row-26")
    } else {
        (410.0, 12.0 * 25.875, "hotkey-row-14")
    };
    assert_rect(
        "grid",
        body_rect(&mut app, "hotkey-commands", corner),
        [546.0, 59.59, width, 723.47 - less],
        1.0,
    );
    let first = body_rect(&mut app, "hotkey-row-0", corner);
    assert_rect("first row", first, [546.5, 83.94, width - 1.0, 25.88], 0.8);
    let last = body_rect(&mut app, last_row, corner);
    assert_rect("last row", last, [546.5, 756.69 - less, width - 1.0, 25.88], 0.8);
    let recorder = body_rect(&mut app, "hotkey-recorder", corner);
    assert_rect(
        "recorder",
        recorder,
        [recorder[0], 810.06 - less, 160.0, 24.0],
        0.8,
    );
    assert!(app.quit().unwrap());
}
