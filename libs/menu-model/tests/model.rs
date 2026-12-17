// Integration-test file: failing loudly is the intended behaviour, so the product-code lints against
// unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Ported from $SRC `test/features/app-menu/model.test.ts` (+ edge cases): the menu builder over both specs.

use gx_contracts::{is_app_command_id, AppCommand, AppCommandArg};
use gx_git_model::{PlatformName, RepoState};
use gx_hotkeys_model::{
    default_hotkeys, default_hotkeys_mac, HotkeyBinding, HotkeyCommand, HotkeyDefinition, HotkeyScope,
};
use gx_menu_model::*;
use std::ops::Not;

fn mac(patch: impl FnOnce(&mut MenuContext)) -> MenuContext {
    let mut context = empty_menu_context(PlatformName::Mac);
    patch(&mut context);
    context
}
fn win(patch: impl FnOnce(&mut MenuContext)) -> MenuContext {
    let mut context = empty_menu_context(PlatformName::Windows);
    patch(&mut context);
    context
}
/// A repository that is open and clean.
fn repo(context: &mut MenuContext) {
    context.has_repo = true;
    context.repo_state_kind = Some(RepoStateKind::Clean);
}

/// The node at `menu_id/path...`; panics with the path when absent (like the TS helper).
fn find<'a>(model: &'a [MenuModelMenu], menu_id: &str, path: &[&str]) -> &'a MenuModelNode {
    let mut nodes: &[MenuModelNode] = model.iter().find(|m| m.id == menu_id).map_or(&[], |m| &m.items);
    let mut found: Option<&MenuModelNode> = None;
    for id in path {
        let node = nodes
            .iter()
            .find(|n| n.id == *id)
            .unwrap_or_else(|| panic!("No menu node {menu_id}/{path:?}"));
        nodes = node.children.as_deref().unwrap_or(&[]);
        found = Some(node);
    }
    found.expect("empty path")
}

fn labels(model: &[MenuModelMenu]) -> Vec<&str> {
    model.iter().map(|m| m.label.as_str()).collect()
}

fn mac_model(context: &MenuContext) -> Vec<MenuModelMenu> {
    build_menu_model(mac_menu_spec(), context, default_hotkeys_mac())
}
fn win_model(context: &MenuContext) -> Vec<MenuModelMenu> {
    build_menu_model(windows_menu_spec(), context, default_hotkeys())
}

#[test]
fn menu_mac_has_the_documented_top_level_order() {
    assert_eq!(
        labels(&mac_model(&mac(|_| {}))),
        [
            "GitExt",
            "File",
            "Edit",
            "View",
            "Repository",
            "Changes",
            "Branch",
            "Remote",
            "History",
            "Window",
            "Help"
        ]
    );
}

#[test]
fn menu_mac_disables_repository_items_and_keeps_file_open_enabled_without_repo() {
    let model = mac_model(&mac(|_| {}));
    assert!(!find(&model, "repository", &["refresh"]).enabled);
    assert!(!find(&model, "branch", &["new-branch"]).enabled);
    assert!(find(&model, "file", &["open"]).enabled);
    assert!(find(&model, "file", &["new"]).enabled);
}

#[test]
fn menu_mac_enables_repository_items_and_shows_the_keymap_accelerator() {
    let model = mac_model(&mac(repo));
    let refresh = find(&model, "repository", &["refresh"]);
    assert!(refresh.enabled);
    assert_eq!(refresh.shortcut_text.as_deref(), Some("⌘R"));
    assert_eq!(refresh.accelerator.as_deref(), Some("CommandOrControl+R"));
    assert_eq!(
        refresh.command,
        Some(AppCommand {
            id: "repo.refresh".into(),
            args: None
        })
    );
    assert_eq!(
        find(&model, "remote", &["pull"]).shortcut_text.as_deref(),
        Some("⌥⌘↓")
    );
    assert_eq!(
        find(&model, "history", &["go-commit"]).shortcut_text.as_deref(),
        Some("⇧⌘G")
    );
}

#[test]
fn menu_mac_follows_a_rebound_key() {
    let mut rebound: Vec<HotkeyDefinition> = default_hotkeys_mac()
        .iter()
        .filter(|d| d.command != HotkeyCommand::Fetch)
        .cloned()
        .collect();
    rebound.push(HotkeyDefinition {
        scope: HotkeyScope::Browse,
        command: HotkeyCommand::Fetch,
        binding: HotkeyBinding::new("U").with_mod().with_shift(),
    });
    let model = build_menu_model(mac_menu_spec(), &mac(repo), &rebound);
    assert_eq!(
        find(&model, "remote", &["fetch"]).accelerator.as_deref(),
        Some("CommandOrControl+Shift+U")
    );
}

#[test]
fn menu_mac_lists_recents_with_clear_menu_and_a_disabled_none_when_empty() {
    let empty = mac_model(&mac(|_| {}));
    let children = find(&empty, "file", &["recent"]).children.as_ref().unwrap();
    assert_eq!(
        children
            .iter()
            .map(|c| (c.label.as_str(), c.enabled))
            .collect::<Vec<_>>(),
        [("(none)", false)]
    );
    let (recent, favorites) = to_menu_recents(&[
        RecentSource {
            path: "/code/a".into(),
            is_favorite: true,
        },
        RecentSource {
            path: "/code/b".into(),
            is_favorite: false,
        },
    ]);
    let filled = mac_model(&mac(|c| {
        c.recent = recent;
        c.favorites = favorites;
    }));
    let children = find(&filled, "file", &["recent"]).children.as_ref().unwrap();
    assert_eq!(
        children[0].command,
        Some(AppCommand {
            id: "repo.openRecent".into(),
            args: Some(vec![AppCommandArg::Text("/code/a".into())])
        })
    );
    assert_eq!(children.last().unwrap().label, "Clear Menu");
    let favorites = find(&filled, "file", &["favorites"]).children.as_ref().unwrap();
    assert_eq!(favorites.len(), 1);
    assert_eq!(
        favorites[0].command.as_ref().unwrap().args,
        Some(vec![AppCommandArg::Text("/code/a".into())])
    );
}

#[test]
fn menu_mac_gates_undo_merge_base_and_compare_on_state_and_selection() {
    let rebasing = mac_model(&mac(|c| {
        repo(c);
        c.repo_state_kind = Some(RepoStateKind::Rebasing);
        c.has_conflicts = true;
        c.selected_count = 2;
    }));
    assert!(!find(&rebasing, "changes", &["undo-commit"]).enabled);
    assert!(find(&rebasing, "history", &["go-merge-base"]).enabled);
    assert!(find(&rebasing, "history", &["compare-selected"]).enabled);
    assert!(!find(&rebasing, "history", &["compare-current"]).enabled);
    let clean = mac_model(&mac(|c| {
        repo(c);
        c.selected_count = 1;
    }));
    assert!(find(&clean, "changes", &["undo-commit"]).enabled);
    assert!(find(&clean, "history", &["compare-current"]).enabled);
    assert!(!find(&clean, "history", &["go-merge-base"]).enabled);
}

#[test]
fn menu_mac_in_progress_items_follow_the_state_and_name_the_operation() {
    let conflicted = mac_model(&mac(|c| {
        repo(c);
        c.repo_state_kind = Some(RepoStateKind::RebasingInteractive);
        c.has_conflicts = true;
    }));
    let node = |model: &[MenuModelMenu], id: &str| find(model, "branch", &["in-progress", id]).clone();
    assert_eq!(node(&conflicted, "op-continue").label, "Continue Rebase");
    assert!(!node(&conflicted, "op-continue").enabled); // conflicts remain
    assert!(node(&conflicted, "op-resolve").enabled);
    assert!(node(&conflicted, "op-skip").enabled);
    assert!(node(&conflicted, "op-abort").enabled);
    let merged = mac_model(&mac(|c| {
        repo(c);
        c.repo_state_kind = Some(RepoStateKind::Merging);
    }));
    assert_eq!(node(&merged, "op-continue").label, "Continue Merge");
    assert!(node(&merged, "op-continue").enabled);
    assert!(!node(&merged, "op-skip").enabled);
    let idle = mac_model(&mac(repo));
    assert!(!node(&idle, "op-abort").enabled);
    // Edge: with no operation the labels use their fallback nouns.
    assert_eq!(node(&idle, "op-continue").label, "Continue Operation");
    assert_eq!(node(&idle, "op-skip").label, "Skip Commit");
    assert_eq!(node(&idle, "op-abort").label, "Abort Operation");
}

#[test]
fn menu_mac_enables_bisect_items_by_state() {
    let idle = mac_model(&mac(repo));
    assert!(find(&idle, "history", &["bisect", "bisect-start"]).enabled);
    assert!(!find(&idle, "history", &["bisect", "bisect-good"]).enabled);
    let bisecting = mac_model(&mac(|c| {
        repo(c);
        c.repo_state_kind = Some(RepoStateKind::Bisecting);
    }));
    assert!(!find(&bisecting, "history", &["bisect", "bisect-start"]).enabled);
    assert!(find(&bisecting, "history", &["bisect", "bisect-stop"]).enabled);
}

#[test]
fn menu_mac_reflects_view_state_radio_modes_checkboxes_and_toggle_labels() {
    let model = mac_model(&mac(|c| {
        repo(c);
        c.filter_branches = BranchesMode::Current;
        c.show_left_panel = false;
        c.show_reflog = true;
    }));
    assert_eq!(find(&model, "view", &["current-branch"]).checked, Some(true));
    assert_eq!(
        find(&model, "view", &["current-branch"]).item_type,
        Some(ItemType::Radio)
    );
    assert_eq!(find(&model, "view", &["all-branches"]).checked, Some(false));
    assert_eq!(find(&model, "view", &["reflog"]).checked, Some(true));
    assert_eq!(
        find(&model, "view", &["reflog"]).item_type,
        Some(ItemType::Checkbox)
    );
    assert_eq!(find(&model, "view", &["toggle-left"]).label, "Show Sidebar");
    // Edge: the lower pane is still shown, so its label offers to hide it.
    assert_eq!(find(&model, "view", &["toggle-lower"]).label, "Hide Details");
}

#[test]
fn menu_mac_omits_reload_and_dev_tools_from_packaged_builds() {
    let has =
        |model: &[MenuModelMenu], role: MenuRole| flatten_model(model).iter().any(|n| n.role == Some(role));
    let prod = mac_model(&mac(|c| c.is_dev = false));
    assert!(!has(&prod, MenuRole::Reload) && !has(&prod, MenuRole::ToggleDevTools));
    let dev = mac_model(&mac(|c| c.is_dev = true));
    assert!(has(&dev, MenuRole::ToggleDevTools) && has(&dev, MenuRole::Reload));
}

#[test]
fn menu_mac_hides_check_for_updates_until_available() {
    let off = mac_model(&mac(|_| {}));
    assert!(!off[0].items.iter().any(|n| n.id == "updates"));
    let on = mac_model(&mac(|c| c.can_check_for_updates = true));
    assert!(on[0].items.iter().any(|n| n.id == "updates"));
}

#[test]
fn menu_mac_contains_no_windows_wording_or_mnemonics() {
    let model = mac_model(&mac(|c| {
        repo(c);
        c.is_dev = true;
    }));
    for node in flatten_model(&model) {
        assert!(!node.label.contains('&'), "{}", node.label);
        for word in ["Exit", "Explorer", "bash"] {
            assert!(!node.label.contains(word), "{}", node.label);
        }
    }
}

#[test]
fn menu_mac_is_json_serializable_and_omits_unset_fields() {
    let model = mac_model(&mac(|c| {
        repo(c);
        c.selected_count = 2;
        c.is_dev = true;
    }));
    let json = serde_json::to_value(&model).unwrap();
    assert!(json.is_array());
    // Edge: a separator carries only kind/id/label/enabled (no null fields cross the boundary).
    let separator = &json[0]["items"][1];
    assert_eq!(separator["kind"], "separator");
    assert!(separator
        .as_object()
        .unwrap()
        .keys()
        .all(|k| ["kind", "id", "label", "enabled"].contains(&k.as_str())));
}

#[test]
fn menu_mac_only_refers_to_known_command_ids() {
    let model = mac_model(&mac(|c| {
        repo(c);
        c.is_dev = true;
        c.can_check_for_updates = true;
        c.recent = vec![MenuRecentEntry {
            path: "/a".into(),
            label: "a".into(),
        }];
    }));
    let unknown: Vec<_> = flatten_model(&model)
        .iter()
        .filter_map(|n| n.command.as_ref())
        .filter(|c| !is_app_command_id(&c.id))
        .collect();
    assert!(unknown.is_empty(), "{unknown:?}");
}

#[test]
fn menu_windows_shows_only_start_tools_help_on_the_dashboard() {
    let model = win_model(&win(|_| {}));
    assert_eq!(labels(&model), ["&Start", "&Tools", "&Help"]);
    let tools = model.iter().find(|m| m.id == "tools").unwrap();
    assert_eq!(
        tools.items.iter().map(|n| n.label.as_str()).collect::<Vec<_>>(),
        ["&Settings…"]
    );
}

#[test]
fn menu_windows_shows_the_original_order_with_a_repository_open() {
    assert_eq!(
        labels(&win_model(&win(repo))),
        [
            "&Start",
            "&Dashboard",
            "&Repository",
            "&Commands",
            "&Navigate",
            "&View",
            "&Tools",
            "&Help"
        ]
    );
}

#[test]
fn menu_windows_keeps_mnemonics_icons_and_derives_shortcut_text_from_the_keymap() {
    let model = win_model(&win(repo));
    let pull = find(&model, "commands", &["pull"]);
    assert_eq!(pull.label, "Pull&/Fetch…");
    assert_eq!(pull.icon.as_deref(), Some("Pull"));
    assert_eq!(pull.shortcut_text.as_deref(), Some("Ctrl+Down"));
    assert_eq!(
        find(&model, "repository", &["refresh"]).shortcut_text.as_deref(),
        Some("F5")
    );
    assert_eq!(
        find(&model, "commands", &["commit"]).shortcut_text.as_deref(),
        Some("Ctrl+Enter")
    );
    assert_eq!(
        find(&model, "start", &["exit"]).shortcut_text.as_deref(),
        Some("Ctrl+Q")
    );
}

#[test]
fn menu_windows_gates_undo_last_commit_and_go_to_merge_base() {
    let busy = win_model(&win(|c| {
        repo(c);
        c.repo_state_kind = Some(RepoStateKind::Merging);
    }));
    assert!(!find(&busy, "commands", &["undo-commit"]).enabled);
    let idle = win_model(&win(|c| {
        repo(c);
        c.selected_count = 2;
    }));
    assert!(find(&idle, "commands", &["undo-commit"]).enabled);
    assert!(find(&idle, "navigate", &["go-merge-base"]).enabled);
}

#[test]
fn menu_every_classic_command_has_a_home_on_macos() {
    let patch = |c: &mut MenuContext| {
        repo(c);
        c.can_check_for_updates = true;
        c.selected_count = 1;
        c.has_file_selected = true;
    };
    let classic = win_model(&win(patch));
    let native = build_menu_model(mac_menu_spec(), &mac(patch), default_hotkeys());
    let mac_commands: Vec<String> = flatten_model(&native)
        .iter()
        .filter_map(|n| n.command.as_ref().map(|c| c.id.clone()))
        .collect();
    // app.quit is the system Quit role in the macOS menu, so it has no command there.
    let missing: Vec<String> = flatten_model(&classic)
        .iter()
        .filter_map(|n| n.command.as_ref())
        .filter(|c| c.id != "app.quit" && !mac_commands.contains(&c.id))
        .map(|c| c.id.clone())
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
}

fn node(id: &str) -> MenuModelNode {
    let mut n = MenuModelNode::separator(id);
    n.kind = NodeKind::Item;
    n.label = id.to_string();
    n.enabled = true;
    n
}

#[test]
fn menu_tidy_separators_drops_leading_trailing_and_doubled() {
    let nodes = vec![
        MenuModelNode::separator("a"),
        node("x"),
        MenuModelNode::separator("b"),
        MenuModelNode::separator("c"),
        node("y"),
        MenuModelNode::separator("d"),
    ];
    let ids: Vec<_> = tidy_separators(nodes).into_iter().map(|n| n.id).collect();
    assert_eq!(ids, ["x", "b", "y"]);
    // Edge: only separators, or nothing, leaves nothing.
    assert!(tidy_separators(vec![MenuModelNode::separator("a"), MenuModelNode::separator("b")]).is_empty());
    assert!(tidy_separators(Vec::new()).is_empty());
}

fn input() -> MenuContextInput {
    MenuContextInput {
        platform: PlatformName::Mac,
        repo_state: Some(RepoState::Merging { has_conflicts: true }),
        has_repo: true,
        is_detached: false,
        selected_count: 1,
        has_file_selected: false,
        filter: MenuFilterInput {
            branches: BranchesMode::All,
            show_reflog: false,
            first_parent_only: false,
        },
        layout: MenuLayoutInput {
            show_left_panel: true,
            show_split_view: true,
            commit_info_position: InfoPosition::Below,
            columns: MenuColumns {
                graph: true,
                author: true,
                date: true,
                id: true,
            },
        },
        recents: vec![RecentSource {
            path: "/code/repo".into(),
            is_favorite: false,
        }],
        can_check_for_updates: false,
        is_dev: false,
        is_full_screen: false,
    }
}

#[test]
fn menu_context_derives_from_ui_state() {
    let context = derive_menu_context(&input());
    assert_eq!(context.repo_state_kind, Some(RepoStateKind::Merging));
    assert!(context.has_conflicts);
    assert_eq!(context.recent[0].label, "repo  —  /code");
}

#[test]
fn menu_context_reports_clean_when_no_state_was_read_and_none_without_a_repo() {
    let mut open = input();
    open.repo_state = None;
    let context = derive_menu_context(&open);
    assert_eq!(context.repo_state_kind, Some(RepoStateKind::Clean));
    assert!(!context.has_conflicts);
    open.has_repo = false;
    assert_eq!(derive_menu_context(&open).repo_state_kind, None);
    // Edge: bisecting never has conflicts.
    open.repo_state = Some(RepoState::Bisecting);
    assert!(!derive_menu_context(&open).has_conflicts);
}

#[test]
fn menu_context_compares_snapshots_structurally() {
    assert!(menu_context_equals(
        &empty_menu_context(PlatformName::Mac),
        &empty_menu_context(PlatformName::Mac)
    ));
    assert!(!menu_context_equals(
        &empty_menu_context(PlatformName::Mac),
        &mac(|c| c.has_repo = true)
    ));
}

#[test]
fn menu_recents_cap_at_fifteen_and_favorites_are_unbounded() {
    let sources: Vec<RecentSource> = (0..20)
        .map(|i| RecentSource {
            path: format!("/r/{i}"),
            is_favorite: true,
        })
        .collect();
    let (recent, favorites) = to_menu_recents(&sources);
    assert_eq!((recent.len(), favorites.len()), (15, 20));
}

#[test]
fn menu_recent_label_edge_cases() {
    assert_eq!(
        recent_label("/Users/me/code/my-repo"),
        "my-repo  —  /Users/me/code"
    );
    // `$SRC` quirk kept: the parent is cut by length, so a trailing separator leaves the parent's own slash.
    assert_eq!(
        recent_label("/Users/me/code/my-repo/"),
        "my-repo  —  /Users/me/code/"
    );
    assert_eq!(recent_label("C:\\code\\repo"), "repo  —  C:\\code");
    assert_eq!(recent_label("repo"), "repo  —  ");
    assert_eq!(recent_label(""), "  —  ");
    assert_eq!(recent_label("/"), "  —  ");
}

#[test]
fn menu_hotkey_to_app_command_maps_browse_and_grid_and_leaves_view_local_unmapped() {
    for scope in [HotkeyScope::Browse, HotkeyScope::RevisionGrid] {
        for command in scope.commands() {
            let mapped = hotkey_to_app_command(*command);
            assert!(mapped.is_some_and(is_app_command_id), "{command:?}");
        }
    }
    assert_eq!(hotkey_to_app_command(HotkeyCommand::NextHunk), None);
    assert_eq!(hotkey_to_app_command(HotkeyCommand::CommitCurrent), None);
}

#[test]
fn menu_native_menu_owns_the_first_binding_and_leaves_extra_bindings_to_the_page() {
    let keymap = default_hotkeys_mac();
    let commands = menu_hotkey_commands(mac_menu_spec());
    assert!(commands.contains(&HotkeyCommand::Refresh));
    let refresh: Vec<&HotkeyDefinition> = keymap
        .iter()
        .filter(|d| d.command == HotkeyCommand::Refresh)
        .collect();
    assert!(is_handled_by_native_menu(refresh[0], keymap, &commands)); // ⌘R
    assert!(!is_handled_by_native_menu(refresh[1], keymap, &commands)); // F5
}

#[test]
fn menu_native_menu_never_claims_keys_of_commands_without_a_menu_item() {
    let keymap = default_hotkeys_mac();
    let commands = menu_hotkey_commands(mac_menu_spec());
    let hunk = keymap
        .iter()
        .find(|d| d.command == HotkeyCommand::NextHunk)
        .unwrap();
    assert!(!is_handled_by_native_menu(hunk, keymap, &commands));
}

#[test]
fn menu_graph_column_toggle_is_on_by_default_on_both_platforms_and_follows_the_context() {
    let mac_built = mac_model(&mac(repo));
    assert_eq!(
        find(&mac_built, "view", &["columns", "col-graph"]).checked,
        Some(true)
    );
    let win_built = win_model(&win(repo));
    let graph = find(&win_built, "view", &["col-graph"]);
    assert_eq!(graph.checked, Some(true));
    assert_eq!(
        graph.command,
        Some(AppCommand {
            id: "view.column".into(),
            args: Some(vec![AppCommandArg::Text("graph".into())])
        })
    );
    let hidden = mac(|c| {
        repo(c);
        c.columns.graph = false;
    });
    assert_eq!(
        find(&mac_model(&hidden), "view", &["columns", "col-graph"]).checked,
        Some(false)
    );
}

#[test]
fn menu_a_submenu_whose_children_are_all_hidden_disappears() {
    // Edge: build a spec where the only child of a group is hidden: the group (and then the menu) must vanish.
    let spec = vec![MenuSpecMenu::new(
        "m",
        "M",
        vec![MenuSpecItem::new("g")
            .label("G")
            .children(vec![MenuSpecItem::new("c")
                .label("C")
                .cmd("repo.open")
                .hidden(Pred::HasRepo.not())])],
    )];
    // The child is hidden while no repository is open, shown with one.
    assert!(build_menu_model(&spec, &mac(|_| {}), default_hotkeys_mac()).is_empty());
    assert_eq!(
        build_menu_model(&spec, &mac(repo), default_hotkeys_mac()).len(),
        1
    );
}

#[test]
fn menu_native_menu_ownership_is_by_identity_so_an_identical_duplicate_is_not_the_first() {
    // Edge: two equal definitions: only the first entry owns the key (`first === definition` in `$SRC`).
    let def = HotkeyDefinition {
        scope: HotkeyScope::Browse,
        command: HotkeyCommand::Refresh,
        binding: HotkeyBinding::new("F5"),
    };
    let keymap = vec![def.clone(), def];
    let commands = menu_hotkey_commands(mac_menu_spec());
    assert!(is_handled_by_native_menu(&keymap[0], &keymap, &commands));
    assert!(!is_handled_by_native_menu(&keymap[1], &keymap, &commands));
}
