//! Turns a [`MenuSpec`] + [`MenuContext`] + keymap into a plain serializable tree: labels resolved, hidden entries
//! removed, separators tidied, enabled/checked decided, accelerators looked up in the effective keymap (so rebinding a
//! key updates every menu). No UI code here. Ported: $SRC `features/app-menu/model.ts`.

use crate::context::MenuContext;
use crate::spec::{DynamicList, ItemType, MenuRole, MenuSpec, MenuSpecItem, MenuTopRole};
use gx_contracts::{AppCommand, AppCommandArg};
use gx_git_model::PlatformName;
use gx_hotkeys_model::{
    find_binding, format_binding, to_electron_accelerator, HotkeyDefinition, HotkeyPlatform, HotkeyScope,
};
use serde::Serialize;

/// Whether a node is a real entry or a divider.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    Item,
    Separator,
}

/// One built menu entry.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuModelNode {
    pub kind: NodeKind,
    pub id: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<AppCommand>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<MenuRole>,
    /// Electron accelerator (`Shift+CommandOrControl+G`), when the keymap binds the item and Electron can express it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accelerator: Option<String>,
    /// Human shortcut text (`⇧⌘G` / `Ctrl+Shift+G`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shortcut_text: Option<String>,
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_type: Option<ItemType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<MenuModelNode>>,
}

/// One built top-level menu.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MenuModelMenu {
    pub id: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<MenuTopRole>,
    pub items: Vec<MenuModelNode>,
}

impl MenuModelNode {
    /// A bare item node (everything optional off).
    pub fn item(id: String, label: String, enabled: bool) -> Self {
        Self {
            kind: NodeKind::Item,
            id,
            label,
            icon: None,
            command: None,
            role: None,
            accelerator: None,
            shortcut_text: None,
            enabled,
            checked: None,
            item_type: None,
            children: None,
        }
    }

    /// A separator node.
    pub fn separator(id: &str) -> Self {
        Self {
            kind: NodeKind::Separator,
            ..Self::item(id.to_string(), String::new(), false)
        }
    }
}

fn is_separator(node: &MenuModelNode) -> bool {
    node.kind == NodeKind::Separator
}

/// Drops leading, trailing and doubled separators (a group whose items are all hidden leaves no divider behind).
pub fn tidy_separators(nodes: Vec<MenuModelNode>) -> Vec<MenuModelNode> {
    let mut result: Vec<MenuModelNode> = Vec::new();
    for node in nodes {
        // 1. A separator at the start, or right after another separator, is dropped.
        if is_separator(&node) && result.last().is_none_or(is_separator) {
            continue;
        }
        result.push(node);
    }
    // 2. A trailing separator goes too.
    if result.last().is_some_and(is_separator) {
        result.pop();
    }
    result
}

/// What building needs besides the spec.
struct BuildEnvironment<'a> {
    context: &'a MenuContext,
    keymap: &'a [HotkeyDefinition],
    hotkey_platform: HotkeyPlatform,
}

/// The `AppCommand` of an item: its id plus string args.
fn command_of(id: &str, args: Option<&'static [&'static str]>) -> AppCommand {
    AppCommand {
        id: id.to_string(),
        args: args.map(|list| {
            list.iter()
                .map(|text| AppCommandArg::Text((*text).to_string()))
                .collect()
        }),
    }
}

fn build_item(item: &MenuSpecItem, env: &BuildEnvironment) -> Option<MenuModelNode> {
    let context = env.context;
    // 1. Hidden items vanish.
    if item.hidden.as_ref().is_some_and(|p| p.eval(context)) {
        return None;
    }
    // 2. Separators and dynamic lists have their own shape.
    if item.separator {
        return Some(MenuModelNode::separator(item.id));
    }
    if let Some(list) = item.dynamic {
        return Some(build_dynamic(item, list, env));
    }
    let enabled = item.enabled.as_ref().is_none_or(|p| p.eval(context));
    // 3. The accelerator comes from the effective keymap, so rebinding a key updates every menu.
    let binding = item.hotkey.and_then(|command| {
        find_binding(
            env.keymap,
            item.hotkey_scope.unwrap_or(HotkeyScope::Browse),
            command,
        )
    });
    let shortcut_text = match binding {
        Some(binding) => Some(format_binding(binding, env.hotkey_platform)),
        None => item.static_shortcut.map(str::to_string),
    };
    let accelerator = binding.and_then(to_electron_accelerator);
    // 4. A submenu with no visible child disappears; otherwise it carries only label/icon/enabled/children.
    if let Some(specs) = &item.children {
        let children = build_items(specs, env);
        if children.is_empty() {
            return None;
        }
        let label = resolve_label(item, env, item.id);
        let mut node = MenuModelNode::item(item.id.to_string(), label, enabled);
        node.icon = item.icon.map(str::to_string);
        node.children = Some(children);
        return Some(node);
    }
    // 5. A leaf: label falls back to the role name, then to the id.
    let fallback = item.role.map_or(item.id, MenuRole::as_str);
    let mut node = MenuModelNode::item(item.id.to_string(), resolve_label(item, env, fallback), enabled);
    node.icon = item.icon.map(str::to_string);
    node.command = item.command.map(|id| command_of(id, item.args));
    node.role = item.role;
    node.accelerator = accelerator;
    node.shortcut_text = shortcut_text;
    node.checked = item.checked.as_ref().map(|p| p.eval(context));
    if item.checked.is_some() {
        node.item_type = Some(if item.radio {
            ItemType::Radio
        } else {
            ItemType::Checkbox
        });
    }
    Some(node)
}

fn resolve_label(item: &MenuSpecItem, env: &BuildEnvironment, fallback: &str) -> String {
    match &item.label {
        Some(label) => label.resolve(env.context),
        None => fallback.to_string(),
    }
}

/// Recent / favorite repositories: one entry per repository, plus a "Clear Menu" entry for recents.
fn build_dynamic(item: &MenuSpecItem, list: DynamicList, env: &BuildEnvironment) -> MenuModelNode {
    let recent = list == DynamicList::Recent;
    let entries = if recent {
        &env.context.recent
    } else {
        &env.context.favorites
    };
    let label = resolve_label(item, env, item.id);
    let open_command = if recent {
        "repo.openRecent"
    } else {
        "repo.openFavorite"
    };
    let mut children: Vec<MenuModelNode> = entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let mut node = MenuModelNode::item(format!("{}-{index}", item.id), entry.label.clone(), true);
            node.command = Some(AppCommand {
                id: open_command.to_string(),
                args: Some(vec![AppCommandArg::Text(entry.path.clone())]),
            });
            node
        })
        .collect();
    if children.is_empty() {
        // 1. Nothing listed: a disabled placeholder.
        children.push(MenuModelNode::item(
            format!("{}-none", item.id),
            "(none)".to_string(),
            false,
        ));
    } else if recent {
        // 2. Recents get a separator and a clear entry (the wording follows the platform).
        children.push(MenuModelNode::separator(&format!("{}-clear-sep", item.id)));
        let clear_label = if env.context.platform == PlatformName::Mac {
            "Clear Menu"
        } else {
            "Clear list"
        };
        let mut clear = MenuModelNode::item(format!("{}-clear", item.id), clear_label.to_string(), true);
        clear.command = Some(AppCommand {
            id: "repo.clearRecent".to_string(),
            args: None,
        });
        children.push(clear);
    }
    let mut node = MenuModelNode::item(item.id.to_string(), label, true);
    node.icon = item.icon.map(str::to_string);
    node.children = Some(children);
    node
}

fn build_items(items: &[MenuSpecItem], env: &BuildEnvironment) -> Vec<MenuModelNode> {
    let nodes: Vec<MenuModelNode> = items.iter().filter_map(|item| build_item(item, env)).collect();
    tidy_separators(nodes)
}

/// Builds the menu tree for `context` (menus with no visible item are left out).
pub fn build_menu_model(
    spec: &MenuSpec,
    context: &MenuContext,
    keymap: &[HotkeyDefinition],
) -> Vec<MenuModelMenu> {
    let hotkey_platform = if context.platform == PlatformName::Mac {
        HotkeyPlatform::Mac
    } else {
        HotkeyPlatform::Other
    };
    let env = BuildEnvironment {
        context,
        keymap,
        hotkey_platform,
    };
    let mut menus = Vec::new();
    for menu in spec {
        if menu.hidden.as_ref().is_some_and(|p| p.eval(context)) {
            continue;
        }
        let items = build_items(&menu.items, &env);
        if !items.is_empty() {
            menus.push(MenuModelMenu {
                id: menu.id.to_string(),
                label: menu.label.to_string(),
                role: menu.role,
                items,
            });
        }
    }
    menus
}

/// Flattens a model into its leaf nodes (used by tests and by the mapping checks).
pub fn flatten_model(menus: &[MenuModelMenu]) -> Vec<&MenuModelNode> {
    fn visit<'a>(nodes: &'a [MenuModelNode], leaves: &mut Vec<&'a MenuModelNode>) {
        for node in nodes {
            match &node.children {
                Some(children) => visit(children, leaves),
                None if node.kind == NodeKind::Item => leaves.push(node),
                None => {}
            }
        }
    }
    let mut leaves = Vec::new();
    for menu in menus {
        visit(&menu.items, &mut leaves);
    }
    leaves
}
