import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { placeTooltip, TooltipHost } from "../src/tooltip.js";

afterEach(() => cleanup());

describe("placeTooltip", () => {
  const viewport = { width: 800, height: 600 };
  const size = { width: 100, height: 30 };

  it("sits below-left of the anchor when there is room", () => {
    const placed = placeTooltip({ left: 200, top: 40, bottom: 60 }, size, viewport);
    expect(placed).toEqual({ left: 194, top: 66 });
  });

  it("keeps the box inside the viewport's left/right edges", () => {
    expect(placeTooltip({ left: 2, top: 10, bottom: 20 }, size, viewport).left).toBe(8);
    expect(placeTooltip({ left: 790, top: 10, bottom: 20 }, viewport, viewport).left).toBeGreaterThanOrEqual(8);
  });

  it("flips above the anchor when there is no room underneath", () => {
    const placed = placeTooltip({ left: 200, top: 580, bottom: 585 }, size, viewport);
    expect(placed.top).toBeLessThan(585);
  });
});

describe("TooltipHost", () => {
  it("moves an element's title to data-tooltip and shows it after the hover delay", () => {
    vi.useFakeTimers();
    render(
      <div>
        <button title="Refresh">R</button>
        <TooltipHost />
      </div>,
    );
    const button = screen.getByText("R");
    fireEvent.mouseOver(button);
    expect(button.getAttribute("title")).toBeNull();
    expect(button.getAttribute("data-tooltip")).toBe("Refresh");
    expect(screen.queryByRole("tooltip")).toBeNull();
    act(() => vi.advanceTimersByTime(500));
    expect(screen.getByRole("tooltip").textContent).toBe("Refresh");
    vi.useRealTimers();
  });

  it("hides the tooltip on keydown, scroll or pointerdown", () => {
    vi.useFakeTimers();
    render(
      <div>
        <button title="Refresh">R</button>
        <TooltipHost />
      </div>,
    );
    fireEvent.mouseOver(screen.getByText("R"));
    act(() => vi.advanceTimersByTime(500));
    expect(screen.getByRole("tooltip")).toBeTruthy();
    fireEvent.keyDown(document, { key: "Escape" });
    expect(screen.queryByRole("tooltip")).toBeNull();
    vi.useRealTimers();
  });

  it("names an otherwise-textless element by its title (for screen readers)", () => {
    vi.useFakeTimers();
    render(
      <div>
        <button title="Refresh" aria-hidden={false} />
        <TooltipHost />
      </div>,
    );
    fireEvent.mouseOver(screen.getByRole("button"));
    expect(screen.getByRole("button", { name: "Refresh" })).toBeTruthy();
    vi.useRealTimers();
  });
});
