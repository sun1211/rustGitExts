// Integration-test file: failing loudly is the intended behaviour, so the product-code lints against
// unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Differential test (P2-06): replays what the REAL `$SRC` desktop code produced (`fixtures/desktop-model/cases.json`,
//! made by `fixtures/desktop-model/export.ts`): CLI verbs, external-tool config, `gitext://` links, notification and
//! update text, native dialog sanitising, window chrome and window-state fitting.

use gx_desktop_model::cli_verbs::*;
use gx_desktop_model::external_tools::*;
use gx_desktop_model::native_dialogs::*;
use gx_desktop_model::os_integration::*;
use gx_desktop_model::updates::*;
use gx_desktop_model::window_chrome::*;
use gx_git_model::PlatformName;
use gx_settings_model::{DockBadgeMode, InterfaceStyle};
use serde_json::{json, Value};

fn load() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/desktop-model/cases.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn text(json: &Value, key: &str) -> String {
    json[key].as_str().unwrap().to_owned()
}

fn opt(json: &Value, key: &str) -> Option<String> {
    json.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// Numbers compared as f64 (`1` and `1.0` are the same JS number).
fn canon(value: &Value) -> Value {
    match value {
        Value::Number(n) => json!(n.as_f64().unwrap()),
        Value::Array(items) => Value::Array(items.iter().map(canon).collect()),
        Value::Object(map) => Value::Object(map.iter().map(|(k, v)| (k.clone(), canon(v))).collect()),
        other => other.clone(),
    }
}

#[test]
fn cli_args_match_src() {
    let cases = load();
    for case in cases["cli"].as_array().unwrap() {
        let args: Vec<String> = case["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().to_owned())
            .collect();
        let result = serde_json::to_value(parse_cli_args(&args)).unwrap();
        // `path: undefined` is omitted by JSON on the `$SRC` side; the port writes `null`
        let mut expected = case["result"].clone();
        expected["path"] = expected.get("path").cloned().unwrap_or(Value::Null);
        assert_eq!(result, expected, "{args:?}");
    }
}

#[test]
fn external_tools_match_src() {
    let cases = load();
    for case in cases["toolCases"].as_array().unwrap() {
        let entries: Vec<(String, String)> = case["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| (text(e, "key"), text(e, "value")))
            .collect();
        let lookup = create_config_lookup(entries);
        let kind = if case["kind"] == "mergetool" {
            CustomToolKind::Mergetool
        } else {
            CustomToolKind::Difftool
        };
        let config = read_tool_config(kind, &lookup);
        let expected = &case["config"];
        assert_eq!(config.tool, opt(expected, "tool"), "{}", case["entries"]);
        let overrides: Vec<String> = expected["overrides"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o.as_str().unwrap().to_owned())
            .collect();
        assert_eq!(config.overrides, overrides, "{}", case["entries"]);
    }
    for case in cases["toolNames"].as_array().unwrap() {
        let path = text(case, "path");
        assert_eq!(tool_name_from_path(&path), text(case, "name"), "name {path:?}");
        assert_eq!(
            is_builtin_tool(&path),
            case["builtin"].as_bool().unwrap(),
            "builtin {path:?}"
        );
        assert_eq!(
            default_tool_command(CustomToolKind::Mergetool, &path),
            text(case, "merge")
        );
        assert_eq!(
            default_tool_command(CustomToolKind::Difftool, &path),
            text(case, "diff")
        );
    }
    for case in cases["builtins"].as_array().unwrap() {
        assert_eq!(
            is_builtin_tool(case["tool"].as_str().unwrap()),
            case["builtin"].as_bool().unwrap(),
            "{}",
            case["tool"]
        );
    }
}

#[test]
fn open_urls_terminals_and_paths_match_src() {
    let cases = load();
    let urls = cases["openUrls"].as_array().unwrap();
    assert!(urls.iter().any(|c| !c["result"].is_null()) && urls.iter().any(|c| c["result"].is_null()));
    for case in urls {
        let url = text(case, "url");
        let parsed =
            parse_open_url(&url).map(|request| json!({"path": request.path, "verb": request.verb.word()}));
        assert_eq!(parsed.unwrap_or(Value::Null), case["result"], "{url:?}");
    }
    for case in cases["absolutes"].as_array().unwrap() {
        assert_eq!(
            is_absolute_path(case["path"].as_str().unwrap()),
            case["absolute"].as_bool().unwrap(),
            "{}",
            case["path"]
        );
    }
    for case in cases["terminals"].as_array().unwrap() {
        let args =
            build_open_in_terminal_args(case["app"].as_str().unwrap(), case["directory"].as_str().unwrap());
        assert_eq!(
            args.map_or(Value::Null, |list| json!(list)),
            case["args"],
            "{} {}",
            case["app"],
            case["directory"]
        );
    }
}

#[test]
fn badges_titles_and_notifications_match_src() {
    let cases = load();
    for case in cases["badges"].as_array().unwrap() {
        let mode = match case["mode"].as_str().unwrap() {
            "changes" => DockBadgeMode::Changes,
            "aheadBehind" => DockBadgeMode::AheadBehind,
            _ => DockBadgeMode::Off,
        };
        let input = DockBadgeInput {
            changed_files: case["changed"].as_i64().unwrap(),
            ahead: case["ahead"].as_i64().unwrap(),
        };
        assert_eq!(dock_badge_text(mode, input), text(case, "text"), "{case}");
    }
    for case in cases["titles"].as_array().unwrap() {
        assert_eq!(
            window_title_for(case["repo"].as_str(), case["branch"].as_str()),
            text(case, "title"),
            "{case}"
        );
    }
    for case in cases["notifications"].as_array().unwrap() {
        let result = operation_notification(
            case["operation"].as_str().unwrap(),
            case["ok"].as_bool().unwrap(),
            case["repo"].as_str(),
        );
        assert_eq!(result.title, text(&case["text"], "title"));
        assert_eq!(result.body, text(&case["text"], "body"), "{case}");
    }
}

#[test]
fn update_rules_match_src() {
    let cases = load();
    for case in cases["weekly"].as_array().unwrap() {
        assert_eq!(
            is_weekly_check_due(case["last"].as_i64(), case["now"].as_i64().unwrap()),
            case["due"].as_bool().unwrap(),
            "{case}"
        );
    }
    for case in cases["errors"].as_array().unwrap() {
        assert_eq!(
            sanitize_update_error(case["message"].as_str().unwrap()),
            text(case, "clean"),
            "{:?}",
            case["message"]
        );
    }
    for case in cases["channels"].as_array().unwrap() {
        let channel = update_channel(case["rc"].as_bool().unwrap());
        assert_eq!(
            if channel == UpdateChannel::Rc {
                "rc"
            } else {
                "latest"
            },
            text(case, "channel")
        );
    }
    for case in cases["updates"].as_array().unwrap() {
        let status: UpdateStatus = serde_json::from_value(case["status"].clone()).unwrap();
        assert_eq!(
            describe_update_status(&status),
            text(case, "text"),
            "{}",
            case["status"]
        );
    }
}

#[test]
fn message_sheets_and_context_menus_match_src() {
    let cases = load();
    for case in cases["sheets"].as_array().unwrap() {
        let input = &case["input"];
        let planned = plan_message_sheet(&MessageSheetInput {
            title: text(input, "title"),
            message: text(input, "message"),
            ok_label: text(input, "okLabel"),
            cancel_label: opt(input, "cancelLabel"),
            hide_cancel: input.get("hideCancel") == Some(&Value::Bool(true)),
            danger: input.get("danger") == Some(&Value::Bool(true)),
            checkbox_label: opt(input, "checkboxLabel"),
        });
        assert_eq!(
            canon(&serde_json::to_value(&planned).unwrap()),
            canon(&case["plan"]),
            "{input}"
        );
    }
    let menus = cases["menus"].as_array().unwrap();
    assert!(menus
        .iter()
        .any(|c| c["result"].as_array().is_some_and(|items| items.len() > 3)));
    for case in menus {
        let cleaned = sanitize_context_menu(&case["input"]);
        assert_eq!(
            serde_json::to_value(&cleaned).unwrap(),
            case["result"],
            "{}",
            case["input"]
        );
    }
}

#[test]
fn window_chrome_and_state_match_src() {
    let cases = load();
    for case in cases["chromes"].as_array().unwrap() {
        let platform = match case["platform"].as_str().unwrap() {
            "mac" => PlatformName::Mac,
            "windows" => PlatformName::Windows,
            _ => PlatformName::Linux,
        };
        let style = if case["style"] == "native" {
            InterfaceStyle::Native
        } else {
            InterfaceStyle::Classic
        };
        let dark = case["dark"].as_bool().unwrap();
        // `undefined` fields are missing in the fixture and `null` in the port
        let normalise = |value: Value| -> Value {
            Value::Object(
                value
                    .as_object()
                    .unwrap()
                    .iter()
                    .filter(|(_, v)| !v.is_null())
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
            )
        };
        assert_eq!(
            normalise(serde_json::to_value(window_chrome(platform, style, dark)).unwrap()),
            normalise(case["main"].clone()),
            "{case}"
        );
        assert_eq!(
            normalise(serde_json::to_value(utility_window_chrome(platform, style, dark)).unwrap()),
            normalise(case["utility"].clone()),
            "{case}"
        );
    }
    let windows = cases["windows"].as_array().unwrap();
    assert!(windows.iter().any(|c| !c["state"].is_null()) && windows.iter().any(|c| c["state"].is_null()));
    for case in windows {
        let state = decode_window_state(case["text"].as_str());
        let value = state.map_or(Value::Null, |s| serde_json::to_value(s).unwrap());
        // Missing x/y in the fixture are `null` in the port
        let normalise = |value: Value| -> Value {
            if value.is_null() {
                value
            } else {
                canon(&Value::Object(
                    value
                        .as_object()
                        .unwrap()
                        .iter()
                        .filter(|(_, v)| !v.is_null())
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect(),
                ))
            }
        };
        assert_eq!(
            normalise(value),
            normalise(case["state"].clone()),
            "{:?}",
            case["text"]
        );
    }
    for case in cases["fits"].as_array().unwrap() {
        let saved = (!case["saved"].is_null()).then(|| SavedWindowState {
            x: case["saved"]["x"].as_f64(),
            y: case["saved"]["y"].as_f64(),
            width: case["saved"]["width"].as_f64().unwrap(),
            height: case["saved"]["height"].as_f64().unwrap(),
            is_maximized: false,
            is_full_screen: false,
        });
        let displays: Vec<DisplayArea> = case["displays"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| DisplayArea {
                x: d["x"].as_f64().unwrap(),
                y: d["y"].as_f64().unwrap(),
                width: d["width"].as_f64().unwrap(),
                height: d["height"].as_f64().unwrap(),
            })
            .collect();
        let bounds = serde_json::to_value(fit_window_state(saved, &displays)).unwrap();
        assert_eq!(canon(&bounds), canon(&case["bounds"]), "{case}");
    }
}
