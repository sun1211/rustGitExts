//! E2E suite `scripts` (card P7-10a): the Scripts page of the Settings dialog in the real window. A script is added, edited, run and
//! deleted through the page; what it holds is proven by `scripts.json` in the app's data folder and by the files a run makes, never by
//! what the window says about itself.
//!
//! Ported from `apps/desktop/e2e/settings-pages.test.ts` "offers every script event, adds a script, runs it with Run, and deletes it"
//! (`sc_01`) and `settings-dashboard.test.ts` "adds a script that survives reopening the dialog" (`sc_02`); the other cases come from the
//! page's source (`settings/custom-pages.tsx` `ScriptsPage`) and are marked so. Script buttons under the toolbar and scripts run on a
//! Before/After event are slices b and c of the card and have no case here (see `parity/STATUS.md` "P7-10a detail").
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

/// The events of the Event select, in the order of the original's `SCRIPT_EVENTS`.
const EVENTS: [&str; 13] = [
    "BeforeCommit",
    "AfterCommit",
    "BeforePull",
    "AfterPull",
    "BeforePush",
    "AfterPush",
    "BeforeCheckout",
    "AfterCheckout",
    "BeforeMerge",
    "AfterMerge",
    "BeforeFetch",
    "AfterFetch",
    "ShowInUserMenuBar",
];

/// A repository with one commit and a data folder of its own.
fn fixture(label: &str) -> (TempRepo, PathBuf) {
    let repo = TempRepo::in_folder(label).unwrap();
    repo.commit_file("a.txt", "one\n", "First").unwrap();
    (repo, temp_dir(label).unwrap())
}

/// Starts the app on `data`, opens `repo`, opens the Settings dialog and goes to the Scripts page.
fn launch_on_page(repo: &TempRepo, data: &Path) -> App {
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
    open_page(&mut app);
    app
}

/// Opens the Settings dialog from the toolbar's gear and selects the Scripts page.
fn open_page(app: &mut App) {
    app.click_id("toolbar-settings").unwrap();
    app.wait_for_id("settings-dialog").unwrap();
    app.click_id("settings-page-scripts").unwrap();
    app.wait_for_id("scripts-page").unwrap();
    app.wait_idle().unwrap();
}

/// The scripts the app has stored: the array inside `gitext.scripts` of `scripts.json`, or none before the first write.
fn stored(data: &Path) -> Vec<Value> {
    let file = data.join("config").join("GitExt").join("scripts.json");
    let Ok(text) = std::fs::read_to_string(file) else {
        return vec![];
    };
    let outer: Value = serde_json::from_str(&text).unwrap();
    match outer.get("gitext.scripts").and_then(Value::as_str) {
        Some(inner) => serde_json::from_str(inner).unwrap(),
        None => vec![],
    }
}

/// Waits (the write is made after the change is committed) until what is stored satisfies `predicate`, and returns it.
fn wait_stored(data: &Path, what: &str, predicate: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let now = stored(data);
        if predicate(&now) {
            return now;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {what}; scripts.json holds {now:?}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Whether no node has this id.
fn absent(nodes: &[Node], id: &str) -> bool {
    !nodes.iter().any(|n| n.id == id)
}

/// Whether the node `id` says exactly `text`.
fn says(nodes: &[Node], id: &str, text: &str) -> bool {
    nodes
        .iter()
        .any(|n| n.id == id && n.label.as_deref() == Some(text))
}

/// Whether the node `id` is on (a missing node is not).
fn enabled(nodes: &[Node], id: &str) -> bool {
    nodes.iter().any(|n| n.id == id && n.enabled)
}

/// Replaces what the box `id` holds with `text`.
fn retype(app: &mut App, id: &str, text: &str) {
    app.click_id(id).unwrap();
    app.key("A", true, false, false).unwrap();
    app.call("ui.text", json!({ "text": text })).unwrap();
    app.wait_settled().unwrap();
}

/// Presses Add and waits until the list holds `count` scripts.
fn add(app: &mut App, count: usize) {
    app.click_id("script-add").unwrap();
    app.wait_for(&format!("{count} scripts in the list"), |n| {
        has_item(n, count - 1) && !has_item(n, count)
    })
    .unwrap();
}

/// Whether the list has a row number `index`.
fn has_item(nodes: &[Node], index: usize) -> bool {
    nodes.iter().any(|n| n.id == format!("scripts-item-{index}"))
}

/// Presses Delete, answers the question with its OK ("Delete Script") and waits for the sheet to go.
fn delete_and_confirm(app: &mut App) {
    app.click_id("script-delete").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    app.click_id_with_label("dialog-ok", "Delete Script").unwrap();
    app.wait_for("the question is gone", |n| absent(n, "confirm-dialog"))
        .unwrap();
}

/// Closes the dialog with OK.
fn close_with_ok(app: &mut App) {
    app.click_id("settings-ok").unwrap();
    app.wait_for("the Settings dialog is gone", |n| absent(n, "settings-dialog"))
        .unwrap();
}

/// A temporary folder's file `ran.txt` in a folder of its own, where a script can write to: its path, quoted for the Arguments box.
fn marker(label: &str) -> PathBuf {
    temp_dir(label).unwrap().join("ran.txt")
}

/// `settings-pages.test.ts` "offers every script event, adds a script, runs it with Run, and deletes it": with no script the list says so
/// and Delete, Run and the boxes are off; Add makes the starter script; the Event select offers "(manual)" and the 13 events; a script
/// named "Touch marker" running `touch "<file>"` makes the file when Run is pressed; Delete asks first and removes it.
#[test]
fn sc_01_adds_a_script_runs_it_with_run_and_deletes_it() {
    let (repo, data) = fixture("sc01");
    let file = marker("sc01-marker");
    let mut app = launch_on_page(&repo, &data);
    // 1. Nothing yet: "No scripts." and everything that needs a script is off.
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(!has_item(&nodes, 0));
    assert!(enabled(&nodes, "script-add"));
    assert!(!enabled(&nodes, "script-delete") && !enabled(&nodes, "script-run"));
    for id in [
        "script-name",
        "script-command",
        "script-arguments",
        "script-event",
        "script-enabled",
    ] {
        assert!(!enabled(&nodes, id), "{id} should be off with no script");
    }
    // 2. Add makes the starter script, selects it and stores it.
    add(&mut app, 1);
    app.wait_for("the boxes show the starter script", |n| {
        says(n, "script-name", "New script") && says(n, "script-command", "echo")
    })
    .unwrap();
    let saved = wait_stored(&data, "the starter script", |s| s.len() == 1);
    assert_eq!(saved[0]["name"], "New script");
    assert_eq!(saved[0]["command"], "echo");
    assert_eq!(saved[0]["enabled"], true);
    assert_eq!(saved[0]["askConfirmation"], true);
    assert_eq!(saved[0]["runInBackground"], false);
    // 3. The Event select offers "(manual)" and every event, in the original's order.
    app.click_id("script-event").unwrap();
    app.wait_for_id("script-event-option").unwrap();
    let mut want = vec!["(manual)".to_owned()];
    want.extend(EVENTS.iter().map(|e| (*e).to_owned()));
    assert_eq!(app.labels_of_all("script-event-option").unwrap(), want);
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the list closed", |n| absent(n, "script-event-option"))
        .unwrap();
    // 4. Name, command and arguments, then Run: the command makes the file.
    retype(&mut app, "script-name", "Touch marker");
    retype(&mut app, "script-command", "touch");
    retype(&mut app, "script-arguments", &format!("\"{}\"", file.display()));
    wait_stored(&data, "the edited script", |s| {
        s.len() == 1 && s[0]["name"] == "Touch marker" && s[0]["command"] == "touch"
    });
    assert!(!file.exists(), "the file exists before Run");
    app.click_id("script-run").unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !file.exists() {
        assert!(Instant::now() < deadline, "Run did not make {}", file.display());
        std::thread::sleep(Duration::from_millis(100));
    }
    // 5. Delete asks first, then removes the script from the list and from the file.
    delete_and_confirm(&mut app);
    app.wait_for("the list is empty", |n| !has_item(n, 0)).unwrap();
    wait_stored(&data, "the script removed", <[Value]>::is_empty);
    assert!(app.quit().unwrap());
}

/// `settings-dashboard.test.ts` "adds a script that survives reopening the dialog": a script added with its name, command and arguments
/// stays after OK and a reopened dialog lists it; it can be selected and deleted again.
#[test]
fn sc_02_a_script_survives_reopening_the_dialog() {
    let (repo, data) = fixture("sc02");
    let mut app = launch_on_page(&repo, &data);
    add(&mut app, 1);
    retype(&mut app, "script-name", "Say hello");
    retype(&mut app, "script-command", "echo");
    retype(&mut app, "script-arguments", "hello {sHash}");
    close_with_ok(&mut app);
    let saved = wait_stored(&data, "the script", |s| {
        s.len() == 1 && s[0]["arguments"] == "hello {sHash}"
    });
    assert_eq!(saved[0]["name"], "Say hello");
    // 1. The reopened dialog lists it; pressing its row selects it and loads its boxes.
    open_page(&mut app);
    assert!(says(&app.inspect().unwrap().0, "scripts-item-0", "Say hello"));
    app.click_id("scripts-item-0").unwrap();
    app.wait_for("its boxes", |n| {
        says(n, "script-name", "Say hello") && says(n, "script-arguments", "hello {sHash}")
    })
    .unwrap();
    // 2. Delete it and leave.
    delete_and_confirm(&mut app);
    close_with_ok(&mut app);
    wait_stored(&data, "the script removed", <[Value]>::is_empty);
    assert!(app.quit().unwrap());
}

/// From the page's source (`desktopServices.addScript` / `updateScript`, no draft): the page saves at once, so Cancel does not take a
/// script back.
#[test]
fn sc_03_cancel_does_not_take_a_script_back() {
    let (repo, data) = fixture("sc03");
    let mut app = launch_on_page(&repo, &data);
    add(&mut app, 1);
    retype(&mut app, "script-name", "Kept");
    wait_stored(&data, "the script", |s| s.len() == 1 && s[0]["name"] == "Kept");
    app.click_id("settings-cancel").unwrap();
    app.wait_for("the dialog is gone", |n| absent(n, "settings-dialog"))
        .unwrap();
    open_page(&mut app);
    assert!(says(&app.inspect().unwrap().0, "scripts-item-0", "Kept"));
    assert!(app.quit().unwrap());
}

/// `eventPatch`: choosing an event stores its name and the list row shows it; "(manual)" takes it away again.
#[test]
fn sc_04_the_event_select_stores_the_event_and_manual_clears_it() {
    let (repo, data) = fixture("sc04");
    let mut app = launch_on_page(&repo, &data);
    add(&mut app, 1);
    // 1. An event: stored by name, shown after the script's name in the list and in the select.
    app.click_id("script-event").unwrap();
    app.click_id_with_label("script-event-option", "BeforeCommit")
        .unwrap();
    let saved = wait_stored(&data, "the event", |s| {
        s.len() == 1 && s[0]["event"] == "BeforeCommit"
    });
    assert_eq!(saved[0]["name"], "New script");
    app.wait_for("the row and the select say it", |n| {
        says(n, "scripts-item-0", "New script BeforeCommit") && says(n, "script-event", "BeforeCommit")
    })
    .unwrap();
    // 2. The list shows the current one checked; picking another replaces it.
    app.click_id("script-event").unwrap();
    app.click_id_with_label("script-event-option", "ShowInUserMenuBar")
        .unwrap();
    wait_stored(&data, "the other event", |s| s[0]["event"] == "ShowInUserMenuBar");
    // 3. "(manual)": no event any more.
    app.click_id("script-event").unwrap();
    app.click_id_with_label("script-event-option", "(manual)")
        .unwrap();
    let saved = wait_stored(&data, "no event", |s| {
        s[0].get("event").is_none_or(Value::is_null)
    });
    assert_eq!(saved[0]["name"], "New script");
    app.wait_for("the row and the select say manual", |n| {
        says(n, "scripts-item-0", "New script") && says(n, "script-event", "(manual)")
    })
    .unwrap();
    assert!(app.quit().unwrap());
}

/// The three check boxes store their state: Enabled and Ask for confirmation start on, Run in background starts off.
#[test]
fn sc_05_the_check_boxes_store_their_state() {
    let (repo, data) = fixture("sc05");
    let mut app = launch_on_page(&repo, &data);
    add(&mut app, 1);
    wait_stored(&data, "the script", |s| s.len() == 1);
    for (id, key, now) in [
        ("script-enabled", "enabled", true),
        ("script-confirm", "askConfirmation", true),
        ("script-background", "runInBackground", false),
    ] {
        // 1. Pressed once: the other way round; pressed again: back.
        app.click_id(id).unwrap();
        wait_stored(&data, key, |s| s[0][key] == json!(!now));
        app.click_id(id).unwrap();
        wait_stored(&data, key, |s| s[0][key] == json!(now));
    }
    assert!(app.quit().unwrap());
}

/// `ScriptDefinition` needs a name and a command (the core refuses an empty one): an emptied Name box says so under the form and the
/// stored script keeps its name; typing a name again clears the words and stores it.
#[test]
fn sc_06_a_script_needs_a_name_and_a_command() {
    let (repo, data) = fixture("sc06");
    let mut app = launch_on_page(&repo, &data);
    add(&mut app, 1);
    wait_stored(&data, "the script", |s| s.len() == 1);
    // 1. The Name box emptied: the words appear and nothing is stored.
    app.click_id("script-name").unwrap();
    app.key("A", true, false, false).unwrap();
    app.key("Backspace", false, false, false).unwrap();
    app.wait_for("the message", |n| {
        says(n, "script-error", "A script needs a name and a command")
    })
    .unwrap();
    assert_eq!(stored(&data)[0]["name"], "New script");
    // 2. A name typed: the words go and the name is stored.
    app.call("ui.text", json!({ "text": "Renamed" })).unwrap();
    app.wait_settled().unwrap();
    wait_stored(&data, "the new name", |s| s[0]["name"] == "Renamed");
    app.wait_for("no message", |n| absent(n, "script-error")).unwrap();
    // 3. The Command box the same way.
    app.click_id("script-command").unwrap();
    app.key("A", true, false, false).unwrap();
    app.key("Backspace", false, false, false).unwrap();
    app.wait_for("the message again", |n| {
        says(n, "script-error", "A script needs a name and a command")
    })
    .unwrap();
    assert_eq!(stored(&data)[0]["command"], "echo");
    // 4. Leaving the emptied box shows what is stored again, and coming back to it does not bring the refused text back.
    app.click_id("script-name").unwrap();
    app.wait_for("the stored command again", |n| says(n, "script-command", "echo"))
        .unwrap();
    app.click_id("script-command").unwrap();
    app.wait_idle().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(
        says(&nodes, "script-command", "echo"),
        "the refused text came back"
    );
    assert!(app.quit().unwrap());
}

/// Delete asks first: Cancel keeps the script, in the list and in the file.
#[test]
fn sc_07_cancelling_the_question_keeps_the_script() {
    let (repo, data) = fixture("sc07");
    let mut app = launch_on_page(&repo, &data);
    add(&mut app, 1);
    wait_stored(&data, "the script", |s| s.len() == 1);
    app.click_id("script-delete").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    // 1. The question names the script and says what happens.
    assert_eq!(
        app.labels_of_all("confirm-question").unwrap(),
        ["Delete script \"New script\"?".to_owned()]
    );
    assert_eq!(
        app.labels_of_all("confirm-message").unwrap(),
        ["The script is removed from your list of scripts. This cannot be undone.".to_owned()]
    );
    // 2. Cancel: the question goes, the script stays.
    app.click_id("dialog-cancel").unwrap();
    app.wait_for("the question is gone", |n| absent(n, "confirm-dialog"))
        .unwrap();
    assert!(has_item(&app.inspect().unwrap().0, 0));
    assert_eq!(stored(&data).len(), 1);
    assert!(app.quit().unwrap());
}

/// What Run gives a script: the open folder as its working directory and as the `{WorkingDir}` token (`runScript` passes
/// `session.workingDir`). A relative file lands in the repository, and the token names the same folder.
#[test]
fn sc_08_run_runs_the_script_in_the_open_folder() {
    let (repo, data) = fixture("sc08");
    let mut app = launch_on_page(&repo, &data);
    add(&mut app, 1);
    retype(&mut app, "script-command", "touch");
    retype(
        &mut app,
        "script-arguments",
        "here.txt \"{WorkingDir}/token.txt\"",
    );
    wait_stored(&data, "the script", |s| s[0]["command"] == "touch");
    app.click_id("script-run").unwrap();
    let (here, token) = (repo.path().join("here.txt"), repo.path().join("token.txt"));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !(here.exists() && token.exists()) {
        assert!(
            Instant::now() < deadline,
            "Run made here.txt: {}, token.txt: {}",
            here.exists(),
            token.exists()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(app.quit().unwrap());
}

/// Two scripts: Add selects the new one, a press on a row selects that script and loads its boxes, and an edit changes only the selected one.
#[test]
fn sc_09_the_row_pressed_is_the_script_edited() {
    let (repo, data) = fixture("sc09");
    let mut app = launch_on_page(&repo, &data);
    add(&mut app, 1);
    retype(&mut app, "script-name", "First one");
    wait_stored(&data, "the first name", |s| {
        s.len() == 1 && s[0]["name"] == "First one"
    });
    // 1. A second script becomes the selected one at once.
    add(&mut app, 2);
    app.wait_for("the new script's boxes", |n| says(n, "script-name", "New script"))
        .unwrap();
    retype(&mut app, "script-command", "printf");
    wait_stored(&data, "the second command", |s| {
        s.len() == 2 && s[1]["command"] == "printf"
    });
    // 2. A press on the first row loads the first script.
    app.click_id("scripts-item-0").unwrap();
    app.wait_for("the first script's boxes", |n| {
        says(n, "script-name", "First one") && says(n, "script-command", "echo")
    })
    .unwrap();
    // 3. Only the selected one is edited.
    retype(&mut app, "script-arguments", "one");
    let saved = wait_stored(&data, "the first script's arguments", |s| {
        s[0]["arguments"] == "one"
    });
    assert_eq!(saved[1]["arguments"], "");
    assert_eq!(saved[1]["command"], "printf");
    assert!(app.quit().unwrap());
}

/// Escape with the Event list open closes the list and not the dialog (as the registry selects do).
#[test]
fn sc_10_escape_closes_the_event_list_and_not_the_dialog() {
    let (repo, data) = fixture("sc10");
    let mut app = launch_on_page(&repo, &data);
    add(&mut app, 1);
    app.click_id("script-event").unwrap();
    app.wait_for_id("script-event-option").unwrap();
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the list is gone", |n| absent(n, "script-event-option"))
        .unwrap();
    assert!(!absent(&app.inspect().unwrap().0, "settings-dialog"));
    assert!(app.quit().unwrap());
}

/// Positions in the page, held to the original's markup measured in headless Chromium (`.scripts-page` in the 1000 x 700 dialog): every
/// number is relative to the page's top left. The page is 535.41 high there, so the list, the button row and the message follow from it.
#[test]
fn sc_11_the_page_is_laid_out_as_the_original() {
    let (repo, data) = fixture("sc11");
    let mut app = launch_on_page(&repo, &data);
    add(&mut app, 1);
    app.wait_idle().unwrap();
    let (nodes, _, _) = app.inspect().unwrap();
    let page = nodes.iter().find(|n| n.id == "settings-page").unwrap().rect;
    let rel = |id: &str| -> [f64; 4] {
        let r = nodes
            .iter()
            .find(|n| n.id == id)
            .unwrap_or_else(|| panic!("no node {id}"))
            .rect;
        [r[0] - page[0], r[1] - page[1], r[2] - page[0], r[3] - page[1]]
    };
    let near = |got: [f64; 4], want: [f64; 4], what: &str| {
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() <= 1.0, "{what}: got {got:?}, want {want:?}");
        }
    };
    assert!(
        ((page[3] - page[1]) - 535.41).abs() <= 1.0,
        "the page is {} high",
        page[3] - page[1]
    );
    // 1. The left column: the list 8 px in, 300 wide, 459.41 high; the first row 30 high inside its 1 px border.
    near(rel("scripts-list"), [8.0, 8.0, 308.0, 467.41], "the list");
    near(rel("scripts-item-0"), [9.0, 9.0, 307.0, 39.0], "the first row");
    // 2. The buttons: 32 high, 8 px apart, 9 px under the rule that is 8 px under the list.
    let add = rel("script-add");
    near([add[0], add[1], 0.0, add[3]], [8.0, 484.41, 0.0, 516.41], "Add");
    let delete = rel("script-delete");
    let run = rel("script-run");
    assert!(
        (delete[0] - add[2] - 8.0).abs() <= 1.0 && (run[0] - delete[2] - 8.0).abs() <= 1.0,
        "the buttons are 8 px apart"
    );
    // 3. The right column: x 318; rows 24 high; Name, Command, Arguments (its row 59.7 high), Event, then three check boxes 27.55 apart.
    near(rel("script-name"), [459.19, 11.0, 728.0, 35.0], "Name box");
    near(rel("script-command"), [459.19, 51.0, 728.0, 75.0], "Command box");
    near(
        rel("script-arguments"),
        [459.19, 91.0, 728.0, 115.0],
        "Arguments box",
    );
    near(
        rel("script-event"),
        [459.19, 166.69, 728.0, 190.69],
        "Event select",
    );
    let (enabled, confirm, background) = (
        rel("script-enabled"),
        rel("script-confirm"),
        rel("script-background"),
    );
    // The node is the 15 px box, 1.27 px under its 17.55 px row, which starts at 203.69.
    assert!((enabled[1] - 204.96).abs() <= 1.0, "Enabled is at {}", enabled[1]);
    assert!(
        (confirm[1] - enabled[1] - 27.55).abs() <= 1.0 && (background[1] - confirm[1] - 27.55).abs() <= 1.0
    );
    assert!(app.quit().unwrap());
}

/// The top of the node `id`, or nothing while it is not there.
fn rect_of(app: &mut App, id: &str) -> [f64; 4] {
    let (nodes, _, _) = app.inspect().unwrap();
    let node = nodes
        .iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("no node {id}"));
    node.rect
}

/// Writes `scripts` as the stored list, so the app starts with them.
fn preload(data: &Path, scripts: Value) {
    let folder = data.join("config").join("GitExt");
    std::fs::create_dir_all(&folder).unwrap();
    let outer = json!({ "gitext.scripts": scripts.to_string() });
    std::fs::write(folder.join("scripts.json"), outer.to_string()).unwrap();
}

/// `toolbars.test.ts` "shows no scripts toolbar until a script with the toolbar event exists, then a button that runs it": no script, no
/// button and the body starts at 52; a script saved with the event `ShowInUserMenuBar` gets a button with its name in a 37 px strip
/// under the toolbar; pressing it runs the script; deleting the script takes the strip away again.
#[test]
fn sc_12_a_script_of_the_menu_bar_has_a_button_under_the_toolbar() {
    let (repo, data) = fixture("sc12");
    let file = marker("sc12-marker");
    let mut app = launch_on_page(&repo, &data);
    close_with_ok(&mut app);
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(!nodes.iter().any(|n| n.id.starts_with("toolbar-script-")));
    assert_eq!(rect_of(&mut app, "browse-split-left")[1].round(), 52.0);
    // 1. Add "Say hello", bound to the menu bar.
    open_page(&mut app);
    add(&mut app, 1);
    retype(&mut app, "script-name", "Say hello");
    retype(&mut app, "script-command", "touch");
    retype(&mut app, "script-arguments", &format!("\"{}\"", file.display()));
    app.click_id("script-event").unwrap();
    app.click_id_with_label("script-event-option", "ShowInUserMenuBar")
        .unwrap();
    let saved = wait_stored(&data, "the event", |s| {
        s.first().is_some_and(|s| s["event"] == "ShowInUserMenuBar")
    });
    let button = format!("toolbar-script-{}", saved[0]["id"].as_str().unwrap());
    close_with_ok(&mut app);
    // 2. The strip: the button at 12,54, 32 high, and the body 37 px lower.
    app.wait_for("the button", |n| says(n, &button, "Say hello"))
        .unwrap();
    app.wait_idle().unwrap();
    let [left, top, _, bottom] = rect_of(&mut app, &button);
    assert!(
        (left - 12.0).abs() <= 0.6 && (top - 54.0).abs() <= 0.6,
        "button at {left},{top}"
    );
    assert!((bottom - top - 32.0).abs() <= 0.6, "button {} high", bottom - top);
    assert_eq!(rect_of(&mut app, "browse-split-left")[1].round(), 89.0);
    // 3. Pressing it runs the script.
    assert!(!file.exists());
    app.click_id(&button).unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    while !file.exists() {
        assert!(Instant::now() < deadline, "the script did not run");
        std::thread::sleep(Duration::from_millis(100));
    }
    // 4. Deleting the script takes the strip away.
    open_page(&mut app);
    app.click_id("scripts-item-0").unwrap();
    delete_and_confirm(&mut app);
    close_with_ok(&mut app);
    app.wait_for("no button", |n| absent(n, &button)).unwrap();
    app.wait_idle().unwrap();
    assert_eq!(rect_of(&mut app, "browse-split-left")[1].round(), 52.0);
    assert!(app.quit().unwrap());
}

/// A switched-off script and a manual one have no button (`script.enabled && script.event === "ShowInUserMenuBar"`), and the banner of
/// an operation in progress sits under the strip, not behind it.
#[test]
fn sc_13_the_strip_holds_only_enabled_menu_bar_scripts_and_the_banner_is_under_it() {
    let (repo, data) = fixture("sc13");
    repo.git(&["checkout", "-b", "left"]).unwrap();
    repo.commit_file("a.txt", "left\n", "Left").unwrap();
    repo.git(&["checkout", "main"]).unwrap();
    repo.commit_file("a.txt", "right\n", "Right").unwrap();
    assert!(repo.git(&["merge", "left"]).is_err(), "the merge has to stop");
    let script = |id: &str, enabled: bool, event: Value| {
        json!({ "id": id, "name": id, "command": "echo", "arguments": "", "enabled": enabled,
            "askConfirmation": false, "runInBackground": false, "event": event })
    };
    let mut manual = script("manual", true, Value::Null);
    manual.as_object_mut().unwrap().remove("event");
    preload(
        &data,
        json!([
            script("off", false, json!("ShowInUserMenuBar")),
            manual,
            script("shown", true, json!("ShowInUserMenuBar")),
        ]),
    );
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![],
        data_dir: Some(data.clone()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": WINDOW.0, "height": WINDOW.1 }))
        .unwrap();
    app.wait_for_id("dashboard").unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    app.click_id("dashboard-open").unwrap();
    app.wait_for_id("toolbar-script-shown").unwrap();
    app.wait_for_id("banner-resolve").unwrap();
    app.wait_idle().unwrap();
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(absent(&nodes, "toolbar-script-off") && absent(&nodes, "toolbar-script-manual"));
    // The banner is 48 high and its button 11 px in: under the 37 px strip it starts at 89, so the button is at 100 and the body at 137.
    let button = rect_of(&mut app, "banner-resolve");
    assert!((button[1] - 100.0).abs() <= 1.0, "Resolve… is at {}", button[1]);
    assert_eq!(rect_of(&mut app, "browse-split-left")[1].round(), 137.0);
    assert!(app.quit().unwrap());
}
