/**
 * Native context menus. A shell that can pop real OS menus (macOS) installs a `NativeMenuHost`;
 * `useContextMenu` and the toolbar drop-downs then hand it a serializable description of the menu
 * instead of drawing one in the page, and run the callback of whichever item comes back. Without a
 * host (Windows, Linux, tests) the DOM popups are used, so nothing else needs to know.
 */
import { createContext, useContext } from "react";
import type { NativeMenuItem } from "@gitext/core/features";
import { isSeparator, stripMnemonic, type MenuEntry } from "./menu-model.js";

export interface NativeMenuHost {
  /** Pops the menu at `position` (window coordinates); resolves with the chosen item id, or `undefined` when dismissed. */
  show(items: readonly NativeMenuItem[], position: { readonly x: number; readonly y: number }): Promise<string | undefined>;
}

const NativeMenuHostContext = createContext<NativeMenuHost | undefined>(undefined);
export const NativeMenuHostProvider = NativeMenuHostContext.Provider;

export function useNativeMenuHost(): NativeMenuHost | undefined {
  return useContext(NativeMenuHostContext);
}

export interface NativeMenuPlan {
  readonly items: readonly NativeMenuItem[];
  /** Runs the callback of the item with this id (a no-op for an unknown id). */
  readonly run: (id: string) => void;
}

/** Ids are index paths (`"2"`, `"3.1"`), so they are unique and carry no user text. */
export function toNativeMenu(entries: readonly MenuEntry[]): NativeMenuPlan {
  const callbacks = new Map<string, () => void>();
  const convert = (list: readonly MenuEntry[], prefix: string): readonly NativeMenuItem[] =>
    list.map((entry, index): NativeMenuItem => {
      const id = prefix === "" ? String(index) : `${prefix}.${index}`;
      if (isSeparator(entry)) {
        return { id, type: "separator" };
      }
      const children = entry.children === undefined ? undefined : convert(entry.children, id);
      const onSelect = entry.onSelect;
      if (onSelect !== undefined) {
        callbacks.set(id, onSelect);
      }
      return {
        id,
        ...(entry.id === undefined ? {} : { key: entry.id }),
        label: stripMnemonic(entry.label),
        enabled: entry.disabled !== true,
        ...(entry.checked === true ? { checked: true } : {}),
        ...(entry.checked === undefined ? {} : { type: "checkbox" as const }),
        ...(children === undefined ? {} : { children }),
      };
    });
  const items = convert(entries, "");
  return { items, run: (id) => callbacks.get(id)?.() };
}
