//! Hotkey routing: a key press resolves in the topmost scope only; a modal dialog hides the browse scopes.

use gx_hotkeys_model::{matches_binding, HotkeyDefinition, HotkeyPlatform, HotkeyScope, KeyInput};
use gx_menu_model::hotkey_to_app_command;

/// What the keyboard focus is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FocusContext {
    /// Scopes active under the focus (outermost first), e.g. `[Browse, RevisionGrid]`.
    pub scopes: &'static [HotkeyScope],
    /// A modal dialog is open: browse scopes do not fire.
    pub modal_open: bool,
    /// A text field has focus: only bindings that allow it fire.
    pub in_text_field: bool,
}

/// App command id for `event`, or `None`. The innermost scope wins; in a modal only the dialog's own
/// scope (`Commit`) is live; text fields block bindings that do not opt in.
pub fn route_key(
    event: &KeyInput,
    platform: HotkeyPlatform,
    keymap: &[HotkeyDefinition],
    focus: &FocusContext,
) -> Option<&'static str> {
    // 1. Innermost scope first.
    for scope in focus.scopes.iter().rev() {
        // 2. In a modal only the dialog scope is live.
        if focus.modal_open && *scope != HotkeyScope::Commit {
            continue;
        }
        for def in keymap.iter().filter(|d| d.scope == *scope) {
            if !matches_binding(event, &def.binding, platform) {
                continue;
            }
            // 3. A text field keeps its own editing keys unless the binding opts in.
            if focus.in_text_field && !def.binding.allow_in_text_fields {
                return None;
            }
            // 4. View-local commands have no app command.
            return hotkey_to_app_command(def.command);
        }
    }
    None
}

/// Converts an egui key press into the DOM-shaped input the keymap understands.
pub fn key_input(key: egui::Key, modifiers: egui::Modifiers, platform: HotkeyPlatform) -> KeyInput {
    // 1. `command` is Cmd on mac and Ctrl elsewhere; map it back to the platform's physical flag.
    let (ctrl_key, meta_key) = match platform {
        HotkeyPlatform::Mac => (
            modifiers.ctrl,
            modifiers.mac_cmd || modifiers.command && !modifiers.ctrl,
        ),
        HotkeyPlatform::Other => (modifiers.ctrl || modifiers.command, false),
    };
    KeyInput {
        key: dom_key_name(key),
        ctrl_key,
        meta_key,
        shift_key: modifiers.shift,
        alt_key: modifiers.alt,
    }
}

/// DOM `KeyboardEvent.key` value of an egui key.
pub fn dom_key_name(key: egui::Key) -> String {
    use egui::Key::*;
    match key {
        ArrowDown => "ArrowDown".into(),
        ArrowUp => "ArrowUp".into(),
        ArrowLeft => "ArrowLeft".into(),
        ArrowRight => "ArrowRight".into(),
        Enter => "Enter".into(),
        Escape => "Escape".into(),
        Tab => "Tab".into(),
        Backspace => "Backspace".into(),
        Delete => "Delete".into(),
        Space => " ".into(),
        Home => "Home".into(),
        End => "End".into(),
        PageUp => "PageUp".into(),
        PageDown => "PageDown".into(),
        // The minus key: egui's symbol is the typographic minus (U+2212), the DOM key and the keymap write the hyphen.
        Minus => "-".into(),
        // Punctuation: the character itself (`,` `.` `[` ...), where `name()` would say "Comma", "Period", "OpenBracket".
        // Letters, digits and F-keys have no symbol, so this is their name, which is already the DOM name in the same case.
        other => other.symbol_or_name().to_owned(),
    }
}
