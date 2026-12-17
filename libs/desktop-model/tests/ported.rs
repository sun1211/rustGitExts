//! Tests ported from `$SRC` `packages/core/test/features/{cli-verbs,external-tools,os-integration,updates,native-dialogs,
//! window-chrome}` plus edge cases the originals leave out.
// Test code asserts with unwrap/expect/panic: a failure must stop the test with a message.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_desktop_model::cli_verbs::*;
use gx_desktop_model::external_tools::*;
use gx_desktop_model::native_dialogs::*;
use gx_desktop_model::os_integration::*;
use gx_desktop_model::text::*;
use gx_desktop_model::updates::*;
use gx_desktop_model::window_chrome::*;
use gx_git_model::PlatformName;
use gx_settings_model::{DockBadgeMode, InterfaceStyle};
use serde_json::{json, Value};

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

// ---------------------------------------------------------------- cli verbs (6 ported)

#[test]
fn cli_parses_a_verb_with_a_path() {
    assert_eq!(
        parse_cli_args(&args(&["commit", "/repo/path"])),
        CliInvocation {
            verb: CliVerb::Commit,
            path: Some("/repo/path".into())
        }
    );
}

#[test]
fn cli_parses_a_verb_with_no_path() {
    assert_eq!(
        parse_cli_args(&args(&["settings"])),
        CliInvocation {
            verb: CliVerb::Settings,
            path: None
        }
    );
}

#[test]
fn cli_defaults_to_browse_for_a_bare_path() {
    assert_eq!(
        parse_cli_args(&args(&["/repo/path"])),
        CliInvocation {
            verb: CliVerb::Browse,
            path: Some("/repo/path".into())
        }
    );
}

#[test]
fn cli_defaults_to_browse_with_no_path_for_empty_args() {
    assert_eq!(
        parse_cli_args(&[]),
        CliInvocation {
            verb: CliVerb::Browse,
            path: None
        }
    );
}

#[test]
fn cli_skips_flags() {
    assert_eq!(
        parse_cli_args(&args(&["--no-sandbox", "push", "/repo/path"])),
        CliInvocation {
            verb: CliVerb::Push,
            path: Some("/repo/path".into())
        }
    );
}

#[test]
fn cli_does_not_mistake_an_unknown_word_for_a_verb() {
    assert_eq!(
        parse_cli_args(&args(&["bogus", "/repo/path"])),
        CliInvocation {
            verb: CliVerb::Browse,
            path: Some("bogus".into())
        }
    );
}

#[test]
fn cli_edge_verbs_are_exact_and_the_list_is_complete() {
    assert_eq!(parse_cli_args(&args(&["Commit"])).path.as_deref(), Some("Commit"));
    assert_eq!(
        CLI_VERBS.map(CliVerb::word),
        ["browse", "commit", "push", "pull", "fetch", "clone", "settings"]
    );
    // A lone "-" is a flag too, and a path may follow a verb after any number of flags
    assert_eq!(
        parse_cli_args(&args(&["-", "-x", "clone", "-y", "/dest"])),
        CliInvocation {
            verb: CliVerb::Clone,
            path: Some("/dest".into())
        }
    );
    // Only the first two positionals matter
    assert_eq!(
        parse_cli_args(&args(&["fetch", "/a", "/b"])).path.as_deref(),
        Some("/a")
    );
}

// ---------------------------------------------------------------- external tools (3 ported; the argv case lives with git-commands)

fn lookup(values: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    create_config_lookup(
        values
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
    )
}

#[test]
fn tools_difftool_falls_back_to_merge_tool() {
    assert_eq!(
        read_tool_config(CustomToolKind::Difftool, &lookup(&[("merge.tool", "meld")]))
            .tool
            .as_deref(),
        Some("meld")
    );
}

#[test]
fn tools_generic_keys_become_overrides_only_when_the_specific_key_is_absent() {
    let generic = read_tool_config(
        CustomToolKind::Difftool,
        &lookup(&[
            ("diff.tool", "t"),
            ("difftool.cmd", "run"),
            ("difftool.path", "/p"),
        ]),
    );
    assert_eq!(generic.overrides, ["difftool.t.path=/p", "difftool.t.cmd=run"]);
    let specific = read_tool_config(
        CustomToolKind::Difftool,
        &lookup(&[
            ("diff.tool", "t"),
            ("difftool.t.cmd", "own"),
            ("difftool.cmd", "run"),
        ]),
    );
    assert!(specific.overrides.is_empty());
}

#[test]
fn tools_name_a_custom_tool_after_its_executable_with_a_command_template() {
    assert_eq!(tool_name_from_path("/Apps/My Diff.exe"), "My-Diff");
    assert!(is_builtin_tool("meld"));
    assert!(!is_builtin_tool("my-diff"));
    assert_eq!(
        default_tool_command(CustomToolKind::Difftool, "/x/d"),
        "\"/x/d\" \"$LOCAL\" \"$REMOTE\""
    );
}

#[test]
fn tools_edge_mergetool_has_no_fallback_and_blank_values_count_as_absent() {
    assert_eq!(
        read_tool_config(CustomToolKind::Mergetool, &lookup(&[("diff.tool", "meld")])).tool,
        None
    );
    // A blank diff.tool falls back to merge.tool; values are trimmed
    assert_eq!(
        read_tool_config(
            CustomToolKind::Difftool,
            &lookup(&[("diff.tool", "  "), ("merge.tool", " kdiff3 ")])
        )
        .tool
        .as_deref(),
        Some("kdiff3")
    );
    // A blank generic value is no override; a blank specific value does not block one
    let config = read_tool_config(
        CustomToolKind::Mergetool,
        &lookup(&[
            ("merge.tool", "t"),
            ("mergetool.cmd", "  "),
            ("mergetool.path", "/p"),
            ("mergetool.t.path", "  "),
        ]),
    );
    assert_eq!(config.overrides, ["mergetool.t.path=/p"]);
}

#[test]
fn tools_edge_the_last_config_entry_wins_and_all_35_builtin_names_are_known() {
    let last = create_config_lookup(vec![("k".into(), "one".into()), ("k".into(), "two".into())]);
    assert_eq!(last("k").as_deref(), Some("two"));
    assert_eq!(last("missing"), None);
    for tool in [
        "vimdiff",
        "vimdiff1",
        "vimdiff2",
        "vimdiff3",
        "nvimdiff",
        "nvimdiff1",
        "nvimdiff2",
        "nvimdiff3",
        "gvimdiff",
        "gvimdiff1",
        "gvimdiff2",
        "gvimdiff3",
        "vscode",
        "bc",
        "bc3",
        "bc4",
        "emerge",
        "winmerge",
        "araxis",
        "opendiff",
        "kdiff3",
        "meld",
        "p4merge",
        "xxdiff",
        "tkdiff",
        "diffuse",
        "diffmerge",
        "ecmerge",
        "examdiff",
        "guiffy",
        "kompare",
        "tortoisemerge",
        "smerge",
        "codecompare",
        "deltawalker",
    ] {
        assert!(is_builtin_tool(tool), "{tool}");
    }
    assert!(!is_builtin_tool("Meld") && !is_builtin_tool("vimdiff4"));
}

#[test]
fn tools_edge_extension_stripping_is_single_and_case_insensitive() {
    assert_eq!(tool_name_from_path("x.exe.sh"), "x.exe");
    assert_eq!(tool_name_from_path("C:\\T\\Kdiff3.EXE"), "Kdiff3");
    assert_eq!(tool_name_from_path("a  b\tc.exe"), "a-b-c");
    assert_eq!(tool_name_from_path("noext"), "noext");
    assert_eq!(tool_name_from_path(".exe"), "");
    assert_eq!(tool_name_from_path("/x/"), "");
}

// ---------------------------------------------------------------- os integration (8 ported)

#[test]
fn os_absolute_paths() {
    for path in ["/Users/me/repo", "C:\\code\\repo", "\\\\server\\share"] {
        assert!(is_absolute_path(path), "{path}");
    }
    for path in ["repo", "../x", "", "/tmp/x\u{0}y"] {
        assert!(!is_absolute_path(path), "{path:?}");
    }
}

#[test]
fn os_open_url_parses_a_valid_link_defaulting_the_verb() {
    assert_eq!(
        parse_open_url("gitext://open?path=%2FUsers%2Fme%2Frepo"),
        Some(OpenUrlRequest {
            path: "/Users/me/repo".into(),
            verb: CliVerb::Browse
        })
    );
    assert_eq!(
        parse_open_url("gitext://open?path=%2Ftmp%2Fr&verb=commit"),
        Some(OpenUrlRequest {
            path: "/tmp/r".into(),
            verb: CliVerb::Commit
        })
    );
}

#[test]
fn os_open_url_rejects_bad_links() {
    for url in [
        "https://example.com/open?path=/tmp/x",
        "gitext://run?path=/tmp/x",
        "gitext://open",
        "gitext://open?path=relative/dir",
        "gitext://open?path=/tmp/x&verb=rm",
        "not a url",
    ] {
        assert_eq!(parse_open_url(url), None, "{url}");
    }
}

#[test]
fn os_terminal_args_for_an_app_name_or_an_app_bundle_path() {
    assert_eq!(
        build_open_in_terminal_args("iTerm", "/Users/me/my repo"),
        Some(args(&["-a", "iTerm", "/Users/me/my repo"]))
    );
    assert_eq!(
        build_open_in_terminal_args("/Applications/Warp.app", "/tmp/x"),
        Some(args(&["-a", "/Applications/Warp.app", "/tmp/x"]))
    );
}

#[test]
fn os_terminal_args_refuse_option_injection_non_apps_and_relative_directories() {
    assert_eq!(build_open_in_terminal_args("-n", "/tmp/x"), None);
    assert_eq!(build_open_in_terminal_args("/bin/sh", "/tmp/x"), None);
    assert_eq!(build_open_in_terminal_args("", "/tmp/x"), None);
    assert_eq!(build_open_in_terminal_args("Terminal", "relative"), None);
}

#[test]
fn os_dock_badge_shows_the_chosen_count_capped() {
    let input = DockBadgeInput {
        changed_files: 3,
        ahead: 9,
    };
    assert_eq!(dock_badge_text(DockBadgeMode::Changes, input), "3");
    assert_eq!(dock_badge_text(DockBadgeMode::AheadBehind, input), "9");
    assert_eq!(dock_badge_text(DockBadgeMode::Off, input), "");
    assert_eq!(
        dock_badge_text(
            DockBadgeMode::Changes,
            DockBadgeInput {
                changed_files: 0,
                ahead: 9
            }
        ),
        ""
    );
    assert_eq!(
        dock_badge_text(
            DockBadgeMode::Changes,
            DockBadgeInput {
                changed_files: 5000,
                ahead: 0
            }
        ),
        "999+"
    );
}

#[test]
fn os_window_title() {
    assert_eq!(
        window_title_for(Some("my-repo"), Some("main")),
        "my-repo \u{2014} main"
    );
    assert_eq!(window_title_for(Some("my-repo"), None), "my-repo");
    assert_eq!(window_title_for(None, None), "GitExt");
}

#[test]
fn os_notification_summarises_without_repository_content() {
    assert_eq!(
        operation_notification("Fetch", true, Some("repo")),
        NotificationText {
            title: "GitExt".into(),
            body: "Fetch finished in repo".into()
        }
    );
    assert_eq!(
        operation_notification("Push origin", false, None).body,
        "Push origin failed"
    );
}

#[test]
fn os_notification_never_leaks_a_url() {
    let text = operation_notification("Push https://user:secret@host/x.git", true, Some("repo"));
    assert!(!text.body.contains("secret") && !text.body.contains("https://"));
}

#[test]
fn os_edge_open_url_decoding_and_shape() {
    // '+' is not a space; a repeated key keeps the last value; extra '=' text is ignored; an empty pair is a harmless ""
    assert_eq!(
        parse_open_url("gitext://open?path=%2Fa%2Bb").unwrap().path,
        "/a+b"
    );
    assert_eq!(
        parse_open_url("gitext://open?path=/a&path=/b").unwrap().path,
        "/b"
    );
    assert_eq!(
        parse_open_url("gitext://open?path=/a=ignored&&x").unwrap().path,
        "/a"
    );
    // Multi-byte escapes decode; broken or overlong ones reject the link
    assert_eq!(
        parse_open_url("gitext://open?path=%2Ft%C3%A9%F0%9F%98%80")
            .unwrap()
            .path,
        "/té😀"
    );
    for bad in [
        "%C3",
        "%C3%28",
        "%C0%80",
        "%ED%A0%80",
        "%F8%80%80%80%80",
        "%2",
        "%zz",
        "%",
    ] {
        assert_eq!(
            parse_open_url(&format!("gitext://open?path=/a&x={bad}")),
            None,
            "{bad}"
        );
    }
    // A line terminator anywhere after the question mark fails the pattern, a different case of the scheme does too
    assert_eq!(parse_open_url("gitext://open?path=/a\n"), None);
    assert_eq!(parse_open_url("GITEXT://open?path=/a"), None);
    // An empty verb is not "browse"
    assert_eq!(parse_open_url("gitext://open?path=/a&verb="), None);
}

#[test]
fn os_edge_paths_drive_letters_and_controls() {
    assert!(is_absolute_path("c:/x") && is_absolute_path("C:\\"));
    assert!(
        !is_absolute_path("c:")
            && !is_absolute_path("c:x")
            && !is_absolute_path("1:\\x")
            && !is_absolute_path("\\x")
    );
    assert!(!is_absolute_path("/a\u{1f}b"));
    assert!(is_absolute_path("/a b"));
}

#[test]
fn os_edge_badge_titles_and_notification_text() {
    assert_eq!(
        dock_badge_text(
            DockBadgeMode::Changes,
            DockBadgeInput {
                changed_files: 999,
                ahead: 0
            }
        ),
        "999"
    );
    assert_eq!(
        dock_badge_text(
            DockBadgeMode::Changes,
            DockBadgeInput {
                changed_files: 1000,
                ahead: 0
            }
        ),
        "999+"
    );
    assert_eq!(
        dock_badge_text(
            DockBadgeMode::AheadBehind,
            DockBadgeInput {
                changed_files: 5,
                ahead: -4
            }
        ),
        ""
    );
    assert_eq!(window_title_for(Some(""), Some("main")), "GitExt");
    assert_eq!(window_title_for(Some("r"), Some("")), "r");
    // Blank operation text falls back; URL words anywhere become an ellipsis; the repo name is cleaned too
    assert_eq!(
        operation_notification("   ", true, None).body,
        "Operation finished"
    );
    assert_eq!(
        operation_notification("see ftp://x/y now", false, Some("https://u:p@h/r")).body,
        "see \u{2026} now failed in \u{2026}"
    );
    assert_eq!(operation_notification("x", true, Some("")).body, "x finished");
}

#[test]
fn os_edge_terminal_app_names_are_trimmed_with_javascript_rules() {
    assert_eq!(
        build_open_in_terminal_args("\u{feff}iTerm\u{a0}", "/d"),
        Some(args(&["-a", "iTerm", "/d"]))
    );
    // U+0085 is not white space to JS, so it stays and the name is used as it is
    assert_eq!(
        build_open_in_terminal_args("\u{85}iTerm", "/d"),
        Some(args(&["-a", "\u{85}iTerm", "/d"]))
    );
    assert_eq!(build_open_in_terminal_args("/x.APP", "/d"), None);
    assert_eq!(build_open_in_terminal_args("a\u{1}b", "/d"), None);
}

// ---------------------------------------------------------------- updates (6 ported)

#[test]
fn updates_channel_follows_rc_only_when_opted_in() {
    assert_eq!(update_channel(false), UpdateChannel::Latest);
    assert_eq!(update_channel(true), UpdateChannel::Rc);
}

#[test]
fn updates_weekly_check_due_rules() {
    let now = 10 * WEEK_MS;
    assert!(is_weekly_check_due(None, now));
    assert!(is_weekly_check_due(Some(now - WEEK_MS), now));
    assert!(!is_weekly_check_due(Some(now - WEEK_MS + 1), now));
    assert!(is_weekly_check_due(Some(now + 1000), now));
}

#[test]
fn updates_errors_lose_urls_and_are_bounded() {
    assert_eq!(
        sanitize_update_error("Cannot fetch https://user:tok@example.com/feed.yml: 404"),
        "Cannot fetch the update server 404"
    );
    assert_eq!(sanitize_update_error("   "), "The update check failed.");
    assert_eq!(sanitize_update_error(&"x".repeat(1000)).len(), 300);
}

#[test]
fn updates_describe_each_state() {
    assert!(describe_update_status(&UpdateStatus::UpToDate {
        current: "1.2.0".into()
    })
    .contains("up to date"));
    assert!(describe_update_status(&UpdateStatus::Available {
        version: "1.3.0".into(),
        notes: None
    })
    .contains("1.3.0"));
    assert_eq!(
        describe_update_status(&UpdateStatus::Downloading { percent: 41.6 }),
        "Downloading\u{2026} 42%"
    );
    assert!(describe_update_status(&UpdateStatus::Ready {
        version: "1.3.0".into()
    })
    .contains("Restart"));
    assert_eq!(
        describe_update_status(&UpdateStatus::Unavailable {
            reason: "Updates are not configured.".into()
        }),
        "Updates are not configured."
    );
}

#[test]
fn updates_edge_remaining_states_and_rounding_like_math_round() {
    assert_eq!(describe_update_status(&UpdateStatus::Idle), "");
    assert_eq!(
        describe_update_status(&UpdateStatus::Checking),
        "Checking for updates\u{2026}"
    );
    assert_eq!(
        describe_update_status(&UpdateStatus::Error {
            message: "boom".into()
        }),
        "boom"
    );
    // JS rounds halves up: 2.5 -> 3 but -2.5 -> -2, and -0.5 prints "0"
    for (percent, shown) in [
        (2.5, "3"),
        (-2.5, "-2"),
        (-0.5, "0"),
        (0.49999999999999994, "0"),
        (99.5, "100"),
        (1e21, "1e+21"),
    ] {
        assert_eq!(
            describe_update_status(&UpdateStatus::Downloading { percent }),
            format!("Downloading\u{2026} {shown}%")
        );
    }
}

#[test]
fn updates_edge_error_text_is_cleaned_by_javascript_rules() {
    assert_eq!(sanitize_update_error("a\n\n b\t\tc"), "a b c");
    assert_eq!(
        sanitize_update_error("http://a http://b"),
        "the update server the update server"
    );
    assert_eq!(sanitize_update_error("\u{feff}\u{a0}x\u{a0}\u{feff}"), "x");
    // U+0085 is not white space to JS: it stays inside the word
    assert_eq!(sanitize_update_error("a\u{85}b"), "a\u{85}b");
    // DEVIATION: a cut inside a surrogate pair drops the whole pair (JS keeps a lone half)
    let text = format!("{}{}", "é".repeat(299), "😀😀");
    assert_eq!(sanitize_update_error(&text), "é".repeat(299));
    assert_eq!(sanitize_update_error(&"😀".repeat(200)), "😀".repeat(150));
}

#[test]
fn updates_status_wire_format_uses_a_kind_tag() {
    let status: UpdateStatus = serde_json::from_value(json!({"kind": "none", "current": "1.2.0"})).unwrap();
    assert_eq!(
        status,
        UpdateStatus::UpToDate {
            current: "1.2.0".into()
        }
    );
    assert_eq!(
        serde_json::to_value(UpdateStatus::Checking).unwrap(),
        json!({"kind": "checking"})
    );
}

// ---------------------------------------------------------------- native dialogs (6 ported)

fn sheet(title: &str, ok: &str) -> MessageSheetInput {
    MessageSheetInput {
        title: title.into(),
        message: "m".into(),
        ok_label: ok.into(),
        ..MessageSheetInput::default()
    }
}

#[test]
fn dialogs_normal_confirmation_puts_ok_first() {
    let plan = plan_message_sheet(&sheet("Reset?", "Reset"));
    assert_eq!(plan.options.buttons, ["Reset", "Cancel"]);
    assert_eq!(
        (
            plan.options.default_id,
            plan.options.cancel_id,
            plan.confirm_index
        ),
        (0, 1, 0)
    );
    assert_eq!(plan.options.sheet_type, MessageSheetType::Question);
}

#[test]
fn dialogs_destructive_action_makes_cancel_the_default() {
    let plan = plan_message_sheet(&MessageSheetInput {
        danger: true,
        ..sheet("Delete?", "Delete")
    });
    assert_eq!(plan.options.buttons, ["Cancel", "Delete"]);
    assert_eq!(
        (
            plan.options.default_id,
            plan.options.cancel_id,
            plan.confirm_index
        ),
        (0, 0, 1)
    );
    assert_eq!(plan.options.sheet_type, MessageSheetType::Warning);
}

#[test]
fn dialogs_alert_has_a_single_button_and_carries_the_checkbox() {
    let plan = plan_message_sheet(&MessageSheetInput {
        hide_cancel: true,
        checkbox_label: Some("Do not ask again".into()),
        ..sheet("Done", "OK")
    });
    assert_eq!(plan.options.buttons, ["OK"]);
    assert_eq!(plan.options.checkbox_label.as_deref(), Some("Do not ask again"));
}

#[test]
fn dialogs_menu_keeps_well_formed_items_submenus_separators_and_flags() {
    let result = sanitize_context_menu(&json!([
        {"id": "a", "label": "A", "checked": true, "type": "checkbox"},
        {"id": "s", "type": "separator"},
        {"id": "sub", "label": "Sub", "children": [{"id": "b", "label": "B", "enabled": false}]},
    ]));
    assert_eq!(
        serde_json::to_value(result).unwrap(),
        json!([
            {"id": "a", "label": "A", "enabled": true, "checked": true, "type": "checkbox"},
            {"id": "s", "type": "separator"},
            {"id": "sub", "label": "Sub", "enabled": true, "children": [{"id": "b", "label": "B", "enabled": false}]},
        ])
    );
}

#[test]
fn dialogs_menu_drops_malformed_input() {
    assert!(sanitize_context_menu(&json!("x")).is_empty());
    assert!(sanitize_context_menu(&json!([null, 3, {"label": "no id"}, {"id": 5}])).is_empty());
}

#[test]
fn dialogs_menu_bounds_depth_size_and_label_length() {
    let mut deep = json!([{"id": "leaf", "label": "leaf"}]);
    for i in 0..20 {
        deep = json!([{"id": format!("n{i}"), "label": "n", "children": deep}]);
    }
    assert!(!serde_json::to_string(&sanitize_context_menu(&deep))
        .unwrap()
        .contains("leaf"));
    let many: Vec<Value> = (0..1000)
        .map(|i| json!({"id": format!("i{i}"), "label": "x"}))
        .collect();
    assert_eq!(sanitize_context_menu(&Value::Array(many)).len(), 400);
    let long = sanitize_context_menu(&json!([{"id": "a", "label": "x".repeat(5000)}]));
    assert_eq!(long[0].label.as_ref().unwrap().len(), 400);
}

#[test]
fn dialogs_edge_a_cut_label_never_splits_a_surrogate_pair_and_depth_limit_is_exact() {
    // DEVIATION: 399 letters + an emoji would be cut after its high half by JS; the port drops the whole emoji
    let label = format!("{}😀", "a".repeat(399));
    let cleaned = sanitize_context_menu(&json!([{"id": "a", "label": label}]));
    assert_eq!(cleaned[0].label.as_deref(), Some("a".repeat(399).as_str()));
    // Seven nested lists are kept (depth 0..=6); an eighth is dropped
    let mut exact = json!([{"id": "leaf"}]);
    for i in 0..6 {
        exact = json!([{"id": format!("n{i}"), "children": exact}]);
    }
    assert!(serde_json::to_string(&sanitize_context_menu(&exact))
        .unwrap()
        .contains("leaf"));
    let over = json!([{"id": "top", "children": exact}]);
    assert!(!serde_json::to_string(&sanitize_context_menu(&over))
        .unwrap()
        .contains("leaf"));
}

#[test]
fn dialogs_edge_children_and_flags_follow_the_source_rules() {
    let cleaned = sanitize_context_menu(&json!([
        {"id": "a", "children": null},
        {"id": "b", "children": "x", "enabled": "no", "checked": 1, "type": "bogus"},
        {"id": "c", "type": "normal", "key": "k", "label": 5},
    ]));
    let value = serde_json::to_value(cleaned).unwrap();
    // A present but non-list `children` is an empty submenu; only `false` disables; only `true` checks; "normal" is not kept
    assert_eq!(value[0]["children"], json!([]));
    assert_eq!(
        value[1],
        json!({"id": "b", "label": "", "enabled": true, "children": []})
    );
    assert_eq!(
        value[2],
        json!({"id": "c", "key": "k", "label": "", "enabled": true})
    );
    // Invalid items do not use up the budget: 400 valid items after 1000 invalid ones all survive
    let mut mixed: Vec<Value> = vec![json!(null); 1000];
    mixed.extend((0..400).map(|i| json!({"id": format!("i{i}")})));
    assert_eq!(sanitize_context_menu(&Value::Array(mixed)).len(), 400);
    // The budget is shared with submenus: 30 groups of 30 children (930 items) are cut at exactly 400 ids
    let groups: Vec<Value> = (0..30).map(|i| json!({"id": format!("g{i}"), "children": (0..30).map(|j| json!({"id": format!("g{i}-{j}")})).collect::<Vec<_>>()})).collect();
    let total = serde_json::to_string(&sanitize_context_menu(&Value::Array(groups)))
        .unwrap()
        .matches("\"id\"")
        .count();
    assert_eq!(total, 400);
}

// ---------------------------------------------------------------- window chrome (10 ported)

const DISPLAY: DisplayArea = DisplayArea {
    x: 0.0,
    y: 0.0,
    width: 1920.0,
    height: 1080.0,
};

fn saved() -> SavedWindowState {
    SavedWindowState {
        x: Some(100.0),
        y: Some(100.0),
        width: 1000.0,
        height: 700.0,
        is_maximized: false,
        is_full_screen: false,
    }
}

fn bounds(x: Option<f64>, y: Option<f64>, width: f64, height: f64) -> WindowBounds {
    WindowBounds { x, y, width, height }
}

#[test]
fn chrome_native_mac_uses_inset_title_bar_traffic_lights_and_vibrancy() {
    let chrome = window_chrome(PlatformName::Mac, InterfaceStyle::Native, false);
    assert_eq!(chrome.title_bar_style, TitleBarStyle::HiddenInset);
    assert_eq!(
        chrome.traffic_light_position,
        Some(TrafficLightPosition { x: 16, y: 18 })
    );
    assert_eq!(chrome.vibrancy, Some("sidebar"));
    assert_eq!(chrome.background_color, "#00000000");
    assert!(chrome.min_width >= 900);
}

#[test]
fn chrome_everything_else_keeps_the_default_frame() {
    for (platform, style) in [
        (PlatformName::Mac, InterfaceStyle::Classic),
        (PlatformName::Windows, InterfaceStyle::Native),
        (PlatformName::Linux, InterfaceStyle::Native),
    ] {
        let chrome = window_chrome(platform, style, true);
        assert_eq!(chrome.title_bar_style, TitleBarStyle::Default);
        assert_eq!((chrome.vibrancy, chrome.traffic_light_position), (None, None));
    }
}

#[test]
fn chrome_paints_a_solid_background_matching_the_appearance() {
    assert_eq!(
        window_chrome(PlatformName::Windows, InterfaceStyle::Classic, true).background_color,
        "#1e1e1e"
    );
    assert_eq!(
        window_chrome(PlatformName::Windows, InterfaceStyle::Classic, false).background_color,
        "#ffffff"
    );
}

#[test]
fn chrome_utility_window_has_its_own_shorter_traffic_light_gutter_and_no_vibrancy() {
    let chrome = utility_window_chrome(PlatformName::Mac, InterfaceStyle::Native, false);
    assert_eq!(chrome.title_bar_style, TitleBarStyle::HiddenInset);
    assert_eq!(
        chrome.traffic_light_position,
        Some(TrafficLightPosition { x: 12, y: 10 })
    );
    assert_eq!((chrome.vibrancy, chrome.background_color), (None, "#ffffff"));
}

#[test]
fn chrome_utility_window_background_follows_the_appearance() {
    assert_eq!(
        utility_window_chrome(PlatformName::Mac, InterfaceStyle::Native, true).background_color,
        "#1e1e1e"
    );
    assert_eq!(
        utility_window_chrome(PlatformName::Mac, InterfaceStyle::Native, false).background_color,
        "#ffffff"
    );
}

#[test]
fn chrome_utility_window_keeps_the_default_frame_elsewhere() {
    for (platform, style) in [
        (PlatformName::Mac, InterfaceStyle::Classic),
        (PlatformName::Windows, InterfaceStyle::Native),
        (PlatformName::Linux, InterfaceStyle::Native),
    ] {
        let chrome = utility_window_chrome(platform, style, false);
        assert_eq!(
            (chrome.title_bar_style, chrome.traffic_light_position),
            (TitleBarStyle::Default, None)
        );
    }
}

#[test]
fn chrome_decodes_a_valid_window_state_and_rejects_garbage() {
    let state = decode_window_state(Some(
        r#"{"x":10,"y":20,"width":1000,"height":700,"isMaximized":false,"isFullScreen":true}"#,
    ))
    .unwrap();
    assert_eq!(
        state,
        SavedWindowState {
            x: Some(10.0),
            y: Some(20.0),
            width: 1000.0,
            height: 700.0,
            is_maximized: false,
            is_full_screen: true
        }
    );
    assert_eq!(decode_window_state(Some("not json")), None);
    assert_eq!(decode_window_state(Some(r#"{"width":10,"height":10}"#)), None);
    assert_eq!(decode_window_state(None), None);
}

#[test]
fn chrome_fit_defaults_when_nothing_was_saved_and_keeps_a_visible_position() {
    assert_eq!(
        fit_window_state(None, &[DISPLAY]),
        bounds(None, None, 1280.0, 800.0)
    );
    assert_eq!(
        fit_window_state(Some(saved()), &[DISPLAY]),
        bounds(Some(100.0), Some(100.0), 1000.0, 700.0)
    );
}

#[test]
fn chrome_fit_drops_a_position_on_an_unplugged_display_and_keeps_a_mostly_visible_one() {
    assert_eq!(
        fit_window_state(
            Some(SavedWindowState {
                x: Some(3000.0),
                y: Some(200.0),
                ..saved()
            }),
            &[DISPLAY]
        ),
        bounds(None, None, 1000.0, 700.0)
    );
    assert_eq!(
        fit_window_state(
            Some(SavedWindowState {
                x: Some(1200.0),
                ..saved()
            }),
            &[DISPLAY]
        ),
        bounds(Some(1200.0), Some(100.0), 1000.0, 700.0)
    );
    assert_eq!(
        fit_window_state(
            Some(SavedWindowState {
                x: Some(1800.0),
                ..saved()
            }),
            &[DISPLAY]
        ),
        bounds(None, None, 1000.0, 700.0)
    );
}

#[test]
fn chrome_fit_clamps_the_size_to_the_largest_display() {
    assert_eq!(
        fit_window_state(
            Some(SavedWindowState {
                width: 4000.0,
                height: 3000.0,
                ..saved()
            }),
            &[DISPLAY]
        ),
        bounds(Some(100.0), Some(100.0), 1920.0, 1080.0)
    );
}

#[test]
fn chrome_edge_window_state_limits_and_missing_displays() {
    // 199 is too small, 200 is fine; a position needs both x and y; flags need exactly `true`
    assert_eq!(decode_window_state(Some(r#"{"width":199,"height":300}"#)), None);
    let state = decode_window_state(Some(
        r#"{"width":200,"height":200,"x":5,"y":"6","isMaximized":"true"}"#,
    ))
    .unwrap();
    assert_eq!((state.x, state.y, state.is_maximized), (Some(5.0), None, false));
    for text in ["null", "5", "\"x\"", "[]", "{}"] {
        assert_eq!(decode_window_state(Some(text)), None, "{text}");
    }
    // Without any display the size is kept and the position is dropped
    assert_eq!(
        fit_window_state(Some(saved()), &[]),
        bounds(None, None, 1000.0, 700.0)
    );
    // Exactly a third visible counts; the largest display (by area) decides the clamp
    let small = DisplayArea {
        x: 0.0,
        y: 0.0,
        width: 800.0,
        height: 600.0,
    };
    assert_eq!(
        fit_window_state(
            Some(SavedWindowState {
                width: 1000.0,
                height: 700.0,
                x: Some(0.0),
                y: Some(0.0),
                ..saved()
            }),
            &[small, DISPLAY]
        ),
        bounds(Some(0.0), Some(0.0), 1000.0, 700.0)
    );
    assert_eq!(MAC_TOOLBAR_HEIGHT, 52);
    // Exactly one third of the window on a display is enough: 900x300 at x=-600 shows 300x300 = a third
    let third = SavedWindowState {
        x: Some(-600.0),
        y: Some(0.0),
        width: 900.0,
        height: 300.0,
        ..saved()
    };
    assert_eq!(
        fit_window_state(Some(third), &[DISPLAY]),
        bounds(Some(-600.0), Some(0.0), 900.0, 300.0)
    );
    // Two displays of the same area: the FIRST one is "largest", so its width decides the clamp
    let tall = DisplayArea {
        x: 0.0,
        y: 0.0,
        width: 500.0,
        height: 2000.0,
    };
    let square = DisplayArea {
        x: 0.0,
        y: 0.0,
        width: 1000.0,
        height: 1000.0,
    };
    let big = SavedWindowState {
        width: 3000.0,
        height: 3000.0,
        x: None,
        y: None,
        ..saved()
    };
    assert_eq!(
        fit_window_state(Some(big), &[tall, square]),
        bounds(None, None, 500.0, 2000.0)
    );
    assert_eq!(
        fit_window_state(Some(big), &[square, tall]),
        bounds(None, None, 1000.0, 1000.0)
    );
}

// ---------------------------------------------------------------- JavaScript text helpers

#[test]
fn text_helpers_follow_javascript() {
    assert_eq!(js_trim("\u{feff} a \u{85}"), "a \u{85}");
    assert_eq!(replace_url_tokens("a b://c d", "X"), "a X d");
    assert_eq!(replace_url_tokens("  ", "X"), "  ");
    // Only the full "://" marks a URL; "//" or ":/" alone do not
    assert_eq!(replace_url_tokens("a//b c:/d", "X"), "a//b c:/d");
    assert_eq!(collapse_spaces(" a \t\n b "), " a b ");
    assert_eq!(slice_utf16("a😀b", 2), "a");
    assert_eq!(slice_utf16("a😀b", 3), "a😀");
    assert_eq!((js_round(2.5), js_round(-2.5), js_round(-0.4)), (3.0, -2.0, -0.0));
    assert_eq!(
        (
            js_number_string(-0.0),
            js_number_string(f64::NAN),
            js_number_string(f64::NEG_INFINITY),
            js_number_string(100.0)
        ),
        (
            "0".to_owned(),
            "NaN".to_owned(),
            "-Infinity".to_owned(),
            "100".to_owned()
        )
    );
}
