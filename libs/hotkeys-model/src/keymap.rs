//! Default keymaps and binding-matching logic. Ported: $SRC `features/hotkeys/keymap.ts`. `mod_key` = Cmd on macOS,
//! Ctrl elsewhere (the same convention the original's `Mod` uses).

use crate::commands::{HotkeyCommand, HotkeyScope};
use std::collections::HashMap;
use std::sync::OnceLock;

/// One key chord. `key` is a DOM `KeyboardEvent.key` value; letters compare case-insensitively.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotkeyBinding {
    pub key: String,
    /// Cmd on macOS, Ctrl elsewhere (JSON name `mod`).
    pub mod_key: bool,
    pub shift: bool,
    pub alt: bool,
    /// Fire even while a text field has focus. Off by default: a modified key inside a text box usually means text
    /// editing (e.g. Cmd+Down = end of text), never an app command.
    pub allow_in_text_fields: bool,
}

impl HotkeyBinding {
    /// A binding for `key` with no modifiers.
    pub fn new(key: &str) -> Self {
        Self {
            key: key.to_string(),
            mod_key: false,
            shift: false,
            alt: false,
            allow_in_text_fields: false,
        }
    }
    /// With the mod modifier (Cmd on macOS, Ctrl elsewhere).
    pub fn with_mod(mut self) -> Self {
        self.mod_key = true;
        self
    }
    pub fn with_shift(mut self) -> Self {
        self.shift = true;
        self
    }
    pub fn with_alt(mut self) -> Self {
        self.alt = true;
        self
    }
    pub fn in_text_fields(mut self) -> Self {
        self.allow_in_text_fields = true;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotkeyDefinition {
    pub scope: HotkeyScope,
    pub command: HotkeyCommand,
    pub binding: HotkeyBinding,
}

/// A minimal `KeyboardEvent`-shaped input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyInput {
    pub key: String,
    pub ctrl_key: bool,
    pub meta_key: bool,
    pub shift_key: bool,
    pub alt_key: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyPlatform {
    Mac,
    Other,
}

fn def(scope: HotkeyScope, command: HotkeyCommand, binding: HotkeyBinding) -> HotkeyDefinition {
    HotkeyDefinition {
        scope,
        command,
        binding,
    }
}

fn build_default_hotkeys() -> Vec<HotkeyDefinition> {
    use HotkeyCommand as C;
    use HotkeyScope::{Browse, Commit, FileViewer, RevisionGrid};
    let b = HotkeyBinding::new;
    vec![
        def(Browse, C::Refresh, b("F5")),
        def(Browse, C::Fetch, b("F").with_mod().with_shift()),
        def(Browse, C::Pull, b("ArrowDown").with_mod()),
        def(Browse, C::Push, b("ArrowUp").with_mod()),
        def(Browse, C::CheckoutBranch, b(".").with_mod()),
        def(Browse, C::GoToCommit, b("G").with_mod()),
        def(Browse, C::GoToCurrentRevision, b("H").with_mod().with_shift()),
        def(Browse, C::FindInList, b("F").with_mod()),
        def(Browse, C::CommandLog, b("F12")),
        def(Browse, C::OpenRepository, b("O").with_mod()),
        def(Browse, C::FileExplorer, b("O").with_mod().with_shift()),
        def(Browse, C::Stash, b("S").with_mod().with_shift()),
        def(Browse, C::Commit, b("Enter").with_mod().in_text_fields()),
        def(Browse, C::OpenTools, b("T").with_mod().with_shift()),
        def(Browse, C::OpenSettings, b(",").with_mod()),
        def(RevisionGrid, C::CherryPick, b("C").with_mod().with_shift()),
        def(RevisionGrid, C::RevertCommit, b("R").with_mod().with_shift()),
        def(RevisionGrid, C::CheckoutRevision, b("K").with_mod().with_shift()),
        def(Commit, C::CommitCurrent, b("Enter").with_mod().in_text_fields()),
        def(
            Commit,
            C::AmendCommit,
            b("Enter").with_mod().with_shift().in_text_fields(),
        ),
        def(FileViewer, C::NextHunk, b("ArrowDown").with_alt()),
        def(FileViewer, C::PreviousHunk, b("ArrowUp").with_alt()),
    ]
}

fn build_default_hotkeys_mac() -> Vec<HotkeyDefinition> {
    use HotkeyCommand as C;
    use HotkeyScope::{Browse, Commit, FileViewer, RevisionGrid};
    let b = HotkeyBinding::new;
    vec![
        def(Browse, C::Refresh, b("R").with_mod()),
        def(Browse, C::Refresh, b("F5")),
        def(Browse, C::NewRepository, b("N").with_mod()),
        def(Browse, C::CloneRepository, b("N").with_mod().with_alt()),
        def(Browse, C::OpenRepository, b("O").with_mod()),
        def(Browse, C::CloseRepository, b("W").with_mod()),
        def(Browse, C::ShowDashboard, b("D").with_mod().with_shift()),
        def(Browse, C::OpenSettings, b(",").with_mod()),
        def(Browse, C::Commit, b("C").with_mod().with_alt()),
        def(Browse, C::Stash, b("S").with_mod().with_shift()),
        def(Browse, C::Fetch, b("F").with_mod().with_shift()),
        def(Browse, C::Pull, b("ArrowDown").with_mod().with_alt()),
        def(Browse, C::Push, b("ArrowUp").with_mod().with_alt()),
        def(Browse, C::NewBranch, b("B").with_mod().with_shift()),
        def(Browse, C::CheckoutBranch, b("B").with_mod().with_alt()),
        def(Browse, C::MergeBranch, b("M").with_mod().with_alt()),
        def(Browse, C::GoToCurrentRevision, b("H").with_mod().with_shift()),
        def(Browse, C::GoToCommit, b("G").with_mod().with_shift()),
        def(Browse, C::GoToParent, b("[").with_mod()),
        def(Browse, C::GoToChild, b("]").with_mod()),
        def(Browse, C::FindInList, b("F").with_mod()),
        def(Browse, C::FilterCommits, b("F").with_mod().with_alt()),
        def(Browse, C::ToggleSidebar, b("S").with_mod().with_alt()),
        def(Browse, C::ToggleDetails, b("J").with_mod().with_alt()),
        def(Browse, C::FileExplorer, b("R").with_mod().with_alt()),
        def(Browse, C::OpenTerminal, b("T").with_mod().with_alt()),
        def(Browse, C::CommandLog, b("L").with_mod().with_alt()),
        def(RevisionGrid, C::CherryPick, b("C").with_mod().with_shift()),
        def(RevisionGrid, C::RevertCommit, b("R").with_mod().with_shift()),
        def(RevisionGrid, C::CheckoutRevision, b("K").with_mod().with_shift()),
        def(Commit, C::CommitCurrent, b("Enter").with_mod().in_text_fields()),
        def(
            Commit,
            C::AmendCommit,
            b("Enter").with_mod().with_shift().in_text_fields(),
        ),
        def(FileViewer, C::NextHunk, b("ArrowDown").with_alt()),
        def(FileViewer, C::PreviousHunk, b("ArrowUp").with_alt()),
    ]
}

/// The default keymap for Windows/Linux, following the original's browse-window bindings where they are portable:
/// F5 refresh, Ctrl+Down pull, Ctrl+Up push, Ctrl+G go to commit, F12 command log, ... `mod` is Ctrl here.
pub fn default_hotkeys() -> &'static [HotkeyDefinition] {
    static KEYMAP: OnceLock<Vec<HotkeyDefinition>> = OnceLock::new();
    KEYMAP.get_or_init(build_default_hotkeys)
}

/// The macOS defaults (menu-spec.md §5). Native menu accelerators fire even inside text fields, so none of these has a
/// text-editing meaning. F5 stays as a second Refresh binding so muscle memory from other platforms keeps working.
pub fn default_hotkeys_mac() -> &'static [HotkeyDefinition] {
    static KEYMAP: OnceLock<Vec<HotkeyDefinition>> = OnceLock::new();
    KEYMAP.get_or_init(build_default_hotkeys_mac)
}

/// The default keymap for `platform`.
pub fn default_hotkeys_for(platform: HotkeyPlatform) -> &'static [HotkeyDefinition] {
    match platform {
        HotkeyPlatform::Mac => default_hotkeys_mac(),
        HotkeyPlatform::Other => default_hotkeys(),
    }
}

fn is_mod_pressed(event: &KeyInput, platform: HotkeyPlatform) -> bool {
    match platform {
        HotkeyPlatform::Mac => event.meta_key,
        HotkeyPlatform::Other => event.ctrl_key,
    }
}

/// True when `event` (on `platform`) satisfies `binding`: every modifier flag must match exactly, not just be a superset.
pub fn matches_binding(event: &KeyInput, binding: &HotkeyBinding, platform: HotkeyPlatform) -> bool {
    if event.key.to_uppercase() != binding.key.to_uppercase() {
        return false;
    }
    is_mod_pressed(event, platform) == binding.mod_key
        && event.shift_key == binding.shift
        && event.alt_key == binding.alt
}

/// The definition bound to `event` within `scope`, or `None`. The first match in `keymap` order wins.
pub fn resolve_hotkey_definition<'a>(
    event: &KeyInput,
    scope: HotkeyScope,
    platform: HotkeyPlatform,
    keymap: &'a [HotkeyDefinition],
) -> Option<&'a HotkeyDefinition> {
    keymap
        .iter()
        .filter(|d| d.scope == scope)
        .find(|d| matches_binding(event, &d.binding, platform))
}

/// The command bound to `event` within `scope`, or `None`.
pub fn resolve_hotkey(
    event: &KeyInput,
    scope: HotkeyScope,
    platform: HotkeyPlatform,
    keymap: &[HotkeyDefinition],
) -> Option<HotkeyCommand> {
    resolve_hotkey_definition(event, scope, platform, keymap).map(|d| d.command)
}

/// The chord reduced to what makes two bindings the same one: upper-cased key and the three modifiers.
fn binding_key(binding: &HotkeyBinding) -> (String, bool, bool, bool) {
    (
        binding.key.to_uppercase(),
        binding.mod_key,
        binding.shift,
        binding.alt,
    )
}

/// What identifies a binding for conflict checks: upper-cased key plus the three modifiers.
type BindingIdentity = (String, bool, bool, bool);

/// Bindings must be unique within a scope (architect §4.3). Returns the entries that collide with another entry of the
/// same scope: each collision contributes the earlier entry and then the later one.
pub fn find_keymap_conflicts(keymap: &[HotkeyDefinition]) -> Vec<HotkeyDefinition> {
    let mut seen_by_scope: HashMap<HotkeyScope, HashMap<BindingIdentity, &HotkeyDefinition>> = HashMap::new();
    let mut conflicts = Vec::new();
    for def in keymap {
        let seen = seen_by_scope.entry(def.scope).or_default();
        match seen.get(&binding_key(&def.binding)) {
            // 1. Another command already owns this chord in this scope: both are reported.
            Some(existing) if existing.command != def.command => {
                conflicts.push((*existing).clone());
                conflicts.push(def.clone());
            }
            // 2. The same command listed twice with one chord is not a conflict (and is not re-registered).
            Some(_) => {}
            None => {
                seen.insert(binding_key(&def.binding), def);
            }
        }
    }
    conflicts
}

/// Scopes whose commands can be triggered at the same moment: Browse is always active under the others, and
/// RevisionGrid/Commit/FileViewer are only active in their own window. So a binding reused between two of the narrow
/// scopes is fine, but one shared with Browse is a real collision. (Only RevisionGrid is checked, as in `$SRC`.)
pub fn find_cross_scope_conflicts(keymap: &[HotkeyDefinition]) -> Vec<HotkeyDefinition> {
    let mut conflicts = Vec::new();
    for def in keymap {
        if def.scope != HotkeyScope::RevisionGrid {
            continue;
        }
        let clash = keymap.iter().find(|other| {
            other.scope == HotkeyScope::Browse && binding_key(&other.binding) == binding_key(&def.binding)
        });
        if let Some(clash) = clash {
            conflicts.push(clash.clone());
            conflicts.push(def.clone());
        }
    }
    conflicts
}

/// Replaces the binding for one (scope, command), keeping every other entry; the new entry goes last.
pub fn set_hotkey_binding(
    keymap: &[HotkeyDefinition],
    scope: HotkeyScope,
    command: HotkeyCommand,
    binding: HotkeyBinding,
) -> Vec<HotkeyDefinition> {
    let mut next: Vec<HotkeyDefinition> = keymap
        .iter()
        .filter(|d| !(d.scope == scope && d.command == command))
        .cloned()
        .collect();
    next.push(HotkeyDefinition {
        scope,
        command,
        binding,
    });
    next
}

/// Applies user overrides on top of `defaults`: an override replaces every default entry for the same (scope, command).
pub fn merge_keymap(defaults: &[HotkeyDefinition], overrides: &[HotkeyDefinition]) -> Vec<HotkeyDefinition> {
    let overridden = |d: &HotkeyDefinition| {
        overrides
            .iter()
            .any(|o| o.scope == d.scope && o.command == d.command)
    };
    let mut merged: Vec<HotkeyDefinition> = defaults.iter().filter(|d| !overridden(d)).cloned().collect();
    merged.extend(overrides.iter().cloned());
    merged
}

/// The first binding for `command` in `scope`, used for menu accelerators and tooltips.
pub fn find_binding(
    keymap: &[HotkeyDefinition],
    scope: HotkeyScope,
    command: HotkeyCommand,
) -> Option<&HotkeyBinding> {
    keymap
        .iter()
        .find(|d| d.scope == scope && d.command == command)
        .map(|d| &d.binding)
}

/// The glyph macOS shows for a named key.
fn mac_key_glyph(key: &str) -> Option<&'static str> {
    Some(match key {
        "ArrowUp" => "↑",
        "ArrowDown" => "↓",
        "ArrowLeft" => "←",
        "ArrowRight" => "→",
        "Enter" => "⏎",
        "Escape" => "⎋",
        "Backspace" => "⌫",
        "Delete" => "⌦",
        "Tab" => "⇥",
        " " => "Space",
        _ => return None,
    })
}

/// The name Windows/Linux show for a named key.
fn other_key_name(key: &str) -> Option<&'static str> {
    Some(match key {
        "ArrowUp" => "Up",
        "ArrowDown" => "Down",
        "ArrowLeft" => "Left",
        "ArrowRight" => "Right",
        " " => "Space",
        _ => return None,
    })
}

/// JS `String.length === 1`: one UTF-16 code unit (so an astral character, two units, is not).
fn is_one_utf16_unit(text: &str) -> bool {
    text.encode_utf16().count() == 1
}

/// Display text for a binding: `⇧⌘G` on macOS (Apple's modifier order ⌃⌥⇧⌘, no separators) and `Ctrl+Shift+G`
/// elsewhere. Used by menus, tooltips and the Hotkeys settings page.
pub fn format_binding(binding: &HotkeyBinding, platform: HotkeyPlatform) -> String {
    match platform {
        HotkeyPlatform::Mac => {
            let key = mac_key_glyph(&binding.key).map_or_else(|| binding.key.to_uppercase(), str::to_string);
            format!(
                "{}{}{}{}",
                if binding.alt { "⌥" } else { "" },
                if binding.shift { "⇧" } else { "" },
                if binding.mod_key { "⌘" } else { "" },
                key
            )
        }
        HotkeyPlatform::Other => {
            let mut parts: Vec<String> = Vec::new();
            if binding.mod_key {
                parts.push("Ctrl".to_string());
            }
            if binding.alt {
                parts.push("Alt".to_string());
            }
            if binding.shift {
                parts.push("Shift".to_string());
            }
            let key = match other_key_name(&binding.key) {
                Some(name) => name.to_string(),
                None if is_one_utf16_unit(&binding.key) => binding.key.to_uppercase(),
                None => binding.key.clone(),
            };
            parts.push(key);
            parts.join("+")
        }
    }
}

/// `F` followed by one or two ASCII digits, case-insensitive (`/^F\d{1,2}$/i`).
fn is_function_key(key: &str) -> bool {
    let mut chars = key.chars();
    let first = chars.next();
    let digits: Vec<char> = chars.collect();
    first.is_some_and(|c| c.eq_ignore_ascii_case(&'f'))
        && (1..=2).contains(&digits.len())
        && digits.iter().all(char::is_ascii_digit)
}

/// Electron accelerator string (`Shift+CommandOrControl+G`) for a binding, or `None` when Electron cannot express the key.
pub fn to_electron_accelerator(binding: &HotkeyBinding) -> Option<String> {
    let named = match binding.key.as_str() {
        "ArrowUp" => Some("Up"),
        "ArrowDown" => Some("Down"),
        "ArrowLeft" => Some("Left"),
        "ArrowRight" => Some("Right"),
        "Enter" => Some("Return"),
        " " => Some("Space"),
        "Escape" => Some("Escape"),
        "Backspace" => Some("Backspace"),
        "Delete" => Some("Delete"),
        "Tab" => Some("Tab"),
        _ => None,
    };
    let key = match named {
        Some(name) => name.to_string(),
        None if is_function_key(&binding.key) => binding.key.to_uppercase(),
        None if is_one_utf16_unit(&binding.key) => binding.key.to_uppercase(),
        None => return None,
    };
    let mut parts: Vec<String> = Vec::new();
    if binding.mod_key {
        parts.push("CommandOrControl".to_string());
    }
    if binding.alt {
        parts.push("Alt".to_string());
    }
    if binding.shift {
        parts.push("Shift".to_string());
    }
    parts.push(key);
    Some(parts.join("+"))
}

/// True for macOS bindings that already mean something system-wide or while editing text; a native menu accelerator on
/// them would steal the key from text fields or from the OS.
pub fn is_reserved_mac_binding(binding: &HotkeyBinding) -> bool {
    let key = binding.key.to_uppercase();
    let (m, s, a) = (binding.mod_key, binding.shift, binding.alt);
    match key.as_str() {
        // ⌘A/⌘C/⌘V/⌘X (and ⌥⌘V paste-and-match-style) are text editing.
        "A" | "C" | "V" | "X" => m && !s && (!a || key == "V"),
        "Z" => m && !a,
        "H" => m && !s,
        "M" => m && !s && !a,
        "Q" => m && !a,
        // Arrow keys move the caret or scroll: only ⌥⌘+arrow is free.
        "ARROWUP" | "ARROWDOWN" | "ARROWLEFT" | "ARROWRIGHT" => !(m && a),
        "BACKSPACE" | "DELETE" => m || a,
        "." | "`" => m && !s && !a,
        " " | "TAB" => m || binding.key == " ",
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use HotkeyCommand as C;
    use HotkeyPlatform::{Mac, Other};
    use HotkeyScope::{Browse, Commit, RevisionGrid};

    fn key(k: &str) -> KeyInput {
        KeyInput {
            key: k.to_string(),
            ctrl_key: false,
            meta_key: false,
            shift_key: false,
            alt_key: false,
        }
    }

    // Ported: $SRC test/features/hotkeys/keymap.test.ts
    #[test]
    fn hotkeys_match_the_key_case_insensitively() {
        assert!(matches_binding(&key("F"), &HotkeyBinding::new("f"), Other));
    }

    #[test]
    fn hotkeys_use_ctrl_for_mod_on_other_platforms_and_meta_on_mac() {
        let bind = HotkeyBinding::new("s").with_mod();
        assert!(matches_binding(
            &KeyInput {
                ctrl_key: true,
                ..key("s")
            },
            &bind,
            Other
        ));
        assert!(matches_binding(
            &KeyInput {
                meta_key: true,
                ..key("s")
            },
            &bind,
            Mac
        ));
        assert!(!matches_binding(
            &KeyInput {
                ctrl_key: true,
                ..key("s")
            },
            &bind,
            Mac
        ));
    }

    #[test]
    fn hotkeys_require_every_modifier_flag_to_match_exactly() {
        assert!(!matches_binding(
            &key("s"),
            &HotkeyBinding::new("s").with_shift(),
            Other
        ));
        assert!(!matches_binding(
            &KeyInput {
                shift_key: true,
                ..key("s")
            },
            &HotkeyBinding::new("s"),
            Other
        ));
    }

    #[test]
    fn hotkeys_resolve_f5_to_refresh_in_browse_with_the_default_keymap() {
        assert_eq!(
            resolve_hotkey(&key("F5"), Browse, Other, default_hotkeys()),
            Some(C::Refresh)
        );
    }

    #[test]
    fn hotkeys_resolve_nothing_for_a_scope_the_key_is_not_bound_in() {
        assert_eq!(resolve_hotkey(&key("F5"), Commit, Other, default_hotkeys()), None);
    }

    #[test]
    fn hotkeys_respect_a_user_overridden_keymap() {
        let overridden = set_hotkey_binding(default_hotkeys(), Browse, C::Refresh, HotkeyBinding::new("F9"));
        assert_eq!(
            resolve_hotkey(&key("F9"), Browse, Other, &overridden),
            Some(C::Refresh)
        );
        assert_eq!(resolve_hotkey(&key("F5"), Browse, Other, &overridden), None);
    }

    #[test]
    fn hotkeys_the_default_keymap_has_no_conflicts() {
        assert!(find_keymap_conflicts(default_hotkeys()).is_empty());
    }

    #[test]
    fn hotkeys_flag_two_commands_in_one_scope_bound_to_the_same_keys() {
        let with_conflict = set_hotkey_binding(default_hotkeys(), Browse, C::Pull, HotkeyBinding::new("F5"));
        let mut names: Vec<&str> = find_keymap_conflicts(&with_conflict)
            .iter()
            .map(|d| d.command.as_str())
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["pull", "refresh"]);
    }

    #[test]
    fn hotkeys_do_not_flag_the_same_binding_reused_in_a_different_scope() {
        let reused = set_hotkey_binding(
            default_hotkeys(),
            Commit,
            C::CommitCurrent,
            HotkeyBinding::new("F5"),
        );
        assert!(find_keymap_conflicts(&reused).is_empty());
    }

    // Ported: $SRC test/features/hotkeys/platform-keymaps.test.ts
    #[test]
    fn hotkeys_default_keymaps_have_no_conflicts_inside_a_scope_or_across_browse_and_revision_grid() {
        for keymap in [default_hotkeys(), default_hotkeys_mac()] {
            assert!(find_keymap_conflicts(keymap).is_empty());
            assert!(find_cross_scope_conflicts(keymap).is_empty());
        }
    }

    #[test]
    fn hotkeys_mac_defaults_use_no_reserved_binding() {
        let reserved: Vec<&HotkeyDefinition> = default_hotkeys_mac()
            .iter()
            .filter(|d| d.scope != HotkeyScope::FileViewer && is_reserved_mac_binding(&d.binding))
            .collect();
        assert!(reserved.is_empty(), "{reserved:?}");
    }

    #[test]
    fn hotkeys_select_the_mac_map_only_for_mac() {
        assert!(std::ptr::eq(default_hotkeys_for(Mac), default_hotkeys_mac()));
        assert!(std::ptr::eq(default_hotkeys_for(Other), default_hotkeys()));
    }

    #[test]
    fn hotkeys_mac_keeps_f5_as_a_second_refresh_binding_with_cmd_r_first() {
        let refresh: Vec<&str> = default_hotkeys_mac()
            .iter()
            .filter(|d| d.command == C::Refresh)
            .map(|d| d.binding.key.as_str())
            .collect();
        assert_eq!(refresh, ["R", "F5"]);
        assert_eq!(
            find_binding(default_hotkeys_mac(), Browse, C::Refresh).map(|b| b.key.as_str()),
            Some("R")
        );
    }

    #[test]
    fn hotkeys_reserved_mac_bindings() {
        let b = HotkeyBinding::new;
        let cases = [
            (b("C").with_mod(), true),
            (b("V").with_mod(), true),
            (b("Z").with_mod().with_shift(), true),
            (b("ArrowDown").with_mod(), true),
            (b("ArrowLeft").with_alt(), true),
            (b(".").with_mod(), true),
            (b("Q").with_mod(), true),
            (b("ArrowDown").with_mod().with_alt(), false),
            (b("G").with_mod().with_shift(), false),
            (b("F5"), false),
            (b("C").with_mod().with_alt(), false),
        ];
        for (binding, expected) in cases {
            assert_eq!(is_reserved_mac_binding(&binding), expected, "{binding:?}");
        }
    }

    #[test]
    fn hotkeys_format_binding_writes_apples_modifier_order_on_mac() {
        let b = HotkeyBinding::new;
        assert_eq!(format_binding(&b("G").with_mod().with_shift(), Mac), "⇧⌘G");
        assert_eq!(format_binding(&b("ArrowDown").with_mod().with_alt(), Mac), "⌥⌘↓");
        assert_eq!(format_binding(&b("Enter").with_mod(), Mac), "⌘⏎");
        assert_eq!(format_binding(&b(",").with_mod(), Mac), "⌘,");
        assert_eq!(format_binding(&b("F5"), Mac), "F5");
    }

    #[test]
    fn hotkeys_format_binding_uses_ctrl_shift_key_elsewhere() {
        let b = HotkeyBinding::new;
        assert_eq!(
            format_binding(&b("G").with_mod().with_shift(), Other),
            "Ctrl+Shift+G"
        );
        assert_eq!(format_binding(&b("ArrowDown").with_mod(), Other), "Ctrl+Down");
        assert_eq!(format_binding(&b("F12"), Other), "F12");
    }

    #[test]
    fn hotkeys_electron_accelerator_maps_modifiers_and_keys() {
        let b = HotkeyBinding::new;
        assert_eq!(
            to_electron_accelerator(&b("G").with_mod().with_shift()).as_deref(),
            Some("CommandOrControl+Shift+G")
        );
        assert_eq!(
            to_electron_accelerator(&b("ArrowDown").with_mod().with_alt()).as_deref(),
            Some("CommandOrControl+Alt+Down")
        );
        assert_eq!(
            to_electron_accelerator(&b("Enter").with_mod()).as_deref(),
            Some("CommandOrControl+Return")
        );
        assert_eq!(to_electron_accelerator(&b("F5")).as_deref(), Some("F5"));
        assert_eq!(
            to_electron_accelerator(&b("[").with_mod()).as_deref(),
            Some("CommandOrControl+[")
        );
        assert_eq!(to_electron_accelerator(&b("Dead")), None);
    }

    #[test]
    fn hotkeys_merge_lets_an_override_replace_every_default_entry_of_the_same_command() {
        let overrides = [def(Browse, C::Refresh, HotkeyBinding::new("F9"))];
        let merged = merge_keymap(default_hotkeys_mac(), &overrides);
        let refresh: Vec<&str> = merged
            .iter()
            .filter(|d| d.command == C::Refresh)
            .map(|d| d.binding.key.as_str())
            .collect();
        assert_eq!(refresh, ["F9"]);
        assert_eq!(merged.len(), default_hotkeys_mac().len() - 1);
    }

    #[test]
    fn hotkeys_resolve_definition_returns_the_flags_too() {
        let event = KeyInput {
            ctrl_key: true,
            ..key("Enter")
        };
        let found = resolve_hotkey_definition(&event, Commit, Other, default_hotkeys());
        assert_eq!(found.map(|d| d.command), Some(C::CommitCurrent));
        assert_eq!(found.map(|d| d.binding.allow_in_text_fields), Some(true));
        let pull = default_hotkeys().iter().find(|d| d.command == C::Pull);
        assert_eq!(pull.map(|d| d.binding.allow_in_text_fields), Some(false));
    }

    // Edge (P2-04): the same chord twice in one scope; first match wins; non-BMP and non-ASCII keys.
    #[test]
    fn hotkeys_edge_duplicate_chord_first_match_wins_and_unicode_keys() {
        let dup = vec![
            def(Browse, C::Fetch, HotkeyBinding::new("X").with_mod()),
            def(Browse, C::Pull, HotkeyBinding::new("x").with_mod()),
            def(RevisionGrid, C::CherryPick, HotkeyBinding::new("X").with_mod()),
        ];
        // Same chord (case-insensitive) on two commands of one scope: both reported, earlier first.
        let conflicts: Vec<&str> = find_keymap_conflicts(&dup)
            .iter()
            .map(|d| d.command.as_str())
            .collect();
        assert_eq!(conflicts, ["fetch", "pull"]);
        // ... and the cross-scope check pairs the Browse entry found first with the RevisionGrid one.
        let cross: Vec<&str> = find_cross_scope_conflicts(&dup)
            .iter()
            .map(|d| d.command.as_str())
            .collect();
        assert_eq!(cross, ["fetch", "cherryPick"]);
        // The first listed entry wins at resolve time.
        let event = KeyInput {
            ctrl_key: true,
            ..key("x")
        };
        assert_eq!(resolve_hotkey(&event, Browse, Other, &dup), Some(C::Fetch));
        // A command listed twice with one chord is not a conflict.
        let same = vec![dup[0].clone(), dup[0].clone()];
        assert!(find_keymap_conflicts(&same).is_empty());
        // Non-ASCII: `ß` upper-cases to `SS` (JS and Rust agree); an astral key has no accelerator.
        assert!(matches_binding(&key("ß"), &HotkeyBinding::new("ss"), Other));
        assert_eq!(to_electron_accelerator(&HotkeyBinding::new("😀")), None);
        assert_eq!(
            format_binding(&HotkeyBinding::new("é").with_mod(), Other),
            "Ctrl+É"
        );
    }
}
