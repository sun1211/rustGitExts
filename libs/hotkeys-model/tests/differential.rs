// Integration-test file: failing loudly is the intended behaviour, so the product-code lints against
// unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Differential test (P2-04): replays what the REAL `$SRC` hotkey code produced (`fixtures/hotkeys/cases.json`, made by
//! `fixtures/hotkeys/export.ts`): both default keymaps, 480 bindings (display text, Electron accelerator, reserved), 7680
//! key resolutions, matching, conflict finders over 400 mutated keymaps, and the stored-overrides filter.

use gx_hotkeys_model::{
    decode_stored_hotkeys, default_hotkeys, default_hotkeys_for, default_hotkeys_mac, drop_default_entries,
    find_binding, find_cross_scope_conflicts, find_keymap_conflicts, format_binding, is_reserved_mac_binding,
    matches_binding, merge_keymap, resolve_hotkey, to_electron_accelerator, HotkeyBinding, HotkeyCommand,
    HotkeyDefinition, HotkeyPlatform, HotkeyScope, KeyInput,
};
use serde_json::Value;

fn load() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/hotkeys/cases.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn flag(object: &Value, key: &str) -> bool {
    object.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn binding_of(json: &Value) -> HotkeyBinding {
    HotkeyBinding {
        key: json["key"].as_str().unwrap().to_string(),
        mod_key: flag(json, "mod"),
        shift: flag(json, "shift"),
        alt: flag(json, "alt"),
        allow_in_text_fields: flag(json, "allowInTextFields"),
    }
}

fn def_of(json: &Value) -> HotkeyDefinition {
    HotkeyDefinition {
        scope: HotkeyScope::parse(json["scope"].as_str().unwrap()).unwrap(),
        command: HotkeyCommand::parse(json["command"].as_str().unwrap()).unwrap(),
        binding: binding_of(&json["binding"]),
    }
}

fn defs_of(json: &Value) -> Vec<HotkeyDefinition> {
    json.as_array().unwrap().iter().map(def_of).collect()
}

fn event_of(json: &Value) -> KeyInput {
    KeyInput {
        key: json["key"].as_str().unwrap().to_string(),
        ctrl_key: flag(json, "ctrlKey"),
        meta_key: flag(json, "metaKey"),
        shift_key: flag(json, "shiftKey"),
        alt_key: flag(json, "altKey"),
    }
}

fn platform_of(name: &str) -> HotkeyPlatform {
    if name == "mac" {
        HotkeyPlatform::Mac
    } else {
        HotkeyPlatform::Other
    }
}

#[test]
fn hotkeys_differential_default_keymaps_and_catalogue_equal_src() {
    let cases = load();
    assert_eq!(defs_of(&cases["keymaps"]["other"]), default_hotkeys());
    assert_eq!(defs_of(&cases["keymaps"]["mac"]), default_hotkeys_mac());
    let scopes: Vec<&str> = HotkeyScope::ALL.iter().map(|s| s.as_str()).collect();
    assert_eq!(
        scopes,
        cases["scopes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap())
            .collect::<Vec<_>>()
    );
    for scope in HotkeyScope::ALL {
        let expected: Vec<&str> = cases["commands"][scope.as_str()]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_str().unwrap())
            .collect();
        let ours: Vec<&str> = scope.commands().iter().map(|c| c.as_str()).collect();
        assert_eq!(ours, expected, "{}", scope.as_str());
    }
}

#[test]
fn hotkeys_differential_display_accelerator_and_reserved_equal_src() {
    let cases = load();
    for case in cases["bindings"].as_array().unwrap() {
        let binding = binding_of(&case["binding"]);
        assert_eq!(
            format_binding(&binding, HotkeyPlatform::Mac),
            case["mac"].as_str().unwrap(),
            "{binding:?}"
        );
        assert_eq!(
            format_binding(&binding, HotkeyPlatform::Other),
            case["other"].as_str().unwrap(),
            "{binding:?}"
        );
        assert_eq!(
            to_electron_accelerator(&binding).as_deref(),
            case["electron"].as_str(),
            "{binding:?}"
        );
        assert_eq!(
            is_reserved_mac_binding(&binding),
            case["reserved"].as_bool().unwrap(),
            "{binding:?}"
        );
    }
}

#[test]
fn hotkeys_differential_resolution_and_matching_equal_src() {
    let cases = load();
    let events: Vec<KeyInput> = cases["events"].as_array().unwrap().iter().map(event_of).collect();
    let mut resolved = 0;
    for case in cases["resolves"].as_array().unwrap() {
        let platform = platform_of(case["platform"].as_str().unwrap());
        let scope = HotkeyScope::parse(case["scope"].as_str().unwrap()).unwrap();
        let event = &events[usize::try_from(case["event"].as_u64().unwrap()).unwrap()];
        let got = resolve_hotkey(event, scope, platform, default_hotkeys_for(platform)).map(|c| c.as_str());
        assert_eq!(got, case["command"].as_str(), "{event:?} {scope:?} {platform:?}");
        resolved += usize::from(got.is_some());
    }
    // The fixture must really resolve keys (not just "nothing" everywhere).
    assert!(resolved > 100, "{resolved}");
    let bindings: Vec<HotkeyBinding> = cases["bindings"]
        .as_array()
        .unwrap()
        .iter()
        .take(40)
        .map(|c| binding_of(&c["binding"]))
        .collect();
    for (e, row) in cases["matches"].as_array().unwrap().iter().enumerate() {
        for (b, pair) in row.as_array().unwrap().iter().enumerate() {
            assert_eq!(
                matches_binding(&events[e], &bindings[b], HotkeyPlatform::Other),
                pair[0].as_bool().unwrap(),
                "{e} {b}"
            );
            assert_eq!(
                matches_binding(&events[e], &bindings[b], HotkeyPlatform::Mac),
                pair[1].as_bool().unwrap(),
                "{e} {b}"
            );
        }
    }
}

#[test]
fn hotkeys_differential_conflicts_merge_and_lookup_equal_src() {
    let cases = load();
    let (mut with_conflicts, mut with_cross) = (0, 0);
    for (index, case) in cases["conflictCases"].as_array().unwrap().iter().enumerate() {
        let keymap = defs_of(&case["keymap"]);
        let conflicts = find_keymap_conflicts(&keymap);
        assert_eq!(conflicts, defs_of(&case["conflicts"]), "conflicts {index}");
        let cross = find_cross_scope_conflicts(&keymap);
        assert_eq!(cross, defs_of(&case["crossScope"]), "cross {index}");
        with_conflicts += usize::from(!conflicts.is_empty());
        with_cross += usize::from(!cross.is_empty());
        for entry in case["firstBinding"].as_array().unwrap() {
            let scope = HotkeyScope::parse(entry[0].as_str().unwrap()).unwrap();
            let command = HotkeyCommand::parse(entry[1].as_str().unwrap()).unwrap();
            let expected = (!entry[2].is_null()).then(|| binding_of(&entry[2]));
            assert_eq!(
                find_binding(&keymap, scope, command).cloned(),
                expected,
                "{index} {scope:?} {command:?}"
            );
        }
    }
    // The fixture must produce both kinds of clash, or the finders are untested.
    assert!(
        with_conflicts > 5 && with_cross > 5,
        "{with_conflicts} {with_cross}"
    );
}

#[test]
fn hotkeys_differential_stored_overrides_filter_equals_src() {
    let cases = load();
    for case in cases["stored"].as_array().unwrap() {
        let text = case["text"].as_str();
        let overrides = drop_default_entries(&decode_stored_hotkeys(text).known);
        let keymap = merge_keymap(default_hotkeys(), &overrides);
        assert_eq!(keymap, defs_of(&case["keymap"]), "{text:?}");
    }
}

#[test]
fn hotkeys_differential_merge_equals_src() {
    let cases = load();
    for (index, case) in cases["conflictCases"].as_array().unwrap().iter().enumerate() {
        let merged = merge_keymap(default_hotkeys_mac(), &defs_of(&case["overrides"]));
        assert_eq!(merged, defs_of(&case["merged"]), "merge {index}");
    }
}
