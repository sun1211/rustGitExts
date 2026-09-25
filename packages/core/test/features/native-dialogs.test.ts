import { describe, expect, it } from "vitest";
import { planMessageSheet, sanitizeContextMenu } from "../../src/features/native-dialogs.js";

describe("planMessageSheet", () => {
  it("puts OK first (rightmost and default) for a normal confirmation", () => {
    const plan = planMessageSheet({ title: "Reset?", message: "m", okLabel: "Reset" });
    expect(plan.options.buttons).toEqual(["Reset", "Cancel"]);
    expect(plan.options.defaultId).toBe(0);
    expect(plan.options.cancelId).toBe(1);
    expect(plan.confirmIndex).toBe(0);
    expect(plan.options.type).toBe("question");
  });

  it("makes Cancel the default for a destructive action, which sits to its left", () => {
    const plan = planMessageSheet({ title: "Delete?", message: "m", okLabel: "Delete", danger: true });
    expect(plan.options.buttons).toEqual(["Cancel", "Delete"]);
    expect(plan.options.defaultId).toBe(0);
    expect(plan.options.cancelId).toBe(0);
    expect(plan.confirmIndex).toBe(1);
    expect(plan.options.type).toBe("warning");
  });

  it("has a single OK button for an alert, and carries the checkbox label", () => {
    const plan = planMessageSheet({ title: "Done", message: "m", okLabel: "OK", hideCancel: true, checkboxLabel: "Do not ask again" });
    expect(plan.options.buttons).toEqual(["OK"]);
    expect(plan.options.checkboxLabel).toBe("Do not ask again");
  });
});

describe("sanitizeContextMenu", () => {
  it("keeps well-formed items, submenus, separators and flags", () => {
    const result = sanitizeContextMenu([
      { id: "a", label: "A", checked: true, type: "checkbox" },
      { id: "s", type: "separator" },
      { id: "sub", label: "Sub", children: [{ id: "b", label: "B", enabled: false }] },
    ]);
    expect(result).toEqual([
      { id: "a", label: "A", enabled: true, checked: true, type: "checkbox" },
      { id: "s", type: "separator" },
      { id: "sub", label: "Sub", enabled: true, children: [{ id: "b", label: "B", enabled: false }] },
    ]);
  });

  it("drops malformed input instead of trusting it", () => {
    expect(sanitizeContextMenu("x")).toEqual([]);
    expect(sanitizeContextMenu([null, 3, { label: "no id" }, { id: 5 }])).toEqual([]);
  });

  it("bounds depth, size and label length", () => {
    let deep: unknown = [{ id: "leaf", label: "leaf" }];
    for (let i = 0; i < 20; i += 1) {
      deep = [{ id: `n${i}`, label: "n", children: deep }];
    }
    expect(JSON.stringify(sanitizeContextMenu(deep)).includes("leaf")).toBe(false);
    const many = Array.from({ length: 1000 }, (_, i) => ({ id: `i${i}`, label: "x" }));
    expect(sanitizeContextMenu(many).length).toBe(400);
    expect(sanitizeContextMenu([{ id: "a", label: "x".repeat(5000) }])[0]?.label?.length).toBe(400);
  });
});
