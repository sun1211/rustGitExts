// Integration-test file: failing loudly is the intended behaviour, so the product-code lints against
// unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Differential test (P2-04): replays what the REAL `$SRC` app-menu code produced (`fixtures/menu/cases.json`, made by
//! `fixtures/menu/export.ts`): whole menu trees for both specs over four keymaps and random contexts, recent labels,
//! context derivation, separator tidying and the hotkey <-> app-command bridge.

use gx_git_model::RepoState;
use gx_hotkeys_model::{HotkeyBinding, HotkeyCommand, HotkeyDefinition, HotkeyScope};
use gx_menu_model::*;
use serde_json::Value;

fn load() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/menu/cases.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn flag(json: &Value, key: &str) -> bool {
    json.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn defs_of(json: &Value) -> Vec<HotkeyDefinition> {
    json.as_array()
        .unwrap()
        .iter()
        .map(|d| HotkeyDefinition {
            scope: HotkeyScope::parse(d["scope"].as_str().unwrap()).unwrap(),
            command: HotkeyCommand::parse(d["command"].as_str().unwrap()).unwrap(),
            binding: HotkeyBinding {
                key: d["binding"]["key"].as_str().unwrap().to_string(),
                mod_key: flag(&d["binding"], "mod"),
                shift: flag(&d["binding"], "shift"),
                alt: flag(&d["binding"], "alt"),
                allow_in_text_fields: flag(&d["binding"], "allowInTextFields"),
            },
        })
        .collect()
}

fn spec_of(name: &str) -> &'static MenuSpec {
    if name == "mac" {
        mac_menu_spec()
    } else {
        windows_menu_spec()
    }
}

#[test]
fn menu_differential_built_trees_equal_src() {
    let cases = load();
    let keymaps: Vec<Vec<HotkeyDefinition>> =
        cases["keymaps"].as_array().unwrap().iter().map(defs_of).collect();
    let (mut nodes, mut accelerators, mut checked) = (0usize, 0usize, 0usize);
    for case in cases["models"].as_array().unwrap() {
        let context: MenuContext = serde_json::from_value(case["context"].clone()).unwrap();
        let keymap = &keymaps[case["keymap"].as_u64().unwrap() as usize];
        let built = build_menu_model(spec_of(case["spec"].as_str().unwrap()), &context, keymap);
        let got = serde_json::to_value(&built).unwrap();
        assert_eq!(
            got, case["model"],
            "spec {} keymap {} context {}",
            case["spec"], case["keymap"], case["context"]
        );
        for node in flatten_model(&built) {
            nodes += 1;
            accelerators += usize::from(node.accelerator.is_some());
            checked += usize::from(node.checked.is_some());
        }
    }
    // The fixture must really exercise accelerators and checked state, not only empty menus.
    assert!(
        nodes > 3000 && accelerators > 200 && checked > 400,
        "{nodes} {accelerators} {checked}"
    );
}

#[test]
fn menu_differential_recent_labels_equal_src() {
    let cases = load();
    let labels = cases["labels"].as_array().unwrap();
    assert!(labels.len() >= 90);
    for case in labels {
        assert_eq!(
            recent_label(case["path"].as_str().unwrap()),
            case["label"].as_str().unwrap(),
            "{case}"
        );
    }
}

#[test]
fn menu_differential_derived_contexts_equal_src() {
    let cases = load();
    for case in cases["derives"].as_array().unwrap() {
        let input = &case["input"];
        let repo_state: Option<RepoState> = input
            .get("repoState")
            .map(|s| serde_json::from_value(s.clone()).unwrap());
        let columns = |v: &Value| MenuColumns {
            graph: flag(v, "graph"),
            author: flag(v, "author"),
            date: flag(v, "date"),
            id: flag(v, "id"),
        };
        let derived = derive_menu_context(&MenuContextInput {
            platform: serde_json::from_value(input["platform"].clone()).unwrap(),
            repo_state,
            has_repo: flag(input, "hasRepo"),
            is_detached: flag(input, "isDetached"),
            selected_count: input["selectedCount"].as_u64().unwrap() as u32,
            has_file_selected: flag(input, "hasFileSelected"),
            filter: MenuFilterInput {
                branches: serde_json::from_value(input["filter"]["branches"].clone()).unwrap(),
                show_reflog: flag(&input["filter"], "showReflog"),
                first_parent_only: flag(&input["filter"], "firstParentOnly"),
            },
            layout: MenuLayoutInput {
                show_left_panel: flag(&input["layout"], "showLeftPanel"),
                show_split_view: flag(&input["layout"], "showSplitView"),
                commit_info_position: serde_json::from_value(input["layout"]["commitInfoPosition"].clone())
                    .unwrap(),
                columns: columns(&input["layout"]["columns"]),
            },
            recents: input["recents"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| RecentSource {
                    path: r["path"].as_str().unwrap().to_string(),
                    is_favorite: flag(r, "isFavorite"),
                })
                .collect(),
            can_check_for_updates: flag(input, "canCheckForUpdates"),
            is_dev: flag(input, "isDev"),
            is_full_screen: flag(input, "isFullScreen"),
        });
        assert_eq!(
            serde_json::to_value(&derived).unwrap(),
            case["context"],
            "{input}"
        );
    }
}

#[test]
fn menu_differential_separator_tidying_equals_src() {
    let cases = load();
    for case in cases["tidies"].as_array().unwrap() {
        let nodes: Vec<MenuModelNode> = case["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| {
                let id = n["id"].as_str().unwrap();
                if n["kind"] == "separator" {
                    MenuModelNode::separator(id)
                } else {
                    let mut node = MenuModelNode::separator(id);
                    node.kind = NodeKind::Item;
                    node.label = id.to_string();
                    node.enabled = true;
                    node
                }
            })
            .collect();
        let ids: Vec<String> = tidy_separators(nodes).into_iter().map(|n| n.id).collect();
        let expected: Vec<String> = case["result"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        assert_eq!(ids, expected);
    }
}

#[test]
fn menu_differential_hotkey_bridge_equals_src() {
    let cases = load();
    let map = &cases["hotkeyMap"];
    // 1. hotkey command -> app command, for all 35 commands.
    let commands = map["commands"].as_array().unwrap();
    assert_eq!(commands.len(), HotkeyCommand::ALL.len());
    for case in commands {
        let command = HotkeyCommand::parse(case["command"].as_str().unwrap()).unwrap();
        assert_eq!(hotkey_to_app_command(command), case["app"].as_str(), "{case}");
    }
    // 2. The hotkey commands each spec shows in a menu.
    for case in map["menuCommands"].as_array().unwrap() {
        let mut got: Vec<&str> = menu_hotkey_commands(spec_of(case["spec"].as_str().unwrap()))
            .into_iter()
            .map(|c| c.as_str())
            .collect();
        got.sort_unstable();
        let expected: Vec<&str> = case["commands"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(got, expected, "{}", case["spec"]);
    }
    // 3. Which keymap definitions the native menu owns.
    let keymaps: Vec<Vec<HotkeyDefinition>> =
        cases["keymaps"].as_array().unwrap().iter().map(defs_of).collect();
    let mut owned = 0;
    for case in map["handled"].as_array().unwrap() {
        let keymap = &keymaps[case["keymap"].as_u64().unwrap() as usize];
        let menu_commands = menu_hotkey_commands(spec_of(case["spec"].as_str().unwrap()));
        let expected = case["flags"].as_array().unwrap();
        assert_eq!(expected.len(), keymap.len());
        for (definition, flag) in keymap.iter().zip(expected) {
            let got = is_handled_by_native_menu(definition, keymap, &menu_commands);
            assert_eq!(got, flag.as_bool().unwrap(), "{} {definition:?}", case["spec"]);
            owned += usize::from(got);
        }
    }
    assert!(owned > 40, "{owned}");
}
