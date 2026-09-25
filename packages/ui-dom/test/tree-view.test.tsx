import { describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach } from "vitest";
import { TreeView, flattenTree, type TreeNodeSpec } from "../src/tree-view.js";

const nodes: readonly TreeNodeSpec[] = [
  { id: "a", label: "A", children: [{ id: "a1", label: "A1" }, { id: "a2", label: "A2", children: [{ id: "a2x", label: "A2X" }] }] },
  { id: "b", label: "B" },
];

afterEach(() => cleanup());

describe("flattenTree", () => {
  it("lists only the children of expanded nodes, with their depth", () => {
    const flat = flattenTree(nodes, new Set(["a"]));
    expect(flat.map((item) => `${item.depth}:${item.node.id}`)).toEqual(["0:a", "1:a1", "1:a2", "0:b"]);
  });

  it("reports expansion only for nodes that have children", () => {
    const flat = flattenTree(nodes, new Set(["a", "b"]));
    const b = flat.find((item) => item.node.id === "b");
    expect(b?.hasChildren).toBe(false);
    expect(b?.isExpanded).toBe(false);
  });

  it("shows nothing below a collapsed ancestor even if a descendant is marked expanded", () => {
    const flat = flattenTree(nodes, new Set(["a2"]));
    expect(flat.map((item) => item.node.id)).toEqual(["a", "b"]);
  });
});

describe("TreeView", () => {
  it("asks to toggle a node when its twisty is clicked, without selecting it", () => {
    const onToggle = vi.fn();
    const onSelect = vi.fn();
    const { container } = render(<TreeView nodes={nodes} expandedIds={new Set()} onToggle={onToggle} selectedIds={new Set()} onSelect={onSelect} />);
    const twisty = container.querySelector("[data-node-id='a'] .ui-tree-twisty");
    expect(twisty).not.toBeNull();
    fireEvent.click(twisty as Element);
    expect(onToggle).toHaveBeenCalledWith("a", true);
    expect(onSelect).not.toHaveBeenCalled();
  });

  it("selects a node on click", () => {
    const onSelect = vi.fn();
    render(<TreeView nodes={nodes} expandedIds={new Set()} onToggle={() => undefined} selectedIds={new Set()} onSelect={onSelect} />);
    fireEvent.click(screen.getByText("B"));
    expect(onSelect).toHaveBeenCalledWith(["b"], expect.objectContaining({ id: "b" }));
  });
});
