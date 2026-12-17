//! L1 library hotkeys-model: the hotkey commands, default keymaps for Windows/Linux and macOS, binding matching,
//! conflict checks and display text (architect §4.3 `features/hotkeys`). Ported: $SRC
//! packages/core/src/features/hotkeys/{commands,keymap}.ts, plus the stored-overrides codec of
//! `services/hotkey-service.ts`. Pure: no key events are read here, the UI hands them in as [`KeyInput`].

mod commands;
mod keymap;
mod stored;

pub use commands::{HotkeyCommand, HotkeyScope};
pub use keymap::{
    default_hotkeys, default_hotkeys_for, default_hotkeys_mac, find_binding, find_cross_scope_conflicts,
    find_keymap_conflicts, format_binding, is_reserved_mac_binding, matches_binding, merge_keymap,
    resolve_hotkey, resolve_hotkey_definition, set_hotkey_binding, to_electron_accelerator, HotkeyBinding,
    HotkeyDefinition, HotkeyPlatform, KeyInput,
};
pub use stored::{decode_stored_hotkeys, drop_default_entries, encode_stored_hotkeys, StoredHotkeys};
