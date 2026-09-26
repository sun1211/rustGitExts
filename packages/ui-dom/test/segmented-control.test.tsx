import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { SegmentedControl, type SegmentedOption } from "../src/segmented-control.js";

afterEach(() => cleanup());

const options: readonly SegmentedOption<"unified" | "split">[] = [
  { id: "unified", label: "Unified" },
  { id: "split", label: "Split" },
];

describe("SegmentedControl", () => {
  it("is a labelled radiogroup of pill buttons", () => {
    render(<SegmentedControl options={options} value="unified" onValueChange={() => undefined} ariaLabel="Diff layout" />);
    const group = screen.getByRole("radiogroup", { name: "Diff layout" });
    expect(group.querySelectorAll("[role=radio]")).toHaveLength(2);
  });

  it("marks only the current value as checked", () => {
    render(<SegmentedControl options={options} value="split" onValueChange={() => undefined} ariaLabel="Diff layout" />);
    expect(screen.getByRole("radio", { name: "Unified" }).getAttribute("aria-checked")).toBe("false");
    expect(screen.getByRole("radio", { name: "Split" }).getAttribute("aria-checked")).toBe("true");
  });

  it("reports the clicked option's id", () => {
    const onValueChange = vi.fn();
    render(<SegmentedControl options={options} value="unified" onValueChange={onValueChange} ariaLabel="Diff layout" />);
    fireEvent.click(screen.getByRole("radio", { name: "Split" }));
    expect(onValueChange).toHaveBeenCalledWith("split");
  });

  it("derives each segment's test id from the group's", () => {
    render(<SegmentedControl options={options} value="unified" onValueChange={() => undefined} ariaLabel="Diff layout" testId="diff-layout" />);
    expect(screen.getByTestId("diff-layout-unified")).toBeTruthy();
    expect(screen.getByTestId("diff-layout-split")).toBeTruthy();
  });
});
