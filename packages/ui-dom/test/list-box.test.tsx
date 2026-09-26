import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { ListBox, type ListBoxItem } from "../src/list-box.js";

afterEach(() => cleanup());

const items: readonly ListBoxItem[] = [
  { id: "a", content: "Alpha" },
  { id: "b", content: "Bravo" },
  { id: "c", content: "Charlie", disabled: true },
];

describe("ListBox", () => {
  it("selects an item on click", () => {
    const onSelect = vi.fn();
    render(<ListBox items={items} selectedIds={new Set()} onSelect={onSelect} />);
    fireEvent.click(screen.getByText("Alpha"));
    expect(onSelect).toHaveBeenCalledWith(["a"]);
  });

  it("ignores a click on a disabled item", () => {
    const onSelect = vi.fn();
    render(<ListBox items={items} selectedIds={new Set()} onSelect={onSelect} />);
    fireEvent.click(screen.getByText("Charlie"));
    expect(onSelect).not.toHaveBeenCalled();
  });

  it("toggles membership on ctrl/cmd-click when multi-select is on", () => {
    const onSelect = vi.fn();
    render(<ListBox items={items} selectedIds={new Set(["a"])} onSelect={onSelect} multiSelect={true} />);
    fireEvent.click(screen.getByText("Bravo"), { metaKey: true });
    expect(onSelect).toHaveBeenCalledWith(expect.arrayContaining(["a", "b"]));
  });

  it("moves the active row with the arrow keys", () => {
    const onSelect = vi.fn();
    render(<ListBox items={items} selectedIds={new Set(["a"])} onSelect={onSelect} />);
    fireEvent.keyDown(screen.getByRole("listbox"), { key: "ArrowDown" });
    expect(onSelect).toHaveBeenCalledWith(["b"]);
  });

  it("activates an item on double-click", () => {
    const onActivate = vi.fn();
    render(<ListBox items={items} selectedIds={new Set()} onSelect={() => undefined} onActivate={onActivate} />);
    fireEvent.doubleClick(screen.getByText("Alpha"));
    expect(onActivate).toHaveBeenCalledWith("a");
  });

  it("shows the empty message only when there are no items", () => {
    render(<ListBox items={[]} selectedIds={new Set()} onSelect={() => undefined} emptyMessage="Nothing to show" />);
    expect(screen.getByText("Nothing to show")).toBeTruthy();
  });

  it("marks the selected option for assistive tech", () => {
    render(<ListBox items={items} selectedIds={new Set(["b"])} onSelect={() => undefined} />);
    expect(screen.getByText("Bravo").closest("[role=option]")?.getAttribute("aria-selected")).toBe("true");
    expect(screen.getByText("Alpha").closest("[role=option]")?.getAttribute("aria-selected")).toBe("false");
  });
});
