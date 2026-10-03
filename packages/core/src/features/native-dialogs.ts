/**
 * Serializable descriptions of the native UI a shell can show for the renderer: context menus and
 * message sheets. The renderer holds the callbacks; only these plain data cross the IPC boundary,
 * and the main process validates them (`sanitizeContextMenu`) because it never trusts the wire.
 */

export interface NativeMenuItem {
  /** Returned when the user picks the item. */
  readonly id: string;
  /** The menu entry's own stable id (`checkout`, `copy`), when it has one: automation finds items by it. */
  readonly key?: string;
  readonly label?: string;
  readonly enabled?: boolean;
  readonly checked?: boolean;
  readonly type?: "normal" | "checkbox" | "radio" | "separator";
  readonly children?: readonly NativeMenuItem[];
}

const MAX_DEPTH = 6;
const MAX_ITEMS = 400;
const MAX_LABEL = 400;

/** Returns a clean copy of an untrusted descriptor tree, dropping anything malformed or oversized. */
export function sanitizeContextMenu(value: unknown): readonly NativeMenuItem[] {
  const budget = { remaining: MAX_ITEMS };
  return sanitizeList(value, 0, budget);
}

function sanitizeList(value: unknown, depth: number, budget: { remaining: number }): readonly NativeMenuItem[] {
  if (!Array.isArray(value) || depth > MAX_DEPTH) {
    return [];
  }
  const items: NativeMenuItem[] = [];
  for (const raw of value as readonly unknown[]) {
    if (budget.remaining <= 0) {
      break;
    }
    const item = sanitizeItem(raw, depth, budget);
    if (item !== undefined) {
      items.push(item);
    }
  }
  return items;
}

function sanitizeItem(raw: unknown, depth: number, budget: { remaining: number }): NativeMenuItem | undefined {
  if (typeof raw !== "object" || raw === null) {
    return undefined;
  }
  const candidate = raw as Record<string, unknown>;
  if (typeof candidate["id"] !== "string") {
    return undefined;
  }
  budget.remaining -= 1;
  const type = candidate["type"];
  if (type === "separator") {
    return { id: candidate["id"], type: "separator" };
  }
  const children = candidate["children"] === undefined ? undefined : sanitizeList(candidate["children"], depth + 1, budget);
  return {
    id: candidate["id"],
    ...(typeof candidate["key"] === "string" ? { key: candidate["key"].slice(0, MAX_LABEL) } : {}),
    label: typeof candidate["label"] === "string" ? candidate["label"].slice(0, MAX_LABEL) : "",
    enabled: candidate["enabled"] !== false,
    ...(candidate["checked"] === true ? { checked: true } : {}),
    ...(type === "checkbox" || type === "radio" ? { type } : {}),
    ...(children === undefined ? {} : { children }),
  };
}

export interface MessageSheetInput {
  /** Bold headline. */
  readonly title: string;
  /** Explanatory text under the headline. */
  readonly message: string;
  readonly okLabel: string;
  readonly cancelLabel?: string;
  /** No Cancel button (an alert). */
  readonly hideCancel?: boolean;
  /** A destructive action: Cancel becomes the default and the action is never Enter's target. */
  readonly danger?: boolean;
  /** "Do not ask again" style checkbox. */
  readonly checkboxLabel?: string;
}

export interface MessageSheetOptions {
  readonly type: "none" | "info" | "warning" | "question";
  readonly message: string;
  readonly detail: string;
  readonly buttons: readonly string[];
  readonly defaultId: number;
  readonly cancelId: number;
  readonly checkboxLabel?: string;
  readonly noLink: true;
}

export interface MessageSheetPlan {
  readonly options: MessageSheetOptions;
  /** Index in `options.buttons` that means "confirmed". */
  readonly confirmIndex: number;
}

/**
 * Electron's macOS layout puts the first button rightmost. A normal confirmation is
 * `[OK, Cancel]` (OK default); a destructive one is `[Cancel, Delete]` so Cancel is the default
 * and the destructive button sits to its left, as the macOS guidelines ask.
 */
export function planMessageSheet(input: MessageSheetInput): MessageSheetPlan {
  const cancel = input.cancelLabel ?? "Cancel";
  const checkbox = input.checkboxLabel === undefined ? {} : { checkboxLabel: input.checkboxLabel };
  if (input.hideCancel === true) {
    return { options: { type: "info", message: input.title, detail: input.message, buttons: [input.okLabel], defaultId: 0, cancelId: 0, noLink: true, ...checkbox }, confirmIndex: 0 };
  }
  if (input.danger === true) {
    return { options: { type: "warning", message: input.title, detail: input.message, buttons: [cancel, input.okLabel], defaultId: 0, cancelId: 0, noLink: true, ...checkbox }, confirmIndex: 1 };
  }
  return { options: { type: "question", message: input.title, detail: input.message, buttons: [input.okLabel, cancel], defaultId: 0, cancelId: 1, noLink: true, ...checkbox }, confirmIndex: 0 };
}
