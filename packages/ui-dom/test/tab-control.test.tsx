import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TabControl, type TabSpec } from "../src/tab-control.js";

afterEach(() => cleanup());

const tabs: readonly TabSpec[] = [
  { id: "details", title: "Details", content: <span>Details page</span> },
  { id: "diff", title: "Diff", content: <span>Diff page</span> },
  { id: "tree", title: "Tree", content: <span>Tree page</span>, hidden: true },
];

describe("TabControl", () => {
  it("shows only the selected page's content by default", () => {
    render(<TabControl tabs={tabs} selectedId="details" onSelect={() => undefined} />);
    expect((screen.getByText("Details page").closest("[role=tabpanel]") as HTMLElement).hidden).toBe(false);
    expect(screen.queryByText("Diff page")).toBeNull();
  });

  it("keeps inactive pages mounted (hidden) when asked, so their state survives a switch", () => {
    render(<TabControl tabs={tabs} selectedId="details" onSelect={() => undefined} keepMounted={true} />);
    const diffPage = screen.getByText("Diff page").closest("[role=tabpanel]") as HTMLElement;
    expect(diffPage.hidden).toBe(true);
  });

  it("does not render a hidden tab's button", () => {
    render(<TabControl tabs={tabs} selectedId="details" onSelect={() => undefined} />);
    expect(screen.queryByRole("tab", { name: "Tree" })).toBeNull();
  });

  it("selects a tab on click", () => {
    const onSelect = vi.fn();
    render(<TabControl tabs={tabs} selectedId="details" onSelect={onSelect} />);
    fireEvent.click(screen.getByRole("tab", { name: "Diff" }));
    expect(onSelect).toHaveBeenCalledWith("diff");
  });

  it("moves to the next/previous visible tab with the arrow keys", () => {
    const onSelect = vi.fn();
    render(<TabControl tabs={tabs} selectedId="details" onSelect={onSelect} />);
    fireEvent.keyDown(screen.getByRole("tablist"), { key: "ArrowRight" });
    expect(onSelect).toHaveBeenCalledWith("diff");
    onSelect.mockClear();
    fireEvent.keyDown(screen.getByRole("tablist"), { key: "ArrowLeft" });
    expect(onSelect).toHaveBeenCalledWith("diff");
  });

  it("marks only the selected tab as focusable in the roving tabindex", () => {
    render(<TabControl tabs={tabs} selectedId="diff" onSelect={() => undefined} />);
    expect(screen.getByRole("tab", { name: "Details" }).getAttribute("tabindex")).toBe("-1");
    expect(screen.getByRole("tab", { name: "Diff" }).getAttribute("tabindex")).toBe("0");
  });
});
