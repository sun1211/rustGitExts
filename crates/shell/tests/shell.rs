//! P4-04 shell behaviour: menu items, hotkey scopes, modal stack, idle frames, viewports.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::sync::Arc;

use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use gx_hotkeys_model::{default_hotkeys_for, HotkeyPlatform, HotkeyScope, KeyInput};
use gx_kernel::{Kernel, KernelConfig, Services};
use gx_shell::app::{Banner, ShellApp};
use gx_shell::hotkeys::{route_key, FocusContext};
use gx_shell::menu_strip::to_entries;
use gx_shell::viewports::*;
use gx_test_support::{FakeClock, ProcessGitRunner};
use gx_ui_kit::widgets::dialog::{show_dialog, DialogSpec};
use gx_ui_kit::widgets::menu::MenuEntry;

fn kernel() -> Kernel {
    Kernel::new(KernelConfig {
        clock: Arc::new(FakeClock::new(0)),
        git: Arc::new(ProcessGitRunner),
        services: Services::new(),
        io_threads: 1,
        cpu_threads: 1,
    })
}

fn key(k: &str, ctrl: bool, shift: bool) -> KeyInput {
    KeyInput {
        key: k.into(),
        ctrl_key: ctrl,
        meta_key: false,
        shift_key: shift,
        alt_key: false,
    }
}

const BROWSE: FocusContext = FocusContext {
    scopes: &[HotkeyScope::Browse],
    modal_open: false,
    in_text_field: false,
};

#[test]
fn hotkey_fires_the_browse_command() {
    let keymap = default_hotkeys_for(HotkeyPlatform::Other);
    // F5 = refresh in the default keymap
    assert_eq!(
        route_key(&key("F5", false, false), HotkeyPlatform::Other, keymap, &BROWSE),
        Some("repo.refresh")
    );
}

#[test]
fn hotkey_in_dialog_scope_does_not_fire_the_browse_command() {
    let keymap = default_hotkeys_for(HotkeyPlatform::Other);
    let modal = FocusContext {
        modal_open: true,
        ..BROWSE
    };
    assert_eq!(
        route_key(&key("F5", false, false), HotkeyPlatform::Other, keymap, &modal),
        None
    );
}

#[test]
fn unbound_key_and_text_field_do_not_fire() {
    let keymap = default_hotkeys_for(HotkeyPlatform::Other);
    assert_eq!(
        route_key(&key("q", false, false), HotkeyPlatform::Other, keymap, &BROWSE),
        None
    );
    let typing = FocusContext {
        in_text_field: true,
        ..BROWSE
    };
    assert_eq!(
        route_key(&key("F5", false, false), HotkeyPlatform::Other, keymap, &typing),
        None
    );
}

#[test]
fn key_input_maps_command_to_ctrl_on_other_and_meta_on_mac() {
    let mods = egui::Modifiers {
        command: true,
        ctrl: true,
        ..Default::default()
    };
    let other = gx_shell::hotkeys::key_input(egui::Key::K, mods, HotkeyPlatform::Other);
    assert!(other.ctrl_key && !other.meta_key);
    let mac_mods = egui::Modifiers {
        command: true,
        mac_cmd: true,
        ..Default::default()
    };
    let mac = gx_shell::hotkeys::key_input(egui::Key::K, mac_mods, HotkeyPlatform::Mac);
    assert!(mac.meta_key && !mac.ctrl_key);
    assert_eq!(gx_shell::hotkeys::dom_key_name(egui::Key::ArrowDown), "ArrowDown");
    assert_eq!(gx_shell::hotkeys::dom_key_name(egui::Key::F5), "F5");
}

// Spec: the keymap writes its punctuation keys as the characters (`,` `.` `[` `]` `-` `/` ...), as `KeyboardEvent.key` does; the macOS
// defaults ⌘, (Settings), ⌘. (Checkout branch), ⌘[ and ⌘] (parent, child) must therefore resolve from the key press.
#[test]
fn punctuation_keys_have_the_name_the_keymap_writes_them_with() {
    use gx_hotkeys_model::{default_hotkeys_mac, resolve_hotkey, HotkeyCommand, HotkeyScope};
    for (key, name) in [
        (egui::Key::Comma, ","),
        (egui::Key::Period, "."),
        (egui::Key::OpenBracket, "["),
        (egui::Key::CloseBracket, "]"),
        (egui::Key::Minus, "-"),
        (egui::Key::Slash, "/"),
        (egui::Key::Backtick, "`"),
        (egui::Key::Space, " "),
        (egui::Key::A, "A"),
        (egui::Key::Num5, "5"),
    ] {
        assert_eq!(gx_shell::hotkeys::dom_key_name(key), name, "{key:?}");
    }
    // The press itself: ⌘, opens the settings in the macOS keymap.
    let mac_cmd = egui::Modifiers {
        command: true,
        mac_cmd: true,
        ..Default::default()
    };
    let input = gx_shell::hotkeys::key_input(egui::Key::Comma, mac_cmd, HotkeyPlatform::Mac);
    assert_eq!(
        resolve_hotkey(
            &input,
            HotkeyScope::Browse,
            HotkeyPlatform::Mac,
            default_hotkeys_mac()
        ),
        Some(HotkeyCommand::OpenSettings)
    );
}

#[test]
fn menu_item_is_disabled_with_the_reason_from_enabled() {
    use gx_contracts::AppCommand;
    use gx_menu_model::{MenuModelNode, NodeKind};
    let node = MenuModelNode {
        kind: NodeKind::Item,
        id: "commit".into(),
        label: "&Commit".into(),
        icon: None,
        command: Some(AppCommand {
            id: "changes.commit".into(),
            args: None,
        }),
        role: None,
        accelerator: None,
        shortcut_text: Some("Ctrl+K".into()),
        enabled: false,
        checked: None,
        item_type: None,
        children: None,
    };
    let entries = to_entries(&[node], &|id| {
        (id == "changes.commit").then(|| "Nothing is staged".to_owned())
    });
    let MenuEntry::Item(item) = &entries[0] else {
        panic!("item")
    };
    assert!(item.disabled);
    assert_eq!(item.disabled_reason.as_deref(), Some("Nothing is staged"));
    assert_eq!(item.shortcut.as_deref(), Some("Ctrl+K"));
}

#[test]
fn escape_with_two_stacked_modals_closes_one() {
    let mut app = ShellApp::new(kernel());
    let vp = egui::ViewportId::ROOT;
    app.modal_stack(vp).open("first");
    app.modal_stack(vp).open("second");
    let mut harness = Harness::new_state(
        |ctx, app: &mut ShellApp| {
            let vp = egui::ViewportId::ROOT;
            for (id, title) in [("first", "First"), ("second", "Second")] {
                if app.modal_stack(vp).contains(id) {
                    let mut stack = std::mem::take(app.modal_stack(vp));
                    let spec = DialogSpec {
                        id,
                        title,
                        ok_label: "OK",
                        cancel_label: "Cancel",
                        ok_disabled: false,
                        busy: false,
                        error: None,
                        danger: false,
                        hide_cancel: false,
                    };
                    let _ = show_dialog(ctx, &mut stack, &spec, |_| {});
                    *app.modal_stack(vp) = stack;
                }
            }
        },
        app,
    );
    harness.run();
    harness.press_key(egui::Key::Escape);
    harness.run();
    assert_eq!(harness.state_mut().modal_stack(vp).len(), 1);
    assert_eq!(harness.state_mut().modal_stack(vp).top(), Some("first"));
}

#[test]
fn modal_stacks_are_per_window() {
    let mut app = ShellApp::new(kernel());
    let a = egui::ViewportId::from_hash_of("a");
    let b = egui::ViewportId::from_hash_of("b");
    app.modal_stack(a).open("x");
    assert_eq!(app.modal_stack(b).len(), 0);
    assert_eq!(app.modal_stack(a).len(), 1);
}

#[test]
fn idle_app_stops_repainting() {
    let app = ShellApp::new(kernel());
    let mut harness = Harness::new_state(|ctx, app: &mut ShellApp| app.update(ctx), app);
    // `run` returns when no more repaint is requested; an idle shell must settle within a few frames
    let steps = harness.run();
    assert!(steps <= 3, "idle shell needed {steps} frames");
    let frames_before = harness.state().frames();
    harness.run();
    assert!(
        harness.state().frames() - frames_before <= 1,
        "idle app kept drawing"
    );
}

#[test]
fn pending_timer_requests_a_repaint_at_its_due_time() {
    let mut app = ShellApp::new(kernel());
    app.kernel.schedule_after(
        std::time::Duration::from_secs(5),
        gx_kernel::CommandRequest::new("workspace.idleTimer", gx_contracts::Origin::Timer),
    );
    let mut harness = Harness::new_state(|ctx, app: &mut ShellApp| app.update(ctx), app);
    harness.step();
    harness.step();
    assert!(
        harness
            .output()
            .viewport_output
            .values()
            .any(|v| v.repaint_delay < std::time::Duration::from_secs(10)),
        "no repaint scheduled for the timer"
    );
}

#[test]
fn banner_shows_replaces_and_dismisses() {
    let mut app = ShellApp::new(kernel());
    app.show_banner(Banner {
        id: "update".into(),
        message: "Update ready".into(),
        actions: vec!["Install".into()],
    });
    app.show_banner(Banner {
        id: "update".into(),
        message: "Update ready v2".into(),
        actions: vec![],
    });
    assert_eq!(app.banners.len(), 1);
    let mut harness = Harness::new_state(|ctx, app: &mut ShellApp| app.update(ctx), app);
    harness.run();
    harness.get_by_label("Update ready v2");
    assert!(harness.state_mut().dismiss_banner("update"));
    assert!(!harness.state_mut().dismiss_banner("update"));
}

#[test]
fn one_browse_window_per_session_and_reopen_focuses() {
    let mut reg = ViewportRegistry::default();
    let OpenResult::Created(a) = reg.open(ViewportKind::Browse(1)) else {
        panic!("created")
    };
    let OpenResult::Created(b) = reg.open(ViewportKind::Browse(2)) else {
        panic!("created")
    };
    assert_ne!(a, b);
    assert_eq!(reg.open(ViewportKind::Browse(1)), OpenResult::Focus(a));
    assert_eq!(reg.entries().len(), 2);
    assert_eq!(reg.browse_of(2).map(|e| e.id), Some(b));
    assert!(reg.close(&ViewportKind::Browse(1)));
    assert!(!reg.close(&ViewportKind::Browse(1)));
    assert!(reg.browse_of(1).is_none());
}

#[test]
fn utility_windows_are_unique_per_key() {
    let mut reg = ViewportRegistry::default();
    let OpenResult::Created(s) = reg.open(ViewportKind::Utility("settings".into())) else {
        panic!("created")
    };
    assert_eq!(
        reg.open(ViewportKind::Utility("settings".into())),
        OpenResult::Focus(s)
    );
    assert!(matches!(
        reg.open(ViewportKind::Utility("log".into())),
        OpenResult::Created(_)
    ));
}

#[test]
fn initial_bounds_default_saved_and_garbage() {
    let d = [gx_desktop_model::window_chrome::DisplayArea {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1080.0,
    }];
    let b = initial_bounds(None, &d);
    assert_eq!((b.width, b.height, b.x), (1280.0, 800.0, None));
    let b = initial_bounds(Some(r#"{"x":10,"y":20,"width":1000,"height":700}"#), &d);
    assert_eq!((b.x, b.width), (Some(10.0), 1000.0));
    let b = initial_bounds(Some("garbage"), &d);
    assert_eq!(b.width, 1280.0);
    let b = initial_bounds(Some(r#"{"x":9000,"y":0,"width":1000,"height":700}"#), &d);
    assert_eq!(b.x, None, "off-screen position is dropped");
    assert_eq!(MIN_WINDOW_SIZE, (900.0, 560.0));
}

#[test]
fn innermost_scope_wins_when_two_scopes_bind_the_same_key() {
    use gx_hotkeys_model::{HotkeyBinding, HotkeyCommand, HotkeyDefinition};
    let keymap = vec![
        HotkeyDefinition {
            scope: HotkeyScope::Browse,
            command: HotkeyCommand::Refresh,
            binding: HotkeyBinding::new("F9"),
        },
        HotkeyDefinition {
            scope: HotkeyScope::RevisionGrid,
            command: HotkeyCommand::CherryPick,
            binding: HotkeyBinding::new("F9"),
        },
    ];
    let both = FocusContext {
        scopes: &[HotkeyScope::Browse, HotkeyScope::RevisionGrid],
        modal_open: false,
        in_text_field: false,
    };
    // cherry-pick is view-local (RevisionGrid has an app command), refresh is the outer one
    assert_eq!(
        route_key(&key("F9", false, false), HotkeyPlatform::Other, &keymap, &both),
        Some("branch.cherryPick")
    );
}
