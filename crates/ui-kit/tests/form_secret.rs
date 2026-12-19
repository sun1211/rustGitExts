//! The secret box (spec: `TextBox password` in `credential-prompt-modal.tsx`): a password or passphrase is shown as bullets and is in no
//! accessibility node as plain text; a box that is not masked still names itself by its fixed label, not by what was typed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use egui::{Pos2, Rect, Vec2};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use gx_ui_kit::widgets::form::secret_box;

/// Draws one secret box holding `text` and returns the node's `(label, value)` as a screen reader gets them.
fn node_of(text: &str, masked: bool) -> (Option<String>, Option<String>) {
    let mut harness = Harness::new_ui_state(
        move |ui, typed: &mut String| {
            let rect = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(200.0, 24.0));
            secret_box(ui, rect, typed, "credential-input", "Credential", masked);
        },
        text.to_owned(),
    );
    harness.run();
    let node = harness.get_by(|n| n.author_id() == Some("credential-input"));
    (node.label(), node.value())
}

/// A masked box exposes bullets, one per character, never the text.
#[test]
fn a_masked_secret_is_bullets_for_a_screen_reader() {
    let (label, value) = node_of("hunter2", true);
    assert_eq!(label.as_deref(), Some("Credential"));
    let value = value.expect("a text box has a value");
    assert!(
        !value.contains("hunter2"),
        "the password is in the node: {value:?}"
    );
    assert_eq!(value.chars().count(), 7, "one bullet per character: {value:?}");
    assert!(value.chars().all(|c| c == '•'), "{value:?}");
}

/// A box that is not masked (a user name) shows its text, but its name is still the fixed label.
#[test]
fn an_unmasked_secret_box_is_named_by_its_label() {
    let (label, value) = node_of("alice", false);
    assert_eq!(label.as_deref(), Some("Credential"));
    assert_eq!(value.as_deref(), Some("alice"));
}
