import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { ToolStrip } from "../src/tool-strip.js";

afterEach(() => cleanup());

describe("ToolStrip accessibility", () => {
  it("names an icon-only button by its tooltip", () => {
    render(<ToolStrip label="Main" items={[{ kind: "button", id: "refresh", icon: "Reload", tooltip: "Refresh (F5)" }]} />);
    expect(screen.getByRole("button", { name: "Refresh (F5)" })).toBeTruthy();
  });

  it("keeps the visible text as the name of a button that shows its label", () => {
    render(<ToolStrip label="Main" items={[{ kind: "button", id: "push", label: "Push", display: "both", tooltip: "Push…" }]} />);
    expect(screen.getByRole("button", { name: "Push" })).toBeTruthy();
  });

  it("is a labelled toolbar", () => {
    render(<ToolStrip label="Main toolbar" items={[]} />);
    expect(screen.getByRole("toolbar", { name: "Main toolbar" })).toBeTruthy();
  });
});
