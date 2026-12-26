//! E2E suite `hotkeys` (card P7-09b): a key press runs its command in the real window, outside a text box and not inside one, and a
//! key the Hotkeys page rebinds works at once.
//!
//! Ported from the original `apps/desktop/e2e/hotkeys.test.ts` (4 cases, `describe.skipIf(isNativeLayout)`: the classic layout, where the
//! renderer handles the keys). This window is the native layout on a Mac, where the original's keys belong to the native menu and its own
//! test says "Native menu accelerators are OS key equivalents Playwright cannot press; native-menu.test.ts asserts them from the menu".
//! The app has no native menu, so these cases press the Mac keymap's keys (⌥⌘↓ for Pull) in the window itself. Where the original's rule
//! and a Mac's differ, the case says so:
//! - a key of the menu runs even while a text box has the keyboard (`menu-spec.md` §5); the original's second case ("does not run it
//!   while typing in the commit message") holds here because a dialog is open behind which only Refresh runs (the window's own rule), and
//!   the text-box rule itself is `hotkeys_defaults` `hd_14`;
//! - the keys are pressed with the Command key (`ui.key` with `cmd`), which is what the keymap's `mod` is on a Mac.
//!
//! On Linux the same cases press the Windows/Linux keymap's keys, which are the original's own (Ctrl+↓ for Pull).
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::path::{Path, PathBuf};

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

/// A repository with one commit, a remote `origin` that has it, and a data folder of its own.
fn fixture(label: &str) -> (Remote, PathBuf) {
    let origin = temp_dir(&format!("{label}-origin")).unwrap().join("origin.git");
    let repo = TempRepo::in_folder(label).unwrap();
    repo.git(&["init", "-q", "--bare", "-b", "main", origin.to_str().unwrap()])
        .unwrap();
    repo.commit_file("a.txt", "one\n", "First").unwrap();
    repo.git(&["remote", "add", "origin", origin.to_str().unwrap()])
        .unwrap();
    repo.git(&["push", "-q", "-u", "origin", "main"]).unwrap();
    (Remote { repo, origin }, temp_dir(label).unwrap())
}

/// The repository the app opens and the remote it fetches from.
struct Remote {
    repo: TempRepo,
    origin: PathBuf,
}

impl Remote {
    /// Someone else pushes a commit to `origin`. Only a Refresh (which fetches) makes it show in the window: the file watcher sees the
    /// working tree and the repository's own files, not another repository's push, so this tells a Refresh from the watcher's reload.
    fn push_elsewhere(&self, subject: &str) {
        let other = TempRepo::in_folder("hotkeys-elsewhere").unwrap();
        let origin = self.origin.to_str().unwrap();
        other.git(&["remote", "add", "origin", origin]).unwrap();
        other.git(&["fetch", "-q", "origin"]).unwrap();
        other
            .git(&["checkout", "-q", "-B", "main", "origin/main"])
            .unwrap();
        other.commit_file("elsewhere.txt", "e\n", subject).unwrap();
        other.git(&["push", "-q", "origin", "main"]).unwrap();
    }
}

/// Starts the app on `data` and opens `repo`.
fn launch(remote: &Remote, data: &Path) -> App {
    let repo = &remote.repo;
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

/// Presses `key` with the modifiers named by `flags` (m = the keymap's `mod`: ⌘ on a Mac, Ctrl elsewhere; s = ⇧; a = ⌥ or Alt) and waits for the window to settle.
fn chord(app: &mut App, key: &str, flags: &str) {
    app.call(
        "ui.key",
        json!({
            "key": key,
            "cmd": flags.contains('m'),
            "shift": flags.contains('s'),
            "alt": flags.contains('a'),
        }),
    )
    .unwrap();
    app.wait_settled().unwrap();
}

/// The modifiers of Pull's key (with ↓) in this platform's keymap.
const PULL: &str = if cfg!(target_os = "macos") { "ma" } else { "m" };

/// How this platform writes a key: `mac` on a Mac, `other` elsewhere (`keymap.ts` `formatBinding`).
fn text(mac: &'static str, other: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        mac
    } else {
        other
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

/// Scrolls the Settings page until the control `id` is fully inside it (the 27 rows of the Browse scope make the page scroll) and presses it.
fn press_revealed(app: &mut App, id: &str) {
    for _ in 0..8 {
        let (nodes, _, _) = app.inspect().unwrap();
        let page = nodes.iter().find(|n| n.id == "settings-page").expect("page").rect;
        let control = nodes
            .iter()
            .find(|n| n.id == id)
            .unwrap_or_else(|| panic!("no node {id}"))
            .rect;
        if control[1] >= page[1] && control[3] <= page[3] {
            app.click_id(id).unwrap();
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

/// Waits until the commit toolbar's badge counts `n` changed files (the window has read the working tree).
fn wait_for_badge(app: &mut App, n: &str) {
    let want = n.to_owned();
    app.wait_for(&format!("{n} changed files"), move |nodes| {
        says(nodes, "toolbar-commit-badge", &want)
    })
    .unwrap();
}

/// `hotkeys.test.ts` "runs a shortcut when focus is outside a text field": with a commit selected, Pull's key opens the Pull dialog and
/// Escape closes it.
#[test]
fn hk_01_a_shortcut_runs_when_focus_is_outside_a_text_field() {
    let (remote, data) = fixture("hotkeys-outside");
    let mut app = launch(&remote, &data);
    app.click_id_with_label("row-commit", "First").unwrap();
    app.wait_idle().unwrap();
    // 1. ⌥⌘↓ is Pull on a Mac, Ctrl+↓ elsewhere.
    chord(&mut app, "ArrowDown", PULL);
    app.wait_for_id("pull-dialog").unwrap();
    // 2. Escape closes the dialog.
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the dialog is gone", |n| absent(n, "pull-dialog"))
        .unwrap();
    assert!(app.quit().unwrap());
}

/// "does not run it while typing in a text field (the commit message)": with the Commit dialog open and its message box focused, Pull's
/// key opens no Pull dialog; Escape closes the Commit dialog. (Here the dialog is what holds the key back, see the module's note.)
#[test]
fn hk_02_a_shortcut_does_not_run_while_typing_in_the_commit_message() {
    let (remote, data) = fixture("hotkeys-message");
    let mut app = launch(&remote, &data);
    remote.repo.write("b.txt", "two\n").unwrap();
    app.key("F5", false, false, false).unwrap();
    wait_for_badge(&mut app, "1");
    app.click_id("toolbar-commit").unwrap();
    app.wait_for_id("commit-dialog").unwrap();
    app.click_id("commit-message").unwrap();
    chord(&mut app, "ArrowDown", PULL);
    app.wait_idle().unwrap();
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(
        absent(&nodes, "pull-dialog"),
        "Pull opened over the Commit dialog"
    );
    assert!(
        !absent(&nodes, "commit-dialog"),
        "the Commit dialog is still open"
    );
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the Commit dialog is gone", |n| absent(n, "commit-dialog"))
        .unwrap();
    assert!(app.quit().unwrap());
}

/// "keeps F5 working inside a text field (it refreshes the window behind the dialog)": with the Commit dialog open and its message box
/// focused, F5 refreshes the window behind it. The original sees the refresh in a file made outside; the file watcher shows that too, so
/// here the refresh is told by what only a Refresh does, the fetch: a commit pushed to the remote by someone else shows in the grid.
#[test]
fn hk_03_f5_works_inside_a_text_field_and_refreshes_the_window_behind_the_dialog() {
    let (remote, data) = fixture("hotkeys-f5");
    let mut app = launch(&remote, &data);
    app.click_id("toolbar-commit").unwrap();
    app.wait_for_id("commit-dialog").unwrap();
    app.click_id("commit-message").unwrap();
    app.type_into("commit-message", "being typed").unwrap();
    // 1. A commit is pushed to the remote by someone else; the window cannot know until it fetches.
    remote.push_elsewhere("Pushed elsewhere");
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert!(
        !says(&app.inspect().unwrap().0, "row-commit", "Pushed elsewhere"),
        "the window showed the push without fetching"
    );
    // 2. F5 with the keyboard in the message box: a function key runs there, and a dialog does not hold Refresh back.
    app.key("F5", false, false, false).unwrap();
    app.wait_for("the pushed commit is in the grid", |n| {
        says(n, "row-commit", "Pushed elsewhere")
    })
    .unwrap();
    // 3. The dialog is still open, with what the person was typing in.
    assert!(!absent(&app.inspect().unwrap().0, "commit-dialog"));
    assert_eq!(
        app.labels_of_all("commit-message").unwrap(),
        ["being typed".to_owned()]
    );
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the Commit dialog is gone", |n| absent(n, "commit-dialog"))
        .unwrap();
    assert!(app.quit().unwrap());
}

/// "rebinding a shortcut takes effect immediately": Pull is rebound to ⌥⇧⌘P on the Hotkeys page; at once the new chord opens the Pull
/// dialog and the old one (⌥⌘↓) does not (an override replaces the defaults of its command); Reset all brings the old one back.
#[test]
fn hk_04_rebinding_a_shortcut_takes_effect_immediately() {
    let (remote, data) = fixture("hotkeys-rebind");
    let mut app = launch(&remote, &data);
    // 1. The Hotkeys page of the Settings dialog: choose Pull, record the chord, Apply (the page saves at once).
    app.click_id("toolbar-settings").unwrap();
    app.wait_for_id("settings-dialog").unwrap();
    app.click_id("settings-page-hotkeys").unwrap();
    app.wait_for_id("hotkeys-page").unwrap();
    app.wait_idle().unwrap();
    let pull = app
        .inspect()
        .unwrap()
        .0
        .into_iter()
        .find(|n| {
            n.id.starts_with("hotkey-row-") && n.label.as_deref() == Some(text("Pull ⌥⌘↓", "Pull Ctrl+Down"))
        })
        .expect("the Pull row")
        .id;
    press_revealed(&mut app, &pull);
    app.wait_for("the box is on", |n| {
        n.iter().any(|x| x.id == "hotkey-recorder" && x.enabled)
    })
    .unwrap();
    press_revealed(&mut app, "hotkey-recorder");
    app.wait_for("the box has the keyboard", |n| {
        n.iter().any(|x| x.id == "hotkey-recorder" && x.focused)
    })
    .unwrap();
    chord(&mut app, "P", "msa");
    app.wait_for("the box shows the chord", |n| {
        says(n, "hotkey-recorder", text("⌥⇧⌘P", "Ctrl+Alt+Shift+P"))
    })
    .unwrap();
    press_revealed(&mut app, "hotkey-apply");
    app.wait_for("the grid shows the new key", |n| {
        n.iter().any(|x| {
            x.id.starts_with("hotkey-row-")
                && x.label.as_deref() == Some(text("Pull ⌥⇧⌘P", "Pull Ctrl+Alt+Shift+P"))
        })
    })
    .unwrap();
    // 2. The Settings dialog is closed; the new chord opens Pull at once.
    app.click_id("settings-cancel").unwrap();
    app.wait_for("the Settings dialog is gone", |n| absent(n, "settings-dialog"))
        .unwrap();
    chord(&mut app, "P", "msa");
    app.wait_for_id("pull-dialog").unwrap();
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the Pull dialog is gone", |n| absent(n, "pull-dialog"))
        .unwrap();
    // 3. The old chord no longer runs Pull.
    chord(&mut app, "ArrowDown", PULL);
    app.wait_idle().unwrap();
    assert!(
        absent(&app.inspect().unwrap().0, "pull-dialog"),
        "the old key still runs Pull"
    );
    // 4. Reset all (the page again) puts it back.
    app.click_id("toolbar-settings").unwrap();
    app.wait_for_id("settings-dialog").unwrap();
    app.click_id("settings-page-hotkeys").unwrap();
    app.wait_for_id("hotkeys-reset").unwrap();
    press_revealed(&mut app, "hotkeys-reset");
    app.wait_for("the default is back", |n| {
        n.iter().any(|x| {
            x.id.starts_with("hotkey-row-") && x.label.as_deref() == Some(text("Pull ⌥⌘↓", "Pull Ctrl+Down"))
        })
    })
    .unwrap();
    app.click_id("settings-cancel").unwrap();
    app.wait_for("the Settings dialog is gone", |n| absent(n, "settings-dialog"))
        .unwrap();
    chord(&mut app, "ArrowDown", PULL);
    app.wait_for_id("pull-dialog").unwrap();
    assert!(app.quit().unwrap());
}

/// Not in the original (its recorder lets F5 refresh as well): while the Hotkeys page's box records, a press is a chord for the box and
/// nothing else, so F5 and ⌘R, which are Refresh's keys, are recorded and fetch nothing.
#[test]
fn hk_05_the_recording_box_takes_f5_and_cmd_r_and_nothing_refreshes() {
    let (remote, data) = fixture("hotkeys-record-f5");
    let mut app = launch(&remote, &data);
    app.click_id("toolbar-settings").unwrap();
    app.wait_for_id("settings-dialog").unwrap();
    app.click_id("settings-page-hotkeys").unwrap();
    app.wait_for_id("hotkeys-page").unwrap();
    app.wait_idle().unwrap();
    let pull = app
        .inspect()
        .unwrap()
        .0
        .into_iter()
        .find(|n| {
            n.id.starts_with("hotkey-row-") && n.label.as_deref() == Some(text("Pull ⌥⌘↓", "Pull Ctrl+Down"))
        })
        .expect("the Pull row")
        .id;
    press_revealed(&mut app, &pull);
    press_revealed(&mut app, "hotkey-recorder");
    app.wait_for("the box has the keyboard", |n| {
        n.iter().any(|x| x.id == "hotkey-recorder" && x.focused)
    })
    .unwrap();
    // 1. A commit is pushed by someone else: only a Refresh, which fetches, would show it.
    remote.push_elsewhere("Pushed elsewhere");
    // 2. F5 is recorded as the chord; ⌘R after it replaces it. Neither refreshes.
    app.key("F5", false, false, false).unwrap();
    app.wait_for("the box shows F5", |n| says(n, "hotkey-recorder", "F5"))
        .unwrap();
    chord(&mut app, "R", "m");
    app.wait_for("the box shows ⌘R", |n| {
        says(n, "hotkey-recorder", text("⌘R", "Ctrl+R"))
    })
    .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(3000));
    assert!(
        !says(&app.inspect().unwrap().0, "row-commit", "Pushed elsewhere"),
        "a Refresh ran while the box recorded"
    );
    // 3. The box lets go (Cancel closes the dialog), and F5 refreshes as usual.
    app.click_id("settings-cancel").unwrap();
    app.wait_for("the Settings dialog is gone", |n| absent(n, "settings-dialog"))
        .unwrap();
    app.key("F5", false, false, false).unwrap();
    app.wait_for("the pushed commit is in the grid", |n| {
        says(n, "row-commit", "Pushed elsewhere")
    })
    .unwrap();
    assert!(app.quit().unwrap());
}
