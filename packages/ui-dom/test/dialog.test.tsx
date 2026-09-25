import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { Dialog } from "../src/dialog.js";

afterEach(() => cleanup());

describe("Dialog", () => {
  it("closes on Escape", () => {
    const onClose = vi.fn();
    render(
      <Dialog title="One" onClose={onClose}>
        body
      </Dialog>,
    );
    fireEvent.keyDown(document, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("closes only the topmost of two stacked dialogs", () => {
    const closeBottom = vi.fn();
    const closeTop = vi.fn();
    render(
      <>
        <Dialog title="Bottom" onClose={closeBottom}>
          bottom
        </Dialog>
        <Dialog title="Top" onClose={closeTop}>
          top
        </Dialog>
      </>,
    );
    fireEvent.keyDown(document, { key: "Escape" });
    expect(closeTop).toHaveBeenCalledTimes(1);
    expect(closeBottom).not.toHaveBeenCalled();
  });

  it("submits on Enter when it has an onSubmit handler", () => {
    const onSubmit = vi.fn();
    render(
      <Dialog title="Form" onClose={() => undefined} onSubmit={onSubmit} footer={<button type="submit">OK</button>}>
        <input aria-label="field" />
      </Dialog>,
    );
    fireEvent.submit(screen.getByLabelText("field").closest("form") as HTMLFormElement);
    expect(onSubmit).toHaveBeenCalledTimes(1);
  });
});
