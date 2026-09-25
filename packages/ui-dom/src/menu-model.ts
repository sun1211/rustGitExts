/** Pure menu-model helpers shared by `MenuStrip`, `ContextMenu` and `ToolStrip` split buttons. */

export interface MenuItemSpec {
  readonly kind?: "item";
  readonly id: string;
  /** Label; a `&` marks the original's mnemonic and is stripped on display (`&&` is a literal `&`). */
  readonly label: string;
  readonly icon?: string | undefined;
  readonly shortcut?: string | undefined;
  readonly checked?: boolean | undefined;
  readonly disabled?: boolean | undefined;
  readonly hidden?: boolean | undefined;
  readonly tooltip?: string | undefined;
  readonly onSelect?: (() => void) | undefined;
  readonly children?: readonly MenuEntry[] | undefined;
}

export interface MenuSeparatorSpec {
  readonly kind: "separator";
  readonly id?: string | undefined;
}

export type MenuEntry = MenuItemSpec | MenuSeparatorSpec;
export type MenuSource = readonly MenuEntry[] | (() => readonly MenuEntry[]);

const LITERAL_AMPERSAND = "\u0000";

/** Strips the WinForms mnemonic marker from a caption (`"&Commit..."` → `"Commit..."`). */
export function stripMnemonic(label: string): string {
  return label.replace(/&&/g, LITERAL_AMPERSAND).replace(/&/g, "").replace(new RegExp(LITERAL_AMPERSAND, "g"), "&");
}

export function isSeparator(entry: MenuEntry): entry is MenuSeparatorSpec {
  return entry.kind === "separator";
}

/**
 * Drops hidden items, then removes leading, trailing and doubled separators (a group whose items
 * are all hidden must not leave two dividers in a row), recursing into submenus.
 */
export function normalizeMenu(entries: readonly MenuEntry[]): readonly MenuEntry[] {
  const visible: MenuEntry[] = [];
  for (const entry of entries) {
    if (isSeparator(entry)) {
      visible.push(entry);
      continue;
    }
    if (entry.hidden === true) {
      continue;
    }
    visible.push(normalizeSubmenu(entry));
  }
  return trimSeparators(visible);
}

function normalizeSubmenu(entry: MenuItemSpec): MenuItemSpec {
  if (entry.children === undefined) {
    return entry;
  }
  return { ...entry, children: normalizeMenu(entry.children) };
}

function trimSeparators(entries: readonly MenuEntry[]): readonly MenuEntry[] {
  const result: MenuEntry[] = [];
  for (const entry of entries) {
    const previous = result[result.length - 1];
    const isLeadingOrDoubled = isSeparator(entry) && (previous === undefined || isSeparator(previous));
    if (!isLeadingOrDoubled) {
      result.push(entry);
    }
  }
  const last = result[result.length - 1];
  if (last !== undefined && isSeparator(last)) {
    result.pop();
  }
  return result;
}

export function resolveMenuSource(source: MenuSource): readonly MenuEntry[] {
  if (typeof source === "function") {
    return normalizeMenu(source());
  }
  return normalizeMenu(source);
}

export function separator(id?: string): MenuSeparatorSpec {
  if (id === undefined) {
    return { kind: "separator" };
  }
  return { kind: "separator", id };
}
