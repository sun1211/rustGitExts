import { describe, expect, it, vi } from "vitest";
import { toNativeMenu } from "../src/native-menu-host.js";
import { separator, type MenuEntry } from "../src/menu-model.js";

describe("toNativeMenu", () => {
  it("describes items, separators, submenus and check marks without leaking callbacks", () => {
    const entries: readonly MenuEntry[] = [
      { id: "a", label: "&Copy", onSelect: () => undefined },
      separator("s"),
      { id: "b", label: "Show", checked: true, onSelect: () => undefined },
      { id: "c", label: "More", children: [{ id: "d", label: "Deep", disabled: true }] },
    ];
    const plan = toNativeMenu(entries);
    expect(plan.items).toEqual([
      { id: "0", key: "a", label: "Copy", enabled: true },
      { id: "1", type: "separator" },
      { id: "2", key: "b", label: "Show", enabled: true, checked: true, type: "checkbox" },
      { id: "3", key: "c", label: "More", enabled: true, children: [{ id: "3.0", key: "d", label: "Deep", enabled: false }] },
    ]);
    expect(JSON.stringify(plan.items)).not.toContain("onSelect");
  });

  it("runs the callback of the chosen id and ignores unknown ids", () => {
    const first = vi.fn();
    const nested = vi.fn();
    const plan = toNativeMenu([
      { id: "a", label: "A", onSelect: first },
      { id: "m", label: "M", children: [{ id: "n", label: "N", onSelect: nested }] },
    ]);
    plan.run("1.0");
    plan.run("nope");
    expect(nested).toHaveBeenCalledTimes(1);
    expect(first).not.toHaveBeenCalled();
    plan.run("0");
    expect(first).toHaveBeenCalledTimes(1);
  });

  it("marks unchecked check items as checkboxes too (so the OS reserves the check column)", () => {
    expect(toNativeMenu([{ id: "x", label: "X", checked: false }]).items[0]).toEqual({ id: "0", key: "x", label: "X", enabled: true, type: "checkbox" });
  });
});
