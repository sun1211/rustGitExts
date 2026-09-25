import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { Popover, placePopover } from "../src/popover.js";

afterEach(() => cleanup());

describe("placePopover", () => {
  const viewport = { width: 1000, height: 800 };
  it("sits under the anchor, left-aligned", () => {
    expect(placePopover({ left: 100, bottom: 50 }, { width: 200, height: 100 }, viewport)).toEqual({ left: 100, top: 54 });
  });
  it("slides back inside the right edge", () => {
    expect(placePopover({ left: 950, bottom: 50 }, { width: 200, height: 100 }, viewport).left).toBe(792);
  });
  it("flips above when there is no room below", () => {
    const placed = placePopover({ left: 100, bottom: 780 }, { width: 200, height: 300 }, viewport);
    expect(placed.top).toBeLessThan(780);
  });
});

describe("Popover", () => {
  it("renders its content and closes on Escape", () => {
    const onClose = vi.fn();
    const anchor = document.createElement("button");
    document.body.appendChild(anchor);
    render(
      <Popover anchor={anchor} onClose={onClose} ariaLabel="Branches">
        <input aria-label="Search" />
      </Popover>,
    );
    expect(screen.getByRole("dialog", { name: "Branches" })).toBeTruthy();
    fireEvent.keyDown(document, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("closes on a click outside but not on the anchor or inside", () => {
    const onClose = vi.fn();
    const anchor = document.createElement("button");
    document.body.appendChild(anchor);
    render(
      <Popover anchor={anchor} onClose={onClose} ariaLabel="Branches">
        <button type="button">inside</button>
      </Popover>,
    );
    fireEvent.pointerDown(screen.getByText("inside"));
    fireEvent.pointerDown(anchor);
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.pointerDown(document.body);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("does not listen for Escape while closed (it must not steal the key from dialogs)", () => {
    render(
      <Popover anchor={undefined} onClose={() => undefined} ariaLabel="x">
        content
      </Popover>,
    );
    const seen = vi.fn();
    document.addEventListener("keydown", seen);
    fireEvent.keyDown(document, { key: "Escape" });
    document.removeEventListener("keydown", seen);
    expect(seen).toHaveBeenCalledTimes(1);
  });

  it("renders nothing without an anchor", () => {
    render(
      <Popover anchor={undefined} onClose={() => undefined} ariaLabel="x">
        content
      </Popover>,
    );
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});
