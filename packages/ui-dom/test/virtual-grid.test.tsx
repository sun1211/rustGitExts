import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { cleanup, render } from "@testing-library/react";
import { useCallback } from "react";
import { VirtualGrid, type GridColumn, type GridRowState } from "../src/virtual-grid.js";

beforeAll(() => {
  // jsdom has no ResizeObserver: the grid only needs it to measure, and renders its first rows without
  globalThis.ResizeObserver = class {
    observe(): void {}
    unobserve(): void {}
    disconnect(): void {}
  } as unknown as typeof ResizeObserver;
});

afterEach(() => cleanup());

const COLUMNS: readonly GridColumn[] = [{ id: "name", title: "Name", width: 100 }];

/** The rows in which `renderCell` was called since the last reset, to tell which rows re-rendered. */
function Harness(props: { readonly selected: ReadonlySet<number>; readonly calls: number[]; readonly seenStates: GridRowState[] }) {
  // A renderCell whose identity does not depend on the selection, as the revision grid's now is
  const renderCell = useCallback(
    (_column: GridColumn, index: number, rowState: GridRowState) => {
      props.calls.push(index);
      props.seenStates.push(rowState);
      return `row ${index}${rowState.isSelected ? " (selected)" : ""}`;
    },
    // The arrays are test bookkeeping that never change identity
    [props.calls, props.seenStates],
  );
  return <VirtualGrid rowCount={100} rowHeight={24} columns={COLUMNS} renderCell={renderCell} selectedIndexes={props.selected} showHeader={false} overscan={2} />;
}

describe("VirtualGrid renderCell row state", () => {
  it("passes each row its own isSelected as the third argument", () => {
    const calls: number[] = [];
    const states: GridRowState[] = [];
    const view = render(<Harness selected={new Set([1])} calls={calls} seenStates={states} />);
    expect(view.container.querySelector('[data-row-index="1"]')?.textContent).toBe("row 1 (selected)");
    expect(view.container.querySelector('[data-row-index="0"]')?.textContent).toBe("row 0");
  });

  it("a selection change re-renders exactly the two rows whose flag flipped when renderCell keeps its identity", () => {
    const calls: number[] = [];
    const states: GridRowState[] = [];
    const view = render(<Harness selected={new Set([1])} calls={calls} seenStates={states} />);
    calls.length = 0;
    // ↓: row 1 loses the selection, row 2 gains it
    view.rerender(<Harness selected={new Set([2])} calls={calls} seenStates={states} />);
    expect([...new Set(calls)].sort()).toEqual([1, 2]);
    expect(view.container.querySelector('[data-row-index="2"]')?.textContent).toBe("row 2 (selected)");
    expect(view.container.querySelector('[data-row-index="1"]')?.textContent).toBe("row 1");
  });

  it("a render that changes nothing a row shows renders no row", () => {
    const calls: number[] = [];
    const states: GridRowState[] = [];
    const selected = new Set([1]);
    const view = render(<Harness selected={selected} calls={calls} seenStates={states} />);
    calls.length = 0;
    view.rerender(<Harness selected={selected} calls={calls} seenStates={states} />);
    expect(calls).toEqual([]);
  });

  it("still works for a renderCell that takes two arguments", () => {
    const view = render(<VirtualGrid rowCount={3} rowHeight={24} columns={COLUMNS} renderCell={(_column, index) => `plain ${index}`} selectedIndexes={new Set()} showHeader={false} />);
    expect(view.container.querySelector('[data-row-index="2"]')?.textContent).toBe("plain 2");
  });
});
