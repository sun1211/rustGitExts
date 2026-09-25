/**
 * Turns a `MenuSpec` + `MenuContext` + keymap into a plain serializable tree: labels resolved,
 * hidden entries removed, separators tidied, enabled/checked decided, accelerators looked up in the
 * effective keymap (so rebinding a key updates every menu). No UI code and no Electron here.
 */
import type { AppCommand } from "../../domain/app-command.js";
import { findBinding, formatBinding, toElectronAccelerator, type HotkeyDefinition, type HotkeyPlatform } from "../hotkeys/keymap.js";
import type { MenuContext } from "./context.js";
import type { Label, MenuRole, MenuSpec, MenuSpecItem } from "./spec.js";

export interface MenuModelNode {
  readonly kind: "item" | "separator";
  readonly id: string;
  readonly label: string;
  readonly icon?: string | undefined;
  readonly command?: AppCommand | undefined;
  readonly role?: MenuRole | undefined;
  /** Electron accelerator (`Shift+CommandOrControl+G`), when the keymap binds the item and Electron can express it. */
  readonly accelerator?: string | undefined;
  /** Human shortcut text (`⇧⌘G` / `Ctrl+Shift+G`). */
  readonly shortcutText?: string | undefined;
  readonly enabled: boolean;
  readonly checked?: boolean | undefined;
  readonly itemType?: "normal" | "checkbox" | "radio" | undefined;
  readonly children?: readonly MenuModelNode[] | undefined;
}

export interface MenuModelMenu {
  readonly id: string;
  readonly label: string;
  readonly role?: "window" | "help" | undefined;
  readonly items: readonly MenuModelNode[];
}

const SEPARATOR = (id: string): MenuModelNode => ({ kind: "separator", id, label: "", enabled: false });

function resolveLabel(label: Label | undefined, context: MenuContext, fallback: string): string {
  if (label === undefined) {
    return fallback;
  }
  return typeof label === "function" ? label(context) : label;
}

function isSeparator(node: MenuModelNode): boolean {
  return node.kind === "separator";
}

/** Drops leading, trailing and doubled separators (a group whose items are all hidden leaves no divider behind). */
export function tidySeparators(nodes: readonly MenuModelNode[]): readonly MenuModelNode[] {
  const result: MenuModelNode[] = [];
  for (const node of nodes) {
    const previous = result[result.length - 1];
    if (isSeparator(node) && (previous === undefined || isSeparator(previous))) {
      continue;
    }
    result.push(node);
  }
  const last = result[result.length - 1];
  if (last !== undefined && isSeparator(last)) {
    result.pop();
  }
  return result;
}

interface BuildEnvironment {
  readonly context: MenuContext;
  readonly keymap: readonly HotkeyDefinition[];
  readonly hotkeyPlatform: HotkeyPlatform;
}

function buildItem(item: MenuSpecItem, env: BuildEnvironment): MenuModelNode | undefined {
  const { context } = env;
  if (item.hidden?.(context) === true) {
    return undefined;
  }
  if (item.separator === true) {
    return SEPARATOR(item.id);
  }
  if (item.dynamic !== undefined) {
    return buildDynamic(item, env);
  }
  const enabled = item.enabled === undefined ? true : item.enabled(context);
  const binding = item.hotkey === undefined ? undefined : findBinding(env.keymap, item.hotkeyScope ?? "Browse", item.hotkey);
  const shortcutText = binding === undefined ? item.staticShortcut : formatBinding(binding, env.hotkeyPlatform);
  const accelerator = binding === undefined ? undefined : toElectronAccelerator(binding);
  if (item.children !== undefined) {
    const children = buildItems(item.children, env);
    if (children.length === 0) {
      return undefined;
    }
    return { kind: "item", id: item.id, label: resolveLabel(item.label, context, item.id), icon: item.icon, enabled, children };
  }
  return {
    kind: "item",
    id: item.id,
    label: resolveLabel(item.label, context, item.role ?? item.id),
    icon: item.icon,
    command: item.command === undefined ? undefined : { id: item.command, args: item.args },
    role: item.role,
    accelerator,
    shortcutText,
    enabled,
    checked: item.checked === undefined ? undefined : item.checked(context),
    itemType: item.checked === undefined ? undefined : (item.itemType ?? "checkbox"),
  };
}

/** Recent / favorite repositories: one entry per repository, plus a "Clear Menu" entry for recents. */
function buildDynamic(item: MenuSpecItem, env: BuildEnvironment): MenuModelNode {
  const entries = item.dynamic === "recent" ? env.context.recent : env.context.favorites;
  const label = resolveLabel(item.label, env.context, item.id);
  const children: MenuModelNode[] = entries.map((entry, index) => ({
    kind: "item",
    id: `${item.id}-${index}`,
    label: entry.label,
    command: { id: item.dynamic === "recent" ? "repo.openRecent" : "repo.openFavorite", args: [entry.path] },
    enabled: true,
  }));
  if (children.length === 0) {
    children.push({ kind: "item", id: `${item.id}-none`, label: "(none)", enabled: false });
  } else if (item.dynamic === "recent") {
    children.push(SEPARATOR(`${item.id}-clear-sep`), { kind: "item", id: `${item.id}-clear`, label: env.context.platform === "mac" ? "Clear Menu" : "Clear list", command: { id: "repo.clearRecent" }, enabled: true });
  }
  return { kind: "item", id: item.id, label, icon: item.icon, enabled: true, children };
}

function buildItems(items: readonly MenuSpecItem[], env: BuildEnvironment): readonly MenuModelNode[] {
  const nodes: MenuModelNode[] = [];
  for (const item of items) {
    const node = buildItem(item, env);
    if (node !== undefined) {
      nodes.push(node);
    }
  }
  return tidySeparators(nodes);
}

export function buildMenuModel(spec: MenuSpec, context: MenuContext, keymap: readonly HotkeyDefinition[]): readonly MenuModelMenu[] {
  const env: BuildEnvironment = { context, keymap, hotkeyPlatform: context.platform === "mac" ? "mac" : "other" };
  const menus: MenuModelMenu[] = [];
  for (const menu of spec) {
    if (menu.hidden?.(context) === true) {
      continue;
    }
    const items = buildItems(menu.items, env);
    if (items.length > 0) {
      menus.push({ id: menu.id, label: menu.label, role: menu.role, items });
    }
  }
  return menus;
}

/** Flattens a model into its leaf nodes (used by tests and by the mapping checks). */
export function flattenModel(menus: readonly MenuModelMenu[]): readonly MenuModelNode[] {
  const leaves: MenuModelNode[] = [];
  const visit = (nodes: readonly MenuModelNode[]): void => {
    for (const node of nodes) {
      if (node.children !== undefined) {
        visit(node.children);
      } else if (node.kind === "item") {
        leaves.push(node);
      }
    }
  };
  for (const menu of menus) {
    visit(menu.items);
  }
  return leaves;
}
