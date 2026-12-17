// Integration-test file: failing loudly is the intended behaviour, so the product-code lints against
// unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Differential test (P2-03): replays what the REAL `$SRC` settings code produced (`fixtures/settings/cases.json`,
//! made by `fixtures/settings/export.ts`): the whole registry, decode + encode of 41 stored texts, and `readSetting`,
//! `buildSettingPatch` and the accessors for every setting over 37 settings objects.

use gx_settings_model::{
    build_setting_patch, decode_app_settings, default_app_settings, dock_badge_mode_of, encode_app_settings,
    encode_app_settings_known_only, get_all_setting_defs, interface_style_of, non_relative_dimming_of,
    notification_mode_of, read_setting, settings_pages, terminal_app_of, theme_appearance_of, DockBadgeMode,
    InterfaceStyle, NotificationMode, SettingDef, SettingValue, SettingsPageDef, ThemeAppearance, ThemeName,
};
use serde_json::{json, Map, Value};

fn load() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/settings/cases.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// A registry definition as the `$SRC` JSON (optional fields absent unless set).
fn def_json(def: &SettingDef) -> Value {
    let mut o = Map::new();
    o.insert("key".into(), json!(def.key));
    o.insert("label".into(), json!(def.label));
    o.insert("kind".into(), json!(def.kind.as_str()));
    o.insert("default".into(), def.default.to_json());
    if let Some(choices) = &def.choices {
        o.insert(
            "choices".into(),
            Value::Array(
                choices
                    .iter()
                    .map(|c| json!({"value": c.value, "label": c.label}))
                    .collect(),
            ),
        );
    }
    if let Some(min) = def.min {
        o.insert("min".into(), SettingValue::Number(min).to_json());
    }
    if let Some(max) = def.max {
        o.insert("max".into(), SettingValue::Number(max).to_json());
    }
    if let Some(hint) = &def.hint {
        o.insert("hint".into(), json!(hint));
    }
    if def.restart_required {
        o.insert("restartRequired".into(), json!(true));
    }
    if let Some(by) = &def.enabled_by {
        o.insert("enabledBy".into(), json!(by));
    }
    if let Some(path) = &def.path {
        o.insert("path".into(), json!(path));
    }
    if let Some(git_key) = &def.git_key {
        o.insert("gitKey".into(), json!(git_key));
    }
    if let Some(tool) = def.tool {
        o.insert("tool".into(), json!(format!("{tool:?}").to_lowercase()));
    }
    Value::Object(o)
}

fn page_json(page: &SettingsPageDef) -> Value {
    let mut o = Map::new();
    o.insert("id".into(), json!(page.id));
    o.insert("title".into(), json!(page.title));
    o.insert("kind".into(), json!(page.kind.as_str()));
    if let Some(icon) = &page.icon {
        o.insert("icon".into(), json!(icon));
    }
    if let Some(parent) = &page.parent {
        o.insert("parent".into(), json!(parent));
    }
    let groups: Vec<Value> = page
        .groups
        .iter()
        .map(|g| {
            let mut go = Map::new();
            if let Some(title) = &g.title {
                go.insert("title".into(), json!(title));
            }
            go.insert(
                "settings".into(),
                Value::Array(g.settings.iter().map(def_json).collect()),
            );
            Value::Object(go)
        })
        .collect();
    o.insert("groups".into(), Value::Array(groups));
    if let Some(intro) = &page.intro {
        o.insert("intro".into(), json!(intro));
    }
    if page.windows_only {
        o.insert("windowsOnly".into(), json!(true));
    }
    if page.instant_save {
        o.insert("instantSave".into(), json!(true));
    }
    if let Some(note) = &page.restart_note {
        o.insert("restartNote".into(), json!(note));
    }
    Value::Object(o)
}

#[test]
fn settings_differential_registry_equals_src() {
    let cases = load();
    let ours: Vec<Value> = settings_pages().iter().map(page_json).collect();
    assert_eq!(Value::Array(ours), cases["pages"]);
}

#[test]
fn settings_differential_decode_and_encode_equal_src() {
    let cases = load();
    assert_eq!(
        serde_json::from_str::<Value>(&encode_app_settings_known_only(&default_app_settings())).unwrap(),
        serde_json::from_str::<Value>(cases["defaults"].as_str().unwrap()).unwrap()
    );
    let (mut throws, mut valid) = (0, 0);
    for case in cases["decodes"].as_array().unwrap() {
        let text = case["text"].as_str();
        let expected = case["encoded"].as_str().unwrap();
        let got = decode_app_settings(text);
        if expected == "throws" {
            assert!(got.is_err(), "{text:?} should be an error");
            throws += 1;
            continue;
        }
        let settings = got.unwrap_or_else(|e| panic!("{text:?}: {e}"));
        let ours: Value = serde_json::from_str(&encode_app_settings_known_only(&settings)).unwrap();
        let theirs: Value = serde_json::from_str(expected).unwrap();
        assert_eq!(ours, theirs, "{text:?}");
        // The full encoding is the same plus whatever unknown keys the input had: decoding it again changes nothing.
        assert_eq!(
            decode_app_settings(Some(&encode_app_settings(&settings))).unwrap(),
            settings,
            "{text:?}"
        );
        valid += 1;
    }
    assert!(throws >= 4 && valid >= 35, "{throws} {valid}");
}

#[test]
fn settings_differential_reads_patches_and_accessors_equal_src() {
    let cases = load();
    let defs = get_all_setting_defs();
    let new_values: Vec<SettingValue> = cases["newValues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| SettingValue::from_json(v).unwrap())
        .collect();
    for case in cases["reads"].as_array().unwrap() {
        let text = case["settings"].as_str().unwrap();
        let settings = decode_app_settings(Some(text)).unwrap();
        for (index, def) in defs.iter().enumerate() {
            assert_eq!(
                read_setting(&settings, def).to_json(),
                case["reads"][index],
                "read {} for {text}",
                def.key
            );
            let patch = build_setting_patch(&settings, def, &new_values[index % new_values.len()]);
            assert_eq!(patch, case["patches"][index], "patch {} for {text}", def.key);
        }
        let g = &case["getters"];
        let style = match interface_style_of(&settings) {
            InterfaceStyle::Native => "native",
            InterfaceStyle::Classic => "classic",
        };
        let badge = match dock_badge_mode_of(&settings) {
            DockBadgeMode::Off => "off",
            DockBadgeMode::Changes => "changes",
            DockBadgeMode::AheadBehind => "aheadBehind",
        };
        let notifications = match notification_mode_of(&settings) {
            NotificationMode::Never => "never",
            NotificationMode::Inactive => "inactive",
            NotificationMode::Always => "always",
        };
        assert_eq!(style, g["interfaceStyle"], "{text}");
        assert_eq!(badge, g["dockBadge"], "{text}");
        assert_eq!(notifications, g["notifications"], "{text}");
        assert_eq!(
            terminal_app_of(&settings),
            g["terminalApp"].as_str().unwrap(),
            "{text}"
        );
        let dim = non_relative_dimming_of(Some(&settings));
        assert_eq!(
            json!({"graph": dim.graph, "text": dim.text}),
            g["dimming"],
            "{text}"
        );
    }
    let dim = non_relative_dimming_of(None);
    assert_eq!(
        json!({"graph": dim.graph, "text": dim.text}),
        cases["dimmingUndefined"]
    );
    for pair in cases["themeAppearance"].as_array().unwrap() {
        let theme = ThemeName::parse(pair[0].as_str().unwrap()).unwrap();
        let name = match theme_appearance_of(theme) {
            ThemeAppearance::System => "system",
            ThemeAppearance::Light => "light",
            ThemeAppearance::Dark => "dark",
        };
        assert_eq!(name, pair[1].as_str().unwrap());
    }
    assert!(cases["reads"].as_array().unwrap().len() >= 30);
}
