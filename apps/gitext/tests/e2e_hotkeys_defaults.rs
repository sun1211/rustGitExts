//! E2E suite `hotkeys_defaults` (card P7-09b): every default shortcut of the Mac keymap, pressed for real in the window; each one does what
//! the keymap says, outside a text box (a key of the menu and the function keys also inside one), and the Commit dialog's keys work in its
//! message box.
//!
//! Ported from the original `apps/desktop/e2e/hotkeys-defaults.test.ts` (14 cases, `describe.skipIf(process.platform === "darwin")`: it
//! tests the Windows and Linux keymap, and its own header says "The macOS keymap differs and is covered by native-menu.test.ts
//! (accelerators) instead"). The cases here press the same commands with the Mac keymap's keys (⌘ is the keymap's `mod`):
//! `hd_01` … `hd_17` are the original's cases in its order, `hx_01` … `hx_07` are the Mac keymap's keys the original does not press at all
//! (its Mac tests read accelerators from a native menu this app does not have).
//!
//! Keys of the original's list that cannot be pressed here, each for a reason that is not a failure of this suite:
//! - ⌥⌘L (Command log, "F12" in the original): the Command log dialog is not built (P7-11): BLOCKED;
//! - ⌘O (Open directory, "Ctrl+O"): the Open directory dialog is not built (P7-07): BLOCKED;
//! - ⌘F (the find bar, half of "Ctrl+F opens the find bar; Ctrl+Shift+H jumps to the current revision"): the find bar is not built: NOT BUILT;
//! - ⌥⌘R (reveal in the file manager, "Ctrl+Shift+O"): the toolbar's File explorer button runs nothing yet, and pressing it for real would
//!   open the Finder: NOT BUILT;
//! - ⌥↓ and ⌥↑ (the next and previous hunk of the diff): the diff tab has no hunk navigation: NOT BUILT;
//! - "Ctrl+Shift+T is bound to Settings (the original's Tools)": the Mac keymap has no such key (Settings is ⌘,, `hd_06`).
//!
//! On Linux the same cases press the Windows/Linux keymap's keys, exactly the original's list (Ctrl+↓, Ctrl+., F12, …); `hx_01` … `hx_07` are
//! keys only the Mac keymap has, and `hl_01` … `hl_03` are the original's keys that only the Windows/Linux keymap has. Ctrl+O and
//! Ctrl+Shift+O are pressed in `open_directory` (`od_04`) and `external_tools` (`xt_01`).
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::path::Path;
use std::time::{Duration, Instant};

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

/// A repository with two commits ("First", "Second") and a remote `origin` that has them, as `hotkeys-defaults.test.ts` sets it up.
struct Fixture {
    repo: TempRepo,
    origin: std::path::PathBuf,
    first: String,
    second: String,
}

impl Fixture {
    /// Someone else pushes a commit to `origin`. Only a Refresh (which fetches) makes it show in the window: the file watcher sees the
    /// working tree and the repository's own files, not another repository's push, so this tells a Refresh from the watcher's reload.
    fn push_elsewhere(&self, subject: &str) {
        let other = TempRepo::in_folder("hd-elsewhere").unwrap();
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

fn fixture(label: &str) -> (Fixture, App) {
    let origin = temp_dir(&format!("{label}-origin")).unwrap().join("origin.git");
    let repo = TempRepo::in_folder(label).unwrap();
    repo.git(&["init", "-q", "--bare", "-b", "main", origin.to_str().unwrap()])
        .unwrap();
    let first = repo.commit_file("a.txt", "one\n", "First").unwrap();
    let second = repo.commit_file("a.txt", "one\ntwo\n", "Second").unwrap();
    repo.git(&["remote", "add", "origin", origin.to_str().unwrap()])
        .unwrap();
    repo.git(&["push", "-q", "-u", "origin", "main"]).unwrap();
    let data = temp_dir(&format!("{label}-data")).unwrap();
    let app = launch(&repo, &data);
    (
        Fixture {
            repo,
            origin,
            first,
            second,
        },
        app,
    )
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
    // The grid has its rows before a key is pressed.
    app.wait_for("the rows", |n| says(n, "row-commit", "Second"))
        .unwrap();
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

/// The key of a command in this platform's keymap: `mac` on a Mac, `other` elsewhere.
fn by_platform<T>(mac: T, other: T) -> T {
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

/// Whether some node `id` says exactly `text`.
fn says(nodes: &[Node], id: &str, text: &str) -> bool {
    nodes
        .iter()
        .any(|n| n.id == id && n.label.as_deref() == Some(text))
}

/// "Focus on a neutral place (a grid row), so the keys are not typed into a field": selects the commit with this subject.
fn focus_grid(app: &mut App, subject: &str) {
    app.click_id_with_label("row-commit", subject).unwrap();
    app.wait_idle().unwrap();
}

/// Waits until the commit-info pane shows the commit `id` (its first ten characters).
fn wait_for_selected(app: &mut App, id: &str, what: &str) {
    let short = id[..10].to_owned();
    app.wait_for(what, |n| {
        n.iter()
            .any(|x| x.id == "commit-info-hash" && x.label.as_deref().is_some_and(|l| l.starts_with(&short)))
    })
    .unwrap_or_else(|e| {
        let seen = app.label_of("commit-info-hash").unwrap();
        panic!("{e}; the commit-info hash reads {seen:?}, wanted {short}");
    });
}

/// Waits until `git stash list` in `repo` has an entry (the stash is made by a command that runs after the key).
fn wait_for_stash(repo: &TempRepo) -> String {
    let start = Instant::now();
    loop {
        let list = repo.git(&["stash", "list"]).unwrap();
        if list.contains("stash@{0}") {
            return list;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "no stash after 10 s");
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Presses `key` outside a text box with `subject` selected and waits for the dialog `dialog` (the original's `it.each` of Browse keys).
fn key_opens(label: &str, key: &str, flags: &str, dialog: &str) {
    let (_fx, mut app) = fixture(label);
    focus_grid(&mut app, "Second");
    chord(&mut app, key, flags);
    app.wait_for_id(dialog).unwrap();
    assert!(app.quit().unwrap());
}

/// "F5 refreshes (a file changed outside shows up)": the original tells it by a file made outside, which the file watcher shows as well, so
/// here F5 is told by what only a Refresh does, the fetch: a commit someone else pushed shows in the grid after F5, and not before.
#[test]
fn hd_01_f5_refreshes() {
    let (fx, mut app) = fixture("hd-f5");
    focus_grid(&mut app, "Second");
    fx.push_elsewhere("Pushed elsewhere");
    std::thread::sleep(Duration::from_millis(1500));
    assert!(
        !says(&app.inspect().unwrap().0, "row-commit", "Pushed elsewhere"),
        "the window showed the push without fetching"
    );
    app.key("F5", false, false, false).unwrap();
    app.wait_for("the pushed commit is in the grid", |n| {
        says(n, "row-commit", "Pushed elsewhere")
    })
    .unwrap();
    assert!(app.quit().unwrap());
}

/// "%s opens %s": ⌥⌘↓ (Ctrl+↓) opens the Pull dialog.
#[test]
fn hd_02_alt_cmd_down_opens_pull() {
    // The key is taken out of the window's input: the grid, which moves its selection on an arrow, does not see it (Second is the newest
    // row, so an arrow down would select First).
    let (fx, mut app) = fixture("hd-pull");
    focus_grid(&mut app, "Second");
    wait_for_selected(&mut app, &fx.second, "the newer commit is selected");
    chord(&mut app, "ArrowDown", by_platform("ma", "m"));
    app.wait_for_id("pull-dialog").unwrap();
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the dialog is gone", |n| absent(n, "pull-dialog"))
        .unwrap();
    wait_for_selected(&mut app, &fx.second, "the selection did not move");
    assert!(app.quit().unwrap());
}

/// ⌥⌘↑ (Ctrl+↑) opens the Push dialog.
#[test]
fn hd_03_alt_cmd_up_opens_push() {
    key_opens("hd-push", "ArrowUp", by_platform("ma", "m"), "push-dialog");
}

/// ⌥⌘B (Ctrl+.) opens the Checkout branch dialog.
#[test]
fn hd_04_alt_cmd_b_opens_checkout_branch() {
    let (key, flags) = by_platform(("B", "ma"), ("Period", "m"));
    key_opens("hd-checkout", key, flags, "checkout-branch-dialog");
}

/// ⇧⌘G (Ctrl+G) opens the Go to commit dialog.
#[test]
fn hd_05_shift_cmd_g_opens_go_to_commit() {
    key_opens("hd-goto", "G", by_platform("ms", "m"), "go-to-commit-dialog");
}

/// ⌘, opens the Settings dialog.
#[test]
fn hd_06_cmd_comma_opens_settings() {
    key_opens("hd-settings", "Comma", "m", "settings-dialog");
}

/// "Ctrl+Shift+F fetches in the process window": ⇧⌘F opens the process window and the fetch ends with Done.
#[test]
fn hd_07_shift_cmd_f_fetches_in_the_process_window() {
    let (_fx, mut app) = fixture("hd-fetch");
    focus_grid(&mut app, "Second");
    chord(&mut app, "F", "ms");
    app.wait_for("the process window says Done", |n| {
        says(n, "process-status", "Done")
    })
    .unwrap();
    assert!(app.quit().unwrap());
}

/// "Ctrl+F opens the find bar; Ctrl+Shift+H jumps to the current revision" (the find bar is not built: only the jump is pressed): with
/// the older commit selected, ⇧⌘H selects the current one.
#[test]
fn hd_08_shift_cmd_h_jumps_to_the_current_revision() {
    let (fx, mut app) = fixture("hd-head");
    focus_grid(&mut app, "First");
    wait_for_selected(&mut app, &fx.first, "the older commit is selected");
    chord(&mut app, "H", "ms");
    wait_for_selected(&mut app, &fx.second, "the current revision is selected");
    assert!(app.quit().unwrap());
}

/// "Ctrl+Shift+S stashes the changes": ⇧⌘S puts the working tree's change on the stash.
#[test]
fn hd_09_shift_cmd_s_stashes_the_changes() {
    let (fx, mut app) = fixture("hd-stash");
    focus_grid(&mut app, "Second");
    fx.repo.write("a.txt", "one\ntwo\nchanged\n").unwrap();
    app.key("F5", false, false, false).unwrap();
    app.wait_for_id("row-worktree").unwrap();
    chord(&mut app, "S", "ms");
    let list = wait_for_stash(&fx.repo);
    assert!(list.contains("stash@{0}"), "{list}");
    // The change went with it: the working tree is as committed.
    assert_eq!(fx.repo.git(&["status", "--porcelain"]).unwrap(), "");
    assert!(app.quit().unwrap());
}

/// "Ctrl+Enter opens the commit dialog": ⌥⌘C does on a Mac (⌘⏎ is the Commit dialog's own key).
#[test]
fn hd_10_alt_cmd_c_opens_the_commit_dialog() {
    let (key, flags) = by_platform(("C", "ma"), ("Enter", "m"));
    key_opens("hd-commit", key, flags, "commit-dialog");
}

/// RevisionGrid scope, "opens the dialog for the selected commit": ⇧⌘C opens Cherry pick with the selected commit typed.
#[test]
fn hd_11_shift_cmd_c_opens_cherry_pick_for_the_selected_commit() {
    let (fx, mut app) = fixture("hd-cherry");
    focus_grid(&mut app, "First");
    chord(&mut app, "C", "ms");
    app.wait_for_id("cherry-pick-dialog").unwrap();
    app.wait_for("the selected commit is typed", |n| {
        says(n, "cherry-pick-revision", &fx.first)
    })
    .unwrap();
    assert!(app.quit().unwrap());
}

/// ⇧⌘R opens Revert commit.
#[test]
fn hd_12_shift_cmd_r_opens_revert() {
    key_opens("hd-revert", "R", "ms", "revert-dialog");
}

/// ⇧⌘K opens Checkout revision.
#[test]
fn hd_13_shift_cmd_k_opens_checkout_revision() {
    key_opens("hd-checkout-rev", "K", "ms", "checkout-revision-dialog");
}

/// "a modified shortcut typed into a text field is text editing, but F5 and function keys still work": with the keyboard in the filter
/// field, ⌘↓ (the end of the text: bound to nothing) runs nothing; on a Mac the key of the menu (⌥⌘↓, Pull) does run, as the native
/// menu's accelerators do (`menu-spec.md` §5); and F5 refreshes from there.
#[test]
fn hd_14_in_a_text_field_editing_keys_stay_and_menu_keys_and_f5_run() {
    let (fx, mut app) = fixture("hd-text");
    app.click_id("toolbar-search").unwrap();
    app.wait_for("the field has the keyboard", |n| {
        n.iter().any(|x| x.id == "toolbar-search" && x.focused)
    })
    .unwrap();
    // 1. ⌘↓ is text editing in a field: no Pull.
    chord(&mut app, "ArrowDown", "m");
    app.wait_idle().unwrap();
    assert!(
        absent(&app.inspect().unwrap().0, "pull-dialog"),
        "⌘↓ ran Pull in a text field"
    );
    // 2. ⌥⌘↓ is the menu's key for Pull: it runs there. Elsewhere a function key does: F12 opens the Command log.
    if cfg!(target_os = "macos") {
        chord(&mut app, "ArrowDown", "ma");
        app.wait_for_id("pull-dialog").unwrap();
        app.key("Escape", false, false, false).unwrap();
        app.wait_for("the dialog is gone", |n| absent(n, "pull-dialog"))
            .unwrap();
    } else {
        chord(&mut app, "F12", "");
        app.wait_for_id("command-log-window").unwrap();
    }
    // 3. F5 with the keyboard in the field refreshes.
    app.click_id("toolbar-search").unwrap();
    fx.push_elsewhere("Pushed elsewhere");
    app.key("F5", false, false, false).unwrap();
    app.wait_for("the pushed commit is in the grid", |n| {
        says(n, "row-commit", "Pushed elsewhere")
    })
    .unwrap();
    assert!(app.quit().unwrap());
}

/// Commit scope, "Ctrl+Enter commits from the message box": ⌘⏎ in the message box commits the staged file with the typed message.
#[test]
fn hd_15_cmd_enter_commits_from_the_message_box() {
    let (fx, mut app) = fixture("hd-commit-key");
    fx.repo.write("k1.txt", "1\n").unwrap();
    app.key("F5", false, false, false).unwrap();
    app.click_id("toolbar-commit").unwrap();
    app.wait_for_id("commit-dialog").unwrap();
    app.click_id_with_label("commit-row", "k1.txt").unwrap();
    app.click_id("toolbar-stage").unwrap();
    app.type_into("commit-message", "Committed with the keyboard")
        .unwrap();
    chord(&mut app, "Enter", "m");
    let start = Instant::now();
    while fx.repo.git(&["log", "-1", "--format=%s"]).unwrap() != "Committed with the keyboard" {
        assert!(start.elapsed() < Duration::from_secs(10), "no commit after 10 s");
        std::thread::sleep(Duration::from_millis(200));
    }
    assert!(app.quit().unwrap());
}

/// "Ctrl+Shift+Enter amends the last commit with the staged changes (after confirming)": ⇧⌘⏎ asks, and the yes puts the file in the
/// last commit.
#[test]
fn hd_16_shift_cmd_enter_amends_after_confirming() {
    let (fx, mut app) = fixture("hd-amend-key");
    fx.repo.write("k2.txt", "2\n").unwrap();
    app.key("F5", false, false, false).unwrap();
    app.click_id("toolbar-commit").unwrap();
    app.wait_for_id("commit-dialog").unwrap();
    app.click_id_with_label("commit-row", "k2.txt").unwrap();
    app.click_id("toolbar-stage").unwrap();
    app.type_into("commit-message", "Reworded").unwrap();
    chord(&mut app, "Enter", "ms");
    app.wait_for_id("confirm-dialog").unwrap();
    app.click_id("dialog-ok").unwrap();
    let start = Instant::now();
    while !fx
        .repo
        .git(&["show", "--name-only", "--format=", "HEAD"])
        .unwrap()
        .contains("k2.txt")
    {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "the last commit has no k2.txt after 10 s"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    assert!(app.quit().unwrap());
}

/// "Ctrl+Enter inside the commit dialog does not open a second commit dialog": with the Commit dialog open and its message box focused,
/// ⌥⌘C (the window's Commit key) and ⌘⏎ (the dialog's own key, nothing typed) leave the one dialog.
#[test]
fn hd_17_the_commit_keys_inside_the_commit_dialog_open_no_second_dialog() {
    let (_fx, mut app) = fixture("hd-commit-twice");
    app.click_id("toolbar-commit").unwrap();
    app.wait_for_id("commit-dialog").unwrap();
    app.click_id("commit-message").unwrap();
    // (With the Windows/Linux keymap the window's Commit key is the dialog's own: Ctrl+Enter.)
    if cfg!(target_os = "macos") {
        chord(&mut app, "C", "ma");
    }
    chord(&mut app, "Enter", "m");
    app.wait_idle().unwrap();
    let (nodes, _, _) = app.inspect().unwrap();
    assert_eq!(
        nodes.iter().filter(|n| n.id == "commit-dialog").count(),
        1,
        "one Commit dialog"
    );
    assert!(app.quit().unwrap());
}

/// Not in the original: ⌥⌘S hides the left panel and shows it again, and the grid's keys open their dialogs with the panel hidden
/// (the grid's menu and keys ask the window for them, and the window used to look at those asks only while the panel was shown).
// Why: only the Mac keymap has this key.
#[cfg(target_os = "macos")]
#[test]
fn hx_01_alt_cmd_s_toggles_the_sidebar_and_the_grid_keys_work_without_it() {
    let (fx, mut app) = fixture("hx-sidebar");
    focus_grid(&mut app, "First");
    chord(&mut app, "S", "ma");
    app.wait_for("the left panel is hidden", |n| absent(n, "left-panel"))
        .unwrap();
    chord(&mut app, "C", "ms");
    app.wait_for_id("cherry-pick-dialog").unwrap();
    app.wait_for("the selected commit is typed", |n| {
        says(n, "cherry-pick-revision", &fx.first)
    })
    .unwrap();
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the dialog is gone", |n| absent(n, "cherry-pick-dialog"))
        .unwrap();
    chord(&mut app, "S", "ma");
    app.wait_for_id("left-panel").unwrap();
    assert!(app.quit().unwrap());
}

/// Not in the original: ⇧⌘B opens the Create branch sheet, from the selected commit.
// Why: only the Mac keymap has this key.
#[cfg(target_os = "macos")]
#[test]
fn hx_02_shift_cmd_b_opens_create_branch_from_the_selected_commit() {
    let (fx, mut app) = fixture("hx-new-branch");
    focus_grid(&mut app, "First");
    chord(&mut app, "B", "ms");
    app.wait_for_id("create-branch-dialog").unwrap();
    // The sheet's "Create from" box holds the commit that was selected.
    app.wait_for("the box holds the selected commit", |n| {
        says(n, "branch-start-point", &fx.first)
    })
    .unwrap();
    assert!(app.quit().unwrap());
}

/// Not in the original: ⌥⌘M opens the Merge branches sheet.
// Why: only the Mac keymap has this key.
#[cfg(target_os = "macos")]
#[test]
fn hx_03_alt_cmd_m_opens_merge() {
    key_opens("hx-merge", "M", "ma", "merge-dialog");
}

/// Not in the original: ⇧⌘D shows the Dashboard.
// Why: only the Mac keymap has this key.
#[cfg(target_os = "macos")]
#[test]
fn hx_04_shift_cmd_d_shows_the_dashboard() {
    let (_fx, mut app) = fixture("hx-dashboard");
    chord(&mut app, "D", "ms");
    app.wait_for_id("dashboard").unwrap();
    assert!(app.quit().unwrap());
}

/// Not in the original: ⌘[ selects the parent of the selected commit and ⌘] its child.
// Why: only the Mac keymap has this key.
#[cfg(target_os = "macos")]
#[test]
fn hx_05_cmd_brackets_go_to_the_parent_and_the_child() {
    let (fx, mut app) = fixture("hx-parent");
    focus_grid(&mut app, "Second");
    wait_for_selected(&mut app, &fx.second, "the newer commit is selected");
    chord(&mut app, "OpenBracket", "m");
    wait_for_selected(&mut app, &fx.first, "the parent is selected");
    chord(&mut app, "CloseBracket", "m");
    wait_for_selected(&mut app, &fx.second, "the child is selected");
    assert!(app.quit().unwrap());
}

/// Not in the original: ⌥⌘F gives the filter field the keyboard with its text selected, so the next typing replaces it.
// Why: only the Mac keymap has this key.
#[cfg(target_os = "macos")]
#[test]
fn hx_06_alt_cmd_f_focuses_the_filter_with_its_text_selected() {
    let (_fx, mut app) = fixture("hx-filter");
    app.type_into("toolbar-search", "first").unwrap();
    // 1. The keyboard leaves the field (a grid row is pressed), then the key brings it back.
    // The filter narrows the grid to the commit it matches, so that row is the neutral place.
    focus_grid(&mut app, "First");
    app.wait_for("the field has let go", |n| {
        n.iter().any(|x| x.id == "toolbar-search" && !x.focused)
    })
    .unwrap();
    chord(&mut app, "F", "ma");
    app.wait_for("the field has the keyboard", |n| {
        n.iter().any(|x| x.id == "toolbar-search" && x.focused)
    })
    .unwrap();
    // 2. What is typed now replaces the old text.
    app.call("ui.text", json!({ "text": "x" })).unwrap();
    app.wait_for("the old text was replaced", |n| says(n, "toolbar-search", "x"))
        .unwrap();
    assert!(app.quit().unwrap());
}

/// Not in the original: ⌘W asks to close the repository (the same question as the repository tab's), and the yes shows the Dashboard.
// Why: only the Mac keymap has this key.
#[cfg(target_os = "macos")]
#[test]
fn hx_07_cmd_w_asks_before_closing_the_repository() {
    let (fx, mut app) = fixture("hx-close");
    chord(&mut app, "W", "m");
    app.wait_for_id("confirm-dialog").unwrap();
    let name = fx.repo.path().file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(
        app.labels_of_all("confirm-question").unwrap(),
        [format!("Close \"{name}\"?")],
        "the question names the repository"
    );
    app.click_id("dialog-ok").unwrap();
    app.wait_for_id("dashboard").unwrap();
    assert!(app.quit().unwrap());
}

/// "Ctrl+Shift+T is bound to Settings (the original's Tools)".
#[cfg(not(target_os = "macos"))]
#[test]
fn hl_01_ctrl_shift_t_opens_settings() {
    key_opens("hl-tools", "T", "ms", "settings-dialog");
}

/// "F12 opens command-log-dialog" (here a window of its own).
#[cfg(not(target_os = "macos"))]
#[test]
fn hl_02_f12_opens_the_command_log() {
    key_opens("hl-log", "F12", "", "command-log-window");
}

/// "Control+o opens open-directory-dialog".
#[cfg(not(target_os = "macos"))]
#[test]
fn hl_03_ctrl_o_opens_open_directory() {
    key_opens("hl-open", "O", "m", "open-directory-dialog");
}
