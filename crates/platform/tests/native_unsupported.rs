//! P2-10 native surfaces: the contract of the `Unsupported` implementation that Windows and Linux use until P9. The
//! macOS implementations (`muda`, `rfd`, `objc2`) are BLOCKED here (no macOS machine) and get their own run of the
//! same expectations on `mac-primary`.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::sync::Arc;

use gx_platform::{
    Dialogs, NativeMenu, NativeMenuItem, OsIntegration, SystemColors, Unsupported, UnsupportedPlatform,
};

#[test]
fn native_dialogs_report_unsupported_never_a_cancel_or_a_fake_answer() {
    let p = UnsupportedPlatform;
    assert_eq!(p.pick_folder("t"), Err(Unsupported));
    assert_eq!(p.pick_file("t"), Err(Unsupported));
    assert_eq!(p.save_file("t", "x.txt"), Err(Unsupported));
    // `confirm` must not answer yes or no on the user's behalf.
    assert_eq!(p.confirm("t", "m"), Err(Unsupported));
}

#[test]
fn native_os_integration_reports_unsupported_for_every_call() {
    let p = UnsupportedPlatform;
    assert_eq!(p.add_recent_document(Path::new("/r")), Err(Unsupported));
    assert_eq!(p.clear_recent_documents(), Err(Unsupported));
    assert_eq!(p.set_dock_badge("3"), Err(Unsupported));
    assert_eq!(p.bounce_dock(), Err(Unsupported));
    assert_eq!(p.open_in_terminal("Terminal", Path::new("/r")), Err(Unsupported));
    assert_eq!(p.reveal_in_file_manager(Path::new("/r")), Err(Unsupported));
    assert_eq!(p.open_external("https://example.com"), Err(Unsupported));
}

#[test]
fn native_menu_install_reports_unsupported_and_never_calls_back() {
    let called = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = Arc::clone(&called);
    let menu = [NativeMenuItem::Submenu {
        label: "File".into(),
        items: vec![
            NativeMenuItem::Command {
                id: "app.open".into(),
                label: "Open".into(),
                accelerator: Some("CmdOrCtrl+O".into()),
                enabled: true,
            },
            NativeMenuItem::Separator,
        ],
    }];
    let result = UnsupportedPlatform.install(
        &menu,
        Arc::new(move |_| flag.store(true, std::sync::atomic::Ordering::SeqCst)),
    );
    assert_eq!(result, Err(Unsupported));
    assert!(!called.load(std::sync::atomic::Ordering::SeqCst));
}

#[test]
fn native_system_colors_are_empty_so_the_ui_uses_its_static_tokens() {
    assert!(UnsupportedPlatform.read(true).is_empty());
    assert!(UnsupportedPlatform.read(false).is_empty());
}

#[test]
fn native_the_error_text_says_what_is_wrong() {
    assert_eq!(Unsupported.to_string(), "not supported on this platform");
}
