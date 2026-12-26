//! The Commit dialog's keyboard shortcuts (spec `commit-dialog.tsx` `handleMessageKey`, `keymap.ts` scope `Commit`): inside the message
//! box the key bound to `commitCurrent` commits and the one bound to `amendCommit` amends (Cmd+Enter and Cmd+Shift+Enter on macOS,
//! Ctrl+Enter and Ctrl+Shift+Enter elsewhere, both rebindable on the Hotkeys page). The key is taken before the box can read it, so
//! it is no line break and no other handler sees it.

use egui::{Context, Event};
use gx_hotkeys_model::{resolve_hotkey, HotkeyCommand, HotkeyDefinition, HotkeyPlatform, HotkeyScope};
use gx_shell::hotkeys::key_input;

/// What a shortcut of the dialog asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitKey {
    /// `commitCurrent`: the Commit button.
    Commit,
    /// `amendCommit`: commit as an amend whether the box is ticked or not.
    Amend,
}

/// The platform whose keys the keymap is read for (the one the app runs on).
pub const fn platform() -> HotkeyPlatform {
    if cfg!(target_os = "macos") {
        HotkeyPlatform::Mac
    } else {
        HotkeyPlatform::Other
    }
}

/// What the key press `event` means in the dialog under `keymap` (a release, a repeat of another key or any other event: nothing).
pub fn commit_key(event: &Event, keymap: &[HotkeyDefinition], platform: HotkeyPlatform) -> Option<CommitKey> {
    // 1. Only the press of a key.
    let Event::Key {
        key,
        pressed: true,
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    // 2. The key as the keymap writes it, resolved in the dialog's own scope.
    let input = key_input(*key, *modifiers, platform);
    match resolve_hotkey(&input, HotkeyScope::Commit, platform, keymap)? {
        HotkeyCommand::CommitCurrent => Some(CommitKey::Commit),
        HotkeyCommand::AmendCommit => Some(CommitKey::Amend),
        _ => None,
    }
}

/// Takes the first shortcut of the dialog out of this frame's input, so nothing else reads it; `None` when there is none.
pub fn take_commit_key(
    ctx: &Context,
    keymap: &[HotkeyDefinition],
    platform: HotkeyPlatform,
) -> Option<CommitKey> {
    ctx.input_mut(|input| {
        let at = input
            .events
            .iter()
            .position(|event| commit_key(event, keymap, platform).is_some())?;
        let event = input.events.remove(at);
        commit_key(&event, keymap, platform)
    })
}

/// Takes the key of the next (1) or the previous (-1) hunk out of this frame's input (scope `FileViewer`: Alt+Down, Alt+Up).
pub fn take_hunk_key(ctx: &Context, keymap: &[HotkeyDefinition], platform: HotkeyPlatform) -> Option<i32> {
    let way = |event: &Event| {
        let Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } = event
        else {
            return None;
        };
        let input = key_input(*key, *modifiers, platform);
        match resolve_hotkey(&input, HotkeyScope::FileViewer, platform, keymap)? {
            HotkeyCommand::NextHunk => Some(1),
            HotkeyCommand::PreviousHunk => Some(-1),
            _ => None,
        }
    };
    ctx.input_mut(|input| {
        let at = input.events.iter().position(|event| way(event).is_some())?;
        way(&input.events.remove(at))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_hotkeys_model::{default_hotkeys_for, merge_keymap, HotkeyBinding};

    fn press(key: egui::Key, modifiers: egui::Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn mac_cmd(shift: bool) -> egui::Modifiers {
        egui::Modifiers {
            mac_cmd: true,
            command: true,
            shift,
            ..egui::Modifiers::NONE
        }
    }

    fn defaults(platform: HotkeyPlatform) -> Vec<HotkeyDefinition> {
        default_hotkeys_for(platform).to_vec()
    }

    /// Spec (`keymap.ts` scope `Commit`): Cmd+Enter commits and Cmd+Shift+Enter amends on macOS; a bare Enter, Ctrl+Enter (not the
    /// modifier of this platform) and other keys mean nothing.
    #[test]
    fn the_default_keys_commit_and_amend_on_a_mac() {
        let keymap = defaults(HotkeyPlatform::Mac);
        let p = HotkeyPlatform::Mac;
        assert_eq!(
            commit_key(&press(egui::Key::Enter, mac_cmd(false)), &keymap, p),
            Some(CommitKey::Commit)
        );
        assert_eq!(
            commit_key(&press(egui::Key::Enter, mac_cmd(true)), &keymap, p),
            Some(CommitKey::Amend)
        );
        assert_eq!(
            commit_key(&press(egui::Key::Enter, egui::Modifiers::NONE), &keymap, p),
            None
        );
        let ctrl = egui::Modifiers {
            ctrl: true,
            command: false,
            ..egui::Modifiers::NONE
        };
        assert_eq!(commit_key(&press(egui::Key::Enter, ctrl), &keymap, p), None);
        assert_eq!(commit_key(&press(egui::Key::A, mac_cmd(false)), &keymap, p), None);
    }

    /// Elsewhere the modifier is Ctrl.
    #[test]
    fn the_default_keys_use_ctrl_elsewhere() {
        let keymap = defaults(HotkeyPlatform::Other);
        let ctrl = |shift| egui::Modifiers {
            ctrl: true,
            command: true,
            shift,
            ..egui::Modifiers::NONE
        };
        let p = HotkeyPlatform::Other;
        assert_eq!(
            commit_key(&press(egui::Key::Enter, ctrl(false)), &keymap, p),
            Some(CommitKey::Commit)
        );
        assert_eq!(
            commit_key(&press(egui::Key::Enter, ctrl(true)), &keymap, p),
            Some(CommitKey::Amend)
        );
    }

    /// Spec ("rebindable on the Hotkeys page"): a rebound key works and the old one no longer does.
    #[test]
    fn a_rebound_key_replaces_the_default() {
        let rebound = HotkeyDefinition {
            scope: HotkeyScope::Commit,
            command: HotkeyCommand::CommitCurrent,
            binding: HotkeyBinding {
                key: "F5".to_owned(),
                mod_key: false,
                shift: false,
                alt: false,
                allow_in_text_fields: true,
            },
        };
        let keymap = merge_keymap(default_hotkeys_for(HotkeyPlatform::Mac), &[rebound]);
        let p = HotkeyPlatform::Mac;
        assert_eq!(
            commit_key(&press(egui::Key::F5, egui::Modifiers::NONE), &keymap, p),
            Some(CommitKey::Commit)
        );
        assert_eq!(
            commit_key(&press(egui::Key::Enter, mac_cmd(false)), &keymap, p),
            None
        );
        assert_eq!(
            commit_key(&press(egui::Key::Enter, mac_cmd(true)), &keymap, p),
            Some(CommitKey::Amend),
            "the other one is untouched"
        );
    }

    /// Spec (`handleMessageKey`: `event.preventDefault(); event.stopPropagation()`): a shortcut is taken out of the frame's input, so nothing
    /// after it (the box, another handler) reads it; the other events stay, and a frame without a shortcut loses nothing.
    #[test]
    fn a_shortcut_is_taken_out_of_the_frames_input() {
        let keymap = defaults(HotkeyPlatform::Mac);
        let run = |events: Vec<Event>| {
            let ctx = Context::default();
            let raw = egui::RawInput {
                events,
                ..egui::RawInput::default()
            };
            let (mut taken, mut left) = (None, Vec::new());
            let _ = ctx.run(raw, |ctx| {
                taken = take_commit_key(ctx, &keymap, HotkeyPlatform::Mac);
                left = ctx.input(|i| i.events.clone());
            });
            (taken, left)
        };
        let text = Event::Text("x".to_owned());
        let (taken, left) = run(vec![press(egui::Key::Enter, mac_cmd(true)), text.clone()]);
        assert_eq!(taken, Some(CommitKey::Amend));
        assert_eq!(left, vec![text.clone()], "only the shortcut was taken");
        let plain = press(egui::Key::Enter, egui::Modifiers::NONE);
        let (taken, left) = run(vec![plain.clone(), text.clone()]);
        assert_eq!(taken, None);
        assert_eq!(
            left,
            vec![plain, text],
            "nothing is taken when there is no shortcut"
        );
    }

    /// A key release and any other kind of event are not shortcuts.
    #[test]
    fn only_a_key_press_counts() {
        let keymap = defaults(HotkeyPlatform::Mac);
        let release = Event::Key {
            key: egui::Key::Enter,
            physical_key: Some(egui::Key::Enter),
            pressed: false,
            repeat: false,
            modifiers: mac_cmd(false),
        };
        assert_eq!(commit_key(&release, &keymap, HotkeyPlatform::Mac), None);
        assert_eq!(
            commit_key(&Event::Text("x".to_owned()), &keymap, HotkeyPlatform::Mac),
            None
        );
    }
}
