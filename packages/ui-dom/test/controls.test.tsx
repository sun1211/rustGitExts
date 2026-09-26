import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import {
  Banner,
  Button,
  CheckBox,
  ComboBox,
  FormRow,
  GroupBox,
  LinkButton,
  NumberBox,
  ProgressBar,
  RadioGroup,
  SearchField,
  Select,
  Spinner,
  TextArea,
  TextBox,
} from "../src/controls.js";

afterEach(() => cleanup());

describe("Button", () => {
  it("names an icon-only button by its title (it has no visible text)", () => {
    render(<Button icon="Reload" title="Refresh" />);
    expect(screen.getByRole("button", { name: "Refresh" })).toBeTruthy();
  });

  it("calls onClick, and does not when disabled", () => {
    const onClick = vi.fn();
    const { rerender } = render(<Button label="Push" onClick={onClick} />);
    fireEvent.click(screen.getByRole("button", { name: "Push" }));
    expect(onClick).toHaveBeenCalledTimes(1);
    rerender(<Button label="Push" onClick={onClick} disabled={true} />);
    expect((screen.getByRole("button", { name: "Push" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("strips a mnemonic ampersand from its label", () => {
    render(<Button label="&Commit" />);
    expect(screen.getByRole("button", { name: "Commit" })).toBeTruthy();
  });
});

describe("LinkButton", () => {
  it("is a button styled as a link, and calls onClick", () => {
    const onClick = vi.fn();
    render(<LinkButton onClick={onClick}>Show details</LinkButton>);
    fireEvent.click(screen.getByRole("button", { name: "Show details" }));
    expect(onClick).toHaveBeenCalledTimes(1);
  });
});

describe("CheckBox", () => {
  it("reports the next checked state on toggle", () => {
    const onValueChange = vi.fn();
    render(<CheckBox label="Amend" checked={false} onValueChange={onValueChange} />);
    fireEvent.click(screen.getByRole("checkbox", { name: "Amend" }));
    expect(onValueChange).toHaveBeenCalledWith(true);
  });

  it("cannot be toggled when disabled", () => {
    render(<CheckBox label="Amend" checked={false} onValueChange={() => undefined} disabled={true} />);
    expect((screen.getByRole("checkbox", { name: "Amend" }) as HTMLInputElement).disabled).toBe(true);
  });
});

describe("RadioGroup", () => {
  const options = [
    { value: "soft", label: "Soft" },
    { value: "hard", label: "Hard" },
  ] as const;

  it("is a labelled group of mutually exclusive radios", () => {
    render(<RadioGroup value="soft" options={options} onValueChange={() => undefined} />);
    const group = screen.getByRole("radiogroup");
    expect(group.querySelectorAll("input[type=radio]")).toHaveLength(2);
    expect((screen.getByRole("radio", { name: "Soft" }) as HTMLInputElement).checked).toBe(true);
    expect((screen.getByRole("radio", { name: "Hard" }) as HTMLInputElement).checked).toBe(false);
  });

  it("reports the chosen value when another option is picked", () => {
    const onValueChange = vi.fn();
    render(<RadioGroup value="soft" options={options} onValueChange={onValueChange} />);
    fireEvent.click(screen.getByRole("radio", { name: "Hard" }));
    expect(onValueChange).toHaveBeenCalledWith("hard");
  });

  it("does not offer a disabled option for selection", () => {
    const disabledOptions = [options[0], { ...options[1], disabled: true }];
    render(<RadioGroup value="soft" options={disabledOptions} onValueChange={() => undefined} />);
    expect((screen.getByRole("radio", { name: "Hard" }) as HTMLInputElement).disabled).toBe(true);
  });
});

describe("TextBox", () => {
  it("reports its next value while typing", () => {
    const onValueChange = vi.fn();
    render(<TextBox value="" onValueChange={onValueChange} ariaLabel="Branch name" />);
    fireEvent.change(screen.getByLabelText("Branch name"), { target: { value: "feature/x" } });
    expect(onValueChange).toHaveBeenCalledWith("feature/x");
  });

  it("marks a failed-validation field for assistive tech and styling", () => {
    render(<TextBox value="bad name" onValueChange={() => undefined} ariaLabel="Branch name" invalid={true} />);
    expect(screen.getByLabelText("Branch name").getAttribute("aria-invalid")).toBe("true");
  });

  it("calls onEnter when Enter is pressed, and does not add a newline", () => {
    const onEnter = vi.fn();
    render(<TextBox value="main" onValueChange={() => undefined} ariaLabel="Ref" onEnter={onEnter} />);
    fireEvent.keyDown(screen.getByLabelText("Ref"), { key: "Enter" });
    expect(onEnter).toHaveBeenCalledTimes(1);
  });

  it("turns off spellcheck, autocorrect and autocapitalize (names, paths, refs, URLs)", () => {
    render(<TextBox value="" onValueChange={() => undefined} ariaLabel="Path" />);
    const input = screen.getByLabelText("Path");
    expect(input.getAttribute("spellcheck")).toBe("false");
    expect(input.getAttribute("autocorrect")).toBe("off");
    expect(input.getAttribute("autocapitalize")).toBe("off");
  });
});

describe("TextArea", () => {
  it("opts in to spellcheck and sentence capitalization for prose fields", () => {
    render(<TextArea value="" onValueChange={() => undefined} ariaLabel="Commit message" spellCheck={true} />);
    const area = screen.getByLabelText("Commit message");
    expect(area.getAttribute("spellcheck")).toBe("true");
    expect(area.getAttribute("autocapitalize")).toBe("sentences");
  });

  it("keeps spellcheck off for code-like text by default", () => {
    render(<TextArea value="" onValueChange={() => undefined} ariaLabel="Patch" />);
    expect(screen.getByLabelText("Patch").getAttribute("spellcheck")).toBe("false");
  });
});

describe("NumberBox", () => {
  it("reports only finite numeric input, honoring min/max as attributes", () => {
    const onValueChange = vi.fn();
    render(<NumberBox value={13} min={10} max={24} onValueChange={onValueChange} ariaLabel="Font size" />);
    const input = screen.getByLabelText("Font size");
    expect(input.getAttribute("min")).toBe("10");
    expect(input.getAttribute("max")).toBe("24");
    fireEvent.change(input, { target: { value: "18" } });
    expect(onValueChange).toHaveBeenCalledWith(18);
  });
});

describe("Select", () => {
  it("lists its options and reports the chosen value", () => {
    const onValueChange = vi.fn();
    const options = [
      { value: "unified", label: "Unified" },
      { value: "split", label: "Split" },
    ] as const;
    render(<Select value="unified" options={options} onValueChange={onValueChange} ariaLabel="Diff layout" />);
    const select = screen.getByLabelText("Diff layout");
    expect((select as HTMLSelectElement).value).toBe("unified");
    fireEvent.change(select, { target: { value: "split" } });
    expect(onValueChange).toHaveBeenCalledWith("split");
  });
});

describe("ComboBox", () => {
  it("is a free-text field offering its options as suggestions via a datalist", () => {
    const onValueChange = vi.fn();
    render(<ComboBox value="origin" options={["origin", "upstream"]} onValueChange={onValueChange} ariaLabel="Remote" />);
    const input = screen.getByLabelText("Remote");
    expect(input.getAttribute("list")).not.toBeNull();
    fireEvent.change(input, { target: { value: "fork" } });
    expect(onValueChange).toHaveBeenCalledWith("fork");
  });
});

describe("GroupBox and FormRow", () => {
  it("renders a titled fieldset", () => {
    render(
      <GroupBox title="Author">
        <span>content</span>
      </GroupBox>,
    );
    expect(screen.getByRole("group", { name: "Author" })).toBeTruthy();
  });

  it("pairs a label with its field, and shows a hint", () => {
    render(
      <FormRow label="Name" hint="Required">
        <input aria-label="Name" />
      </FormRow>,
    );
    expect(screen.getByText("Name")).toBeTruthy();
    expect(screen.getByText("Required")).toBeTruthy();
  });
});

describe("SearchField", () => {
  it("reports its next value while typing", () => {
    const onValueChange = vi.fn();
    render(<SearchField value="" onValueChange={onValueChange} ariaLabel="Filter commits" />);
    fireEvent.change(screen.getByLabelText("Filter commits"), { target: { value: "fix" } });
    expect(onValueChange).toHaveBeenCalledWith("fix");
  });
});

describe("Spinner", () => {
  it("is a labelled status indicator", () => {
    render(<Spinner label="Loading" />);
    expect(screen.getByRole("status", { name: "Loading" })).toBeTruthy();
  });
});

describe("Banner", () => {
  it("shows its message and runs an action's onClick", () => {
    const onClick = vi.fn();
    render(<Banner tone="warning" message="Merge in progress" actions={[{ id: "continue", label: "Continue", onClick }]} testId="repo-state-banner" />);
    expect(screen.getByText("Merge in progress")).toBeTruthy();
    fireEvent.click(screen.getByTestId("banner-continue"));
    expect(onClick).toHaveBeenCalledTimes(1);
  });

  it("disables an action on request", () => {
    render(<Banner message="Push failed" actions={[{ id: "retry", label: "Retry", onClick: () => undefined, disabled: true }]} />);
    expect((screen.getByTestId("banner-retry") as HTMLButtonElement).disabled).toBe(true);
  });
});

describe("ProgressBar", () => {
  it("is indeterminate with no value", () => {
    render(<ProgressBar />);
    expect(screen.getByRole("progressbar").getAttribute("aria-valuenow")).toBeNull();
  });

  it("reports a clamped 0..100 percent for a determinate value", () => {
    render(<ProgressBar value={1.4} />);
    expect(screen.getByRole("progressbar").getAttribute("aria-valuenow")).toBe("100");
  });
});
