import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { SplitContainer } from "../src/split-container.js";

afterEach(() => cleanup());

describe("SplitContainer", () => {
  it("renders both panes and a separator between them", () => {
    render(<SplitContainer direction="row" size={200} onSizeChange={() => undefined} first={<span>Tree</span>} second={<span>Grid</span>} testId="browse-split" />);
    expect(screen.getByText("Tree")).toBeTruthy();
    expect(screen.getByText("Grid")).toBeTruthy();
    expect(screen.getByRole("separator")).toBeTruthy();
    expect(screen.getByTestId("browse-split")).toBeTruthy();
  });

  it("marks a row split's separator vertical, and a column split's horizontal", () => {
    const { rerender } = render(<SplitContainer direction="row" size={200} onSizeChange={() => undefined} first={<span />} second={<span />} />);
    expect(screen.getByRole("separator").getAttribute("aria-orientation")).toBe("vertical");
    rerender(<SplitContainer direction="column" size={200} onSizeChange={() => undefined} first={<span />} second={<span />} />);
    expect(screen.getByRole("separator").getAttribute("aria-orientation")).toBe("horizontal");
  });

  it("hides the collapsed pane and its separator entirely", () => {
    render(<SplitContainer direction="row" size={200} onSizeChange={() => undefined} first={<span>Tree</span>} second={<span>Grid</span>} collapsed="first" />);
    expect(screen.queryByText("Tree")).toBeNull();
    expect(screen.getByText("Grid")).toBeTruthy();
    expect(screen.queryByRole("separator")).toBeNull();
  });

  it("grows the fixed pane on the arrow key that moves the splitter toward it", () => {
    // jsdom lays out nothing, so stub the container's rect to give the splitter room to move.
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({ width: 1000, height: 600, left: 0, top: 0, right: 1000, bottom: 600, x: 0, y: 0, toJSON: () => undefined });
    const onSizeChange = vi.fn();
    render(<SplitContainer direction="row" size={200} onSizeChange={onSizeChange} fixedPanel="first" first={<span />} second={<span />} />);
    fireEvent.keyDown(screen.getByRole("separator"), { key: "ArrowRight" });
    expect(onSizeChange).toHaveBeenCalledWith(216);
    fireEvent.keyDown(screen.getByRole("separator"), { key: "ArrowLeft" });
    expect(onSizeChange).toHaveBeenCalledWith(184);
    vi.restoreAllMocks();
  });
});
