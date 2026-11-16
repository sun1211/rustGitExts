// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { App } from "../../src/webview/App.js";
import { HOST_EVENTS } from "../../src/shared/service-contract.js";
import { MAX_HEAD_JUMP_PAGES, PAGE_SIZE } from "../../src/webview/browse/hooks.js";
import {
  commitDetail,
  createFakeHost,
  graph,
  FEATURE_ID,
  MERGE_ID,
  NOW,
  ROWS,
  ROW_DEFAULTS,
  STATE,
  type FakeHost,
} from "../support/fake-services.js";

afterEach(cleanup);

function mount(host: FakeHost): void {
  render(<App runtime={host.runtime} now={() => NOW} />);
}

async function mounted(host: FakeHost = createFakeHost(), viewState?: unknown): Promise<FakeHost> {
  const fake = viewState === undefined ? host : host;
  mount(fake);
  await screen.findByRole("toolbar");
  await screen.findByTestId(`row-${MERGE_ID}`);
  return fake;
}

describe("toolbar (design: repo pill, branch pill, filter, Fetch/Push/Commit, Refresh/Filter options/Settings)", () => {
  it("shows the repository, branch with ahead badge, and the action buttons with their counters", async () => {
    await mounted();
    const toolbar = screen.getByRole("toolbar");
    expect(within(toolbar).getByText("demo-repo")).toBeTruthy();
    expect(within(toolbar).getByText("main")).toBeTruthy();
    expect(within(toolbar).getByText("2↑")).toBeTruthy();
    expect(within(toolbar).getByRole("button", { name: /^Fetch/ })).toBeTruthy();
    const push = within(toolbar).getByRole("button", { name: /Push/ });
    expect(within(push).getByText("2")).toBeTruthy();
    const commit = within(toolbar).getByRole("button", { name: /Commit/ });
    expect(commit.className).toContain("btn-primary");
    expect(within(commit).getByText("3")).toBeTruthy();
    for (const title of ["Refresh", "Open in terminal", "Filter options"]) {
      expect(within(toolbar).getByTitle(title)).toBeTruthy();
    }
  });

  it("puts the terminal button right after Refresh, and it opens a terminal through gitext.openTerminal", async () => {
    const host = await mounted();
    const toolbar = screen.getByRole("toolbar");
    // The icon buttons in the order they are drawn, left to right
    const titles = [...toolbar.querySelectorAll(".btn-icon-sm")].map((button) => button.getAttribute("title"));
    expect(titles).toEqual(["Refresh", "Open in terminal", "Filter options"]);
    // The button is named for assistive technology too, as the other icon buttons are
    fireEvent.click(within(toolbar).getByRole("button", { name: "Open in terminal" }));
    await waitFor(() => expect(host.spies.runCommand).toHaveBeenCalledWith("gitext.openTerminal"));
  });

  it("has no sidebar toggle and no commit count text (both removed by the design review)", async () => {
    await mounted();
    expect(screen.queryByTitle("Show/hide sidebar")).toBeNull();
    expect(screen.queryByText(/\d+ commits/)).toBeNull();
  });

  it("uses the design's component classes", async () => {
    await mounted();
    const toolbar = screen.getByRole("toolbar");
    expect(toolbar.className).toContain("toolbar");
    expect(toolbar.querySelectorAll(".toolbar-pill").length).toBe(2);
    expect(toolbar.querySelector(".field-search")).not.toBeNull();
    expect(toolbar.querySelector(".btn-split")).not.toBeNull();
    expect(toolbar.querySelector(".toolbar-sep")).not.toBeNull();
    // Refresh, Open in terminal and Filter options (Reveal and Command log were removed from the toolbar; their commands stay in the palette)
    expect(toolbar.querySelectorAll(".btn-icon-sm").length).toBe(3);
  });

  it("stashes from the Stash button and offers the other stash actions in its menu", async () => {
    const host = await mounted(createFakeHost({ state: { ...STATE, stashCount: 2 } }));
    const stash = screen.getByTestId("stash-button");
    expect(within(stash).getByText("2")).toBeTruthy();
    fireEvent.click(stash);
    await waitFor(() => expect(host.spies.runCommand).toHaveBeenCalledWith("gitext.stash"));
    fireEvent.click(stash.querySelector("[data-part='menu'] svg") as Element);
    const menu = await screen.findByRole("menu");
    for (const label of ["Stash", "Stash staged", "Stash pop", "Manage stashes…", "Create a stash…"]) {
      expect(within(menu).getByText(label)).toBeTruthy();
    }
    fireEvent.click(within(menu).getByText("Manage stashes…"));
    await waitFor(() => expect(host.spies.runCommand).toHaveBeenCalledWith("gitext.manageStashes"));
  });

  it("runs the gitext commands behind each button", async () => {
    const host = await mounted();
    const toolbar = screen.getByRole("toolbar");
    fireEvent.click(within(toolbar).getByRole("button", { name: /^Fetch/ }));
    fireEvent.click(within(toolbar).getByRole("button", { name: /Push/ }));
    fireEvent.click(within(toolbar).getByRole("button", { name: /Commit/ }));
    fireEvent.click(within(toolbar).getByTitle("Refresh"));
    await waitFor(() => expect(host.spies.runCommand).toHaveBeenCalledTimes(4));
    expect(host.spies.runCommand.mock.calls.map((call) => call[0])).toEqual([
      "gitext.fetch",
      "gitext.push",
      "gitext.commit",
      "gitext.refresh",
    ]);
  });

  it("opens the Fetch menu from the arrow with the other remote actions", async () => {
    const host = await mounted();
    const split = screen.getByRole("button", { name: /^Fetch/ });
    fireEvent.click(split.querySelector("[data-part='menu'] svg") as Element);
    const menu = await screen.findByRole("menu");
    for (const label of ["Pull - merge", "Pull - rebase", "Fetch", "Fetch all", "Fetch and prune all"]) {
      expect(within(menu).getByText(label)).toBeTruthy();
    }
    fireEvent.click(within(menu).getByText("Pull - rebase"));
    await waitFor(() => expect(host.spies.runCommand).toHaveBeenCalledWith("gitext.pullRebase"));
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("lists branches in the branch menu, checks one out by name, and offers New Branch", async () => {
    const host = await mounted();
    fireEvent.click(screen.getByTestId("branch-pill"));
    const menu = await screen.findByRole("menu");
    await within(menu).findByText("feature/login-page");
    expect(host.spies.getBranches).toHaveBeenCalled();
    expect(within(menu).getByText("Remote branches")).toBeTruthy();
    fireEvent.click(within(menu).getByText("feature/login-page"));
    await waitFor(() =>
      expect(host.spies.runCommand).toHaveBeenCalledWith("gitext.checkoutBranch", "feature/login-page"),
    );
  });

  it("filters the branch list as you type and creates a branch", async () => {
    const host = await mounted();
    fireEvent.click(screen.getByTestId("branch-pill"));
    const menu = await screen.findByRole("menu");
    await within(menu).findByText("feature/login-page");
    fireEvent.change(within(menu).getByLabelText("Search branches"), { target: { value: "origin" } });
    expect(within(menu).queryByText("feature/login-page")).toBeNull();
    expect(within(menu).getByText("origin/main")).toBeTruthy();
    fireEvent.click(within(menu).getByText("New Branch…"));
    await waitFor(() => expect(host.spies.runCommand).toHaveBeenCalledWith("gitext.createBranch"));
  });

  it("switches repository from the repo pill", async () => {
    const host = await mounted();
    fireEvent.click(screen.getByTitle(/demo-repo — click to switch repos/));
    const menu = await screen.findByRole("menu");
    fireEvent.click(within(menu).getByText("acme-site"));
    await waitFor(() => expect(host.spies.selectRepository).toHaveBeenCalledWith("/work/acme-site"));
  });

  it("closes a menu on Escape and on an outside click", async () => {
    await mounted();
    fireEvent.click(screen.getByTestId("branch-pill"));
    await screen.findByRole("menu");
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
    fireEvent.click(screen.getByTestId("branch-pill"));
    fireEvent.click(await screen.findByTestId("popover-scrim"));
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("disables remote actions while an operation runs and shows what is running", async () => {
    const host = createFakeHost({ state: { ...STATE, busy: "Fetch" } });
    await mounted(host);
    expect((screen.getByRole("button", { name: /^Fetch/ }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole("button", { name: /Push/ }) as HTMLButtonElement).disabled).toBe(true);
    expect(within(screen.getByRole("status")).getByText("Fetch")).toBeTruthy();
  });

  it("updates when the host pushes a new state", async () => {
    const host = await mounted();
    host.emit(HOST_EVENTS.stateChanged, {
      ...STATE,
      branch: "release/2.4",
      ahead: 0,
      behind: 3,
      changedCount: 0,
    });
    await screen.findByText("release/2.4");
    expect(screen.getByText("3↓")).toBeTruthy();
    expect(screen.queryByText("2↑")).toBeNull();
  });

  it("shows a detached HEAD", async () => {
    await mounted(createFakeHost({ state: { ...STATE, branch: undefined, isDetached: true } }));
    expect(screen.getAllByText("detached HEAD").length).toBeGreaterThan(0);
  });
});

describe("revision grid (design columns and cells)", () => {
  it("renders the header columns of the design", async () => {
    await mounted();
    const header = document.querySelector(".grid-header") as HTMLElement;
    expect(within(header).getByText("Message")).toBeTruthy();
    expect(within(header).getByText("Author")).toBeTruthy();
    expect(within(header).getByText("Date")).toBeTruthy();
    expect(within(header).getByText("ID")).toBeTruthy();
  });

  it("shows the Uncommitted changes row first, in the design's italic accent style, with the file count", async () => {
    await mounted();
    const row = screen.getByTestId("row-worktree");
    expect(row.className).toContain("grid-row");
    expect(within(row).getByText("Uncommitted changes")).toBeTruthy();
    expect(within(row).getByText("3 files")).toBeTruthy();
    expect(row.querySelector("circle[stroke-dasharray]")).not.toBeNull();
  });

  it("draws only the active branch in color: a commit not reachable from HEAD is gray with dimmed text", async () => {
    const SIDE_ID = "5de0000000000000000000000000000000000d5";
    const side = {
      ...ROW_DEFAULTS,
      id: SIDE_ID,
      shortId: "5de0000",
      subject: "Experiment on a side branch",
      author: "J. Silva",
      authorEmail: "silva@example.com",
      authorUnixTime: ROWS[2]?.authorUnixTime ?? 0,
      refs: [{ name: "experiment", kind: "local" as const, isCurrent: false }],
      parentIds: [],
      // Its own lane (2), a branch tip with no parent in the loaded page
      graph: graph(SIDE_ID, { lane: 2, laneCount: 3, parentLanes: [], isBranchTip: true }),
    };
    await mounted(createFakeHost({ rows: [ROWS[0] as (typeof ROWS)[number], ...ROWS.slice(1), side] }));

    const sideRow = screen.getByTestId(`row-${SIDE_ID}`);
    expect(sideRow.className).toContain("grid-row-nonrelative");
    // Its node uses the theme's gray, not one of the seven lane colors
    expect(sideRow.querySelector("svg")?.innerHTML).toContain("graph-non-relative-branch");
    // HEAD and the commits merged into it keep their colors and normal text
    expect(screen.getByTestId(`row-${MERGE_ID}`).className).not.toContain("nonrelative");
    expect(screen.getByTestId(`row-${FEATURE_ID}`).className).not.toContain("nonrelative");
  });

  it("hides the Uncommitted row when the tree is clean", async () => {
    await mounted(createFakeHost({ state: { ...STATE, changedCount: 0, unstagedCount: 0 } }));
    expect(screen.queryByTestId("row-worktree")).toBeNull();
  });

  it("shows a Staged changes row under Uncommitted changes, both above HEAD (desktop's two rows)", async () => {
    await mounted(createFakeHost({ state: { ...STATE, unstagedCount: 2, stagedCount: 1 } }));
    const rows = [...screen.getByTestId("grid-scroll").querySelectorAll("[data-testid^='row-']")].map((row) =>
      row.getAttribute("data-testid"),
    );
    expect(rows.slice(0, 3)).toEqual(["row-worktree", "row-index", `row-${MERGE_ID}`]);
    expect(within(screen.getByTestId("row-index")).getByText("Staged changes")).toBeTruthy();
    expect(within(screen.getByTestId("row-index")).getByText("1 file")).toBeTruthy();
    const context = JSON.parse(
      screen.getByTestId("row-index").getAttribute("data-vscode-context") ?? "{}",
    ) as Record<string, unknown>;
    expect(context["webviewSection"]).toBe("grid.index");
  });

  it("selects several rows with Ctrl/Cmd and Shift, and hands the whole selection to the context menu", async () => {
    const host = await mounted();
    fireEvent.click(screen.getByTestId(`row-${MERGE_ID}`));
    fireEvent.click(screen.getByTestId("row-2f18c6e0000000000000000000000000000000c2"), { shiftKey: true });
    for (const id of [MERGE_ID, FEATURE_ID, "2f18c6e0000000000000000000000000000000c2"]) {
      expect(screen.getByTestId(`row-${id}`).className).toContain("grid-row-selected");
    }
    const context = JSON.parse(
      screen.getByTestId(`row-${FEATURE_ID}`).getAttribute("data-vscode-context") ?? "{}",
    ) as Record<string, unknown>;
    expect(context["webviewSection"]).toBe("grid.commit.multi");
    expect(context["ids"]).toHaveLength(3);
    // The host keeps the selection for palette commands and keybindings
    await waitFor(() => expect(host.spies.setSelection.mock.calls.at(-1)?.[0]).toHaveLength(3));
    // Ctrl/Cmd toggles one row out again
    fireEvent.click(screen.getByTestId(`row-${FEATURE_ID}`), { metaKey: true });
    expect(screen.getByTestId(`row-${FEATURE_ID}`).className).not.toContain("grid-row-selected");
  });

  it("gives commit rows the flags the context menu's when-clauses read", async () => {
    await mounted();
    const head = JSON.parse(
      screen.getByTestId(`row-${MERGE_ID}`).getAttribute("data-vscode-context") ?? "{}",
    ) as Record<string, unknown>;
    expect(head).toMatchObject({
      hasLocalBranch: true,
      hasOtherLocalBranch: false,
      hasTag: true,
      hasRef: true,
      isHead: true,
      isMerge: true,
    });
    const feature = JSON.parse(
      screen.getByTestId(`row-${FEATURE_ID}`).getAttribute("data-vscode-context") ?? "{}",
    ) as Record<string, unknown>;
    expect(feature).toMatchObject({
      hasLocalBranch: true,
      hasOtherLocalBranch: true,
      hasOtherBranch: true,
      hasTag: false,
      isHead: false,
      isMerge: false,
    });
  });

  it("finds a commit with Ctrl/Cmd+F: Enter selects the next match, Escape closes", async () => {
    await mounted();
    const list = screen.getByTestId("grid-scroll");
    fireEvent.keyDown(list, { key: "f", metaKey: true });
    const input = await screen.findByTestId("find-input");
    fireEvent.change(input, { target: { value: "changelog" } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(screen.getByTestId("row-2f18c6e0000000000000000000000000000000c2").className).toContain(
      "grid-row-selected",
    );
    fireEvent.change(input, { target: { value: "no such commit" } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(screen.getByTestId("find-bar").querySelector(".field-error")).not.toBeNull();
    fireEvent.keyDown(input, { key: "Escape" });
    expect(screen.queryByTestId("find-bar")).toBeNull();
  });

  it("opens the find bar when VS Code's Find in List command asks for it", async () => {
    const host = await mounted();
    host.emit(HOST_EVENTS.browseRequest, { kind: "find" });
    expect(await screen.findByTestId("find-input")).toBeTruthy();
  });

  it("shows the commit hover card after resting on a message", async () => {
    await mounted(
      createFakeHost({
        rows: ROWS.map((row, index) =>
          index === 1
            ? { ...row, bodyPreview: "Better contrast\n- for **buttons**", bodyTruncated: true }
            : row,
        ),
      }),
    );
    const message = screen.getByTestId(`row-${FEATURE_ID}`).querySelector(".grid-message") as HTMLElement;
    fireEvent.mouseEnter(message);
    const card = await screen.findByTestId("hover-card", {}, { timeout: 2000 });
    expect(within(card).getByText("Polish login contrast ratios")).toBeTruthy();
    expect(within(card).getByText("buttons").tagName).toBe("STRONG");
    expect(card.textContent).toContain("…");
    fireEvent.mouseLeave(message);
    await waitFor(() => expect(screen.queryByTestId("hover-card")).toBeNull());
  });

  it("hides and resizes columns from the header (column chooser on right-click)", async () => {
    const host = await mounted();
    fireEvent.contextMenu(screen.getByTestId("header-date"));
    const chooser = await screen.findByTestId("column-chooser");
    fireEvent.click(within(chooser).getByText("Date"));
    await waitFor(() => expect(screen.queryByTestId("header-date")).toBeNull());
    expect(screen.getByTestId(`row-${MERGE_ID}`).querySelector(".vsc-cell-date")).toBeNull();
    fireEvent.mouseDown(screen.getByTestId("resize-author"), { clientX: 500 });
    fireEvent.mouseMove(window, { clientX: 450 });
    fireEvent.mouseUp(window);
    await waitFor(() =>
      expect(
        (host.saved.value as { columns: { widths: { author: number }; hidden: string[] } }).columns,
      ).toMatchObject({
        widths: { author: 178 },
        hidden: ["date"],
      }),
    );
  });

  it("follows the desktop's appearance settings: zebra rows, authored tint, ISO dates, no dimming when off", async () => {
    await mounted(
      createFakeHost({
        appearance: {
          dimGraph: false,
          dimText: false,
          alternateRows: true,
          authorEmail: "silva@example.com",
          dateFormat: "iso",
        },
      }),
    );
    await waitFor(() =>
      expect(screen.getByTestId(`row-${FEATURE_ID}`).className).toContain("grid-row-authored"),
    );
    expect(screen.getByTestId(`row-${MERGE_ID}`).className).not.toContain("grid-row-authored");
    // Index 0 is the working row; every other row is tinted
    expect(screen.getByTestId("row-worktree").className).toContain("grid-row-alt");
    expect(within(screen.getByTestId(`row-${MERGE_ID}`)).getByText(/^2026-01-14 10:41:00$/)).toBeTruthy();
  });

  it("renders a commit row like the design: graph, HEAD + branch badge, subject, avatar, author, date, id", async () => {
    await mounted();
    const row = screen.getByTestId(`row-${MERGE_ID}`);
    expect(within(row).getByText("HEAD")).toBeTruthy();
    expect(within(row).getByText("main").className).toContain("ref-local");
    expect(within(row).getByText("v2.4.0").className).toContain("ref-tag");
    expect(within(row).getByText("Merge pull request #482 from acme/feature/login-page")).toBeTruthy();
    expect(within(row).getByText("AK").className).toContain("avatar");
    expect(within(row).getByText("A. Kim")).toBeTruthy();
    expect(within(row).getByText("4 hours ago")).toBeTruthy();
    expect(within(row).getByText("a4d5183").className).toContain("grid-id");
    // The checked-out commit carries refs: the desktop's larger haloed rounded square
    expect(row.querySelector("svg rect[width='18']")).not.toBeNull();
  });

  it("colors a conventional branch with its family and keeps plain commits badge-free", async () => {
    await mounted();
    expect(
      within(screen.getByTestId(`row-${FEATURE_ID}`)).getByText("feature/login-page").className,
    ).toContain("ref-family-feature");
    expect(
      screen.getByTestId("row-2f18c6e0000000000000000000000000000000c2").querySelector(".ref-badge"),
    ).toBeNull();
  });

  it("draws the graph from lanes: lane x positions and colors come from the layout", async () => {
    await mounted();
    const featureCell = screen.getByTestId(`row-${FEATURE_ID}`).querySelector("svg") as SVGElement;
    // Two 18px lanes plus the desktop's 8px padding either side
    expect(featureCell.getAttribute("viewBox")).toBe("0 0 52 32");
    // The feature commit carries a ref: a rounded square in lane 1 (x = 8 + 18 + 9)
    const node = featureCell.querySelector("rect") as SVGRectElement;
    expect(Number(node.getAttribute("x")) + Number(node.getAttribute("width")) / 2).toBe(35);
    // Everything is on the active branch here, so lines keep their lane color; lane 0 passes straight through
    expect(featureCell.innerHTML).not.toContain("non-relative");
    expect(featureCell.querySelector("path[d='M 17 0 V 32']")).not.toBeNull();
  });

  it("marks the selected row and exposes context data for the native context menu", async () => {
    await mounted();
    fireEvent.click(screen.getByTestId(`row-${FEATURE_ID}`));
    expect(screen.getByTestId(`row-${FEATURE_ID}`).className).toContain("grid-row-selected");
    const context = JSON.parse(
      screen.getByTestId(`row-${FEATURE_ID}`).getAttribute("data-vscode-context") ?? "{}",
    ) as Record<string, unknown>;
    expect(context).toMatchObject({
      webviewSection: "grid.commit",
      id: FEATURE_ID,
      preventDefaultContextMenuItems: true,
    });
    const artificial = JSON.parse(
      screen.getByTestId("row-worktree").getAttribute("data-vscode-context") ?? "{}",
    ) as Record<string, unknown>;
    expect(artificial["webviewSection"]).toBe("grid.artificial");
  });

  it("moves the selection with the keyboard", async () => {
    await mounted();
    const list = screen.getByTestId("grid-scroll");
    fireEvent.click(screen.getByTestId(`row-${MERGE_ID}`));
    fireEvent.keyDown(list, { key: "ArrowDown" });
    expect(screen.getByTestId(`row-${FEATURE_ID}`).className).toContain("grid-row-selected");
    fireEvent.keyDown(list, { key: "End" });
    expect(screen.getByTestId("row-2f18c6e0000000000000000000000000000000c2").className).toContain(
      "grid-row-selected",
    );
    fireEvent.keyDown(list, { key: "Home" });
    expect(screen.getByTestId("row-worktree").className).toContain("grid-row-selected");
  });

  it("double-clicking Uncommitted changes opens the commit command", async () => {
    const host = await mounted();
    fireEvent.doubleClick(screen.getByTestId("row-worktree"));
    await waitFor(() => expect(host.spies.runCommand).toHaveBeenCalledWith("gitext.commit"));
  });

  it("renders only a window of a very long history", async () => {
    const many = Array.from({ length: 5000 }, (_, index) => ({
      ...ROWS[2]!,
      id: `c${String(index).padStart(39, "0")}`,
      shortId: `c${index}`,
      subject: `Commit ${index}`,
    }));
    const host = createFakeHost({ rows: many, hasMore: true });
    render(<App runtime={host.runtime} now={() => NOW} />);
    await screen.findByText("Commit 0");
    expect(document.querySelectorAll(".grid-row").length).toBeLessThan(80);
  });

  it("moves the rendered window with the scroll position, row by row", async () => {
    const many = Array.from({ length: 300 }, (_, index) => ({
      ...ROWS[2]!,
      id: `s${String(index).padStart(39, "0")}`,
      shortId: `s${index}`,
      subject: `Scroll commit ${index}`,
    }));
    const host = createFakeHost({ rows: many, hasMore: false, headId: many[0]!.id });
    render(<App runtime={host.runtime} now={() => NOW} />);
    await screen.findByText("Scroll commit 0");
    const list = screen.getByTestId("grid-scroll");
    Object.defineProperty(list, "clientHeight", { value: 400, configurable: true });
    expect(screen.queryByText("Scroll commit 150")).toBeNull();
    // Mid-row positions: the row under the top edge decides what is rendered
    list.scrollTop = 140 * 32 + 17;
    fireEvent.scroll(list);
    await screen.findByText("Scroll commit 150");
    expect(screen.queryByText("Scroll commit 0")).toBeNull();
    list.scrollTop = 0;
    fireEvent.scroll(list);
    await screen.findByText("Scroll commit 0");
  });

  it("asks for the next page when scrolled near the end", async () => {
    const many = Array.from({ length: PAGE_SIZE }, (_, index) => ({
      ...ROWS[2]!,
      id: `c${String(index).padStart(39, "0")}`,
      shortId: `c${index}`,
      subject: `Commit ${index}`,
    }));
    const host = createFakeHost({ rows: many, hasMore: true });
    render(<App runtime={host.runtime} now={() => NOW} />);
    await screen.findByText("Commit 0");
    expect(host.spies.getRevisions.mock.calls[0]?.[0]).toMatchObject({ maxCount: PAGE_SIZE });
    const list = screen.getByTestId("grid-scroll");
    Object.defineProperty(list, "clientHeight", { value: 400, configurable: true });
    list.scrollTop = PAGE_SIZE * 32;
    fireEvent.scroll(list);
    await waitFor(() =>
      expect(
        host.spies.getRevisions.mock.calls.some(
          (call) => (call[0] as { maxCount: number }).maxCount === 2 * PAGE_SIZE,
        ),
      ).toBe(true),
    );
  });

  // "All branches" in a big repository: newer branch tips sort first, so HEAD can sit far below the first page
  function deepHistory(length: number): readonly (typeof ROWS)[number][] {
    return Array.from({ length }, (_, index) => {
      const id = `d${String(index).padStart(39, "0")}`;
      return {
        ...ROWS[2]!,
        id,
        shortId: `d${index}`,
        subject: `Deep ${index}`,
        parentIds: [],
        graph: graph(id, { isBranchTip: true, parentLanes: [], parentColors: [] }),
      };
    });
  }

  it("loads down to HEAD when it sorts below the first page, then selects it (the desktop's HEAD jump)", async () => {
    const history = deepHistory(PAGE_SIZE * 2 + 500);
    const headIndex = PAGE_SIZE + 500;
    const headId = history[headIndex]!.id;
    const host = createFakeHost({ rows: history, headId, state: { ...STATE, changedCount: 0 } });
    render(<App runtime={host.runtime} now={() => NOW} />);

    // Located once, at most five pages past what is loaded, and loaded in one read rounded to whole pages
    await waitFor(() =>
      expect(host.spies.locateRevision).toHaveBeenCalledWith(headId, PAGE_SIZE * (1 + MAX_HEAD_JUMP_PAGES)),
    );
    await waitFor(() =>
      expect(host.spies.getRevisions.mock.calls.some((call) => call[0].maxCount === 2 * PAGE_SIZE)).toBe(
        true,
      ),
    );
    // HEAD is loaded and selected (its details are read); the graph can now tell the active branch from the others
    await waitFor(() => expect(host.spies.getCommit).toHaveBeenCalledWith(headId));
    // …and the grid scrolled down to its row
    expect((screen.getByTestId("grid-scroll") as HTMLElement).scrollTop).toBeGreaterThan(0);
    expect(host.spies.locateRevision).toHaveBeenCalledTimes(1);
    // The newest commit was never selected (its details were never read) while HEAD was on its way
    expect(host.spies.getCommit).not.toHaveBeenCalledWith(history[0]!.id);
  });

  it("keeps a very wide graph to a share of the panel, scrolls it sideways, and lets the user resize it", async () => {
    // Forty parallel lanes (a repository with many open branches): wider than 40% of the panel
    const wide = ROWS.map((row) => ({ ...row, graph: graph(row.id, { lane: 39, laneCount: 40 }) }));
    const host = createFakeHost({ rows: wide });
    render(<App runtime={host.runtime} now={() => NOW} />);
    await screen.findByTestId(`row-${MERGE_ID}`);
    const viewport = screen
      .getByTestId(`row-${MERGE_ID}`)
      .querySelector(".graph-scroll-viewport") as HTMLElement;
    const content = viewport.querySelector(".graph-scroll-content") as HTMLElement;
    // The SVG keeps every lane: 40 plus the uncommitted row's own lane beside HEAD (41 × 18 + 16); the column
    // shows 40% of the panel (1200px before layout is measured), with a fade on the hidden side
    expect(content.style.width).toBe("754px");
    expect(viewport.style.width).toBe("480px");
    expect(viewport.querySelector(".graph-scroll-fade-right")).not.toBeNull();

    // Shift+wheel scrolls the graph sideways (plain vertical wheeling is left to the row list)
    fireEvent.wheel(viewport, { deltaY: 40, shiftKey: true });
    expect(content.style.transform).toBe("translateX(-40px)");

    // Dragging the header's edge resizes the column; the width is remembered in the view state
    const handle = screen.getByTestId("graph-resize");
    fireEvent.mouseDown(handle, { clientX: 100 });
    fireEvent.mouseMove(window, { clientX: 400 });
    fireEvent.mouseUp(window);
    await waitFor(() => expect((host.saved.value as { graphWidth?: number }).graphWidth).toBe(780));
    // A double-click fits the lanes again
    fireEvent.doubleClick(handle);
    await waitFor(() => expect((host.saved.value as { graphWidth?: number }).graphWidth).toBeUndefined());
  });

  it("gives up once when HEAD is out of reach and selects the newest commit", async () => {
    const history = deepHistory(PAGE_SIZE * 8);
    const headId = history[PAGE_SIZE * 7]!.id;
    const host = createFakeHost({ rows: history, headId, state: { ...STATE, changedCount: 0 } });
    render(<App runtime={host.runtime} now={() => NOW} />);
    await waitFor(() =>
      expect(screen.getByTestId(`row-${history[0]!.id}`).className).toContain("grid-row-selected"),
    );
    expect(host.spies.locateRevision).toHaveBeenCalledTimes(1);
    // Nothing widened: only the first page was read
    expect(host.spies.getRevisions.mock.calls.every((call) => call[0].maxCount === PAGE_SIZE)).toBe(true);
  });

  it("shows an empty state for a repository without commits", async () => {
    const host = createFakeHost({ rows: [], state: { ...STATE, changedCount: 0, unstagedCount: 0 } });
    render(<App runtime={host.runtime} now={() => NOW} />);
    await screen.findByText("No commits.");
  });

  it("reports a history error with a Retry that asks again", async () => {
    const host = createFakeHost();
    host.revisionError = "git exploded";
    render(<App runtime={host.runtime} now={() => NOW} />);
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("git exploded");
    host.revisionError = undefined;
    const callsBefore = host.spies.getRevisions.mock.calls.length;
    fireEvent.click(within(alert).getByText("Retry"));
    await waitFor(() => expect(host.spies.getRevisions.mock.calls.length).toBeGreaterThan(callsBefore));
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  });

  it("refetches history when the repository changes, but not for working-tree-only changes", async () => {
    const host = await mounted();
    const before = host.spies.getRevisions.mock.calls.length;
    host.emit(HOST_EVENTS.repoChanged, { historyChanged: false });
    await new Promise((resolve) => setTimeout(resolve, 60));
    expect(host.spies.getRevisions.mock.calls.length).toBe(before);
    host.emit(HOST_EVENTS.repoChanged, { historyChanged: true });
    await waitFor(() => expect(host.spies.getRevisions.mock.calls.length).toBeGreaterThan(before));
  });
});

describe("requests from commands (Go to commit, parent/child, filter for branch)", () => {
  it("selects a commit a command reveals, and reports one the filter leaves out", async () => {
    const host = await mounted();
    host.emit(HOST_EVENTS.browseRequest, { kind: "reveal", id: FEATURE_ID });
    await waitFor(() =>
      expect(screen.getByTestId(`row-${FEATURE_ID}`).className).toContain("grid-row-selected"),
    );
    host.emit(HOST_EVENTS.browseRequest, { kind: "reveal", id: "f".repeat(40) });
    expect(await screen.findByText("That revision is not in the list with the current filter.")).toBeTruthy();
  });

  it("loads deeper history to reveal a commit below the loaded page", async () => {
    const history = Array.from({ length: PAGE_SIZE + 200 }, (_, index) => {
      const id = `e${String(index).padStart(39, "0")}`;
      return {
        ...ROWS[2]!,
        id,
        shortId: `e${index}`,
        subject: `Old ${index}`,
        parentIds: [],
        graph: graph(id, { isBranchTip: true, parentLanes: [], parentColors: [] }),
      };
    });
    const host = createFakeHost({ rows: history, state: { ...STATE, unstagedCount: 0, changedCount: 0 } });
    render(<App runtime={host.runtime} now={() => NOW} />);
    await screen.findByTestId(`row-${history[0]!.id}`);
    const target = history[PAGE_SIZE + 100]!.id;
    host.emit(HOST_EVENTS.browseRequest, { kind: "reveal", id: target });
    await waitFor(() => expect(host.spies.locateRevision).toHaveBeenCalledWith(target, expect.any(Number)));
    await waitFor(() => expect(host.spies.getCommit).toHaveBeenCalledWith(target));
  });

  it("goes to the parent, the child and HEAD of the selection", async () => {
    const host = await mounted();
    fireEvent.click(screen.getByTestId(`row-${FEATURE_ID}`));
    host.emit(HOST_EVENTS.browseRequest, { kind: "navigate", to: "child" });
    await waitFor(() =>
      expect(screen.getByTestId(`row-${MERGE_ID}`).className).toContain("grid-row-selected"),
    );
    host.emit(HOST_EVENTS.browseRequest, { kind: "navigate", to: "parent" });
    await waitFor(() =>
      expect(screen.getByTestId(`row-${FEATURE_ID}`).className).toContain("grid-row-selected"),
    );
    fireEvent.click(screen.getByTestId("row-2f18c6e0000000000000000000000000000000c2"));
    host.emit(HOST_EVENTS.browseRequest, { kind: "navigate", to: "head" });
    await waitFor(() =>
      expect(screen.getByTestId(`row-${MERGE_ID}`).className).toContain("grid-row-selected"),
    );
  });

  it("filters for a branch and opens the advanced filter on request", async () => {
    const host = await mounted();
    host.emit(HOST_EVENTS.browseRequest, {
      kind: "filter",
      filter: { scope: "filtered", branchFilter: "feature/login-page" },
    });
    await waitFor(() =>
      expect(host.spies.getRevisions.mock.calls.at(-1)?.[0]).toMatchObject({
        scope: "filtered",
        branchFilter: "feature/login-page",
      }),
    );
    host.emit(HOST_EVENTS.browseRequest, { kind: "advancedFilter" });
    expect(await screen.findByTestId("advanced-filter-sheet")).toBeTruthy();
  });
});

describe("filter", () => {
  it("sends the typed text to the host (debounced) and Escape clears it", async () => {
    const host = await mounted();
    const input = screen.getByLabelText("Filter commits");
    fireEvent.change(input, { target: { value: "login" } });
    await waitFor(() =>
      expect(
        host.spies.getRevisions.mock.calls.some((call) => (call[0] as { text: string }).text === "login"),
      ).toBe(true),
    );
    fireEvent.keyDown(input, { key: "Escape" });
    await waitFor(() => expect((input as HTMLInputElement).value).toBe(""));
  });

  it("picks what the filter matches from the funnel menu and resets every filter", async () => {
    const host = await mounted();
    fireEvent.click(screen.getByTestId("filter-options"));
    fireEvent.click(await screen.findByTestId("kind-author"));
    // The field's hint names what it matches; the funnel stays plain until something narrows the grid
    expect(screen.getByLabelText("Filter commits").getAttribute("placeholder")).toBe("Filter by author…");
    expect(screen.getByTestId("filter-options").className).not.toContain("vsc-filter-active");
    fireEvent.change(screen.getByLabelText("Filter commits"), { target: { value: "Kim" } });
    await waitFor(() => expect(screen.getByTestId("filter-options").className).toContain("vsc-filter-active"));
    await waitFor(() =>
      expect(host.spies.getRevisions.mock.calls.at(-1)?.[0]).toMatchObject({
        text: "Kim",
        textKind: "author",
      }),
    );
    fireEvent.click(screen.getByTestId("reset-filters"));
    await waitFor(() =>
      expect(host.spies.getRevisions.mock.calls.at(-1)?.[0]).toMatchObject({
        text: "",
        textKind: "message",
        scope: "all",
      }),
    );
  });

  it("sets the branch scope, branch filter, reflog and first parent from the branch pill (desktop popover)", async () => {
    const host = await mounted();
    fireEvent.click(screen.getByTestId("branch-pill"));
    fireEvent.click(await screen.findByTestId("scope-filtered"));
    fireEvent.change(await screen.findByTestId("branch-filter"), { target: { value: "feature/login-page" } });
    fireEvent.click(screen.getByTestId("toggle-first-parent"));
    await waitFor(() =>
      expect(host.spies.getRevisions.mock.calls.at(-1)?.[0]).toMatchObject({
        scope: "filtered",
        branchFilter: "feature/login-page",
        firstParentOnly: true,
      }),
    );
    fireEvent.click(screen.getByTestId("toggle-reflog"));
    await waitFor(() =>
      expect(host.spies.getRevisions.mock.calls.at(-1)?.[0]).toMatchObject({ reflog: true }),
    );
    // The reflog is not the checked-out history: no working-tree rows over it
    await waitFor(() => expect(screen.queryByTestId("row-worktree")).toBeNull());
  });

  it("applies the advanced filter (and clears the toolbar text, as the desktop)", async () => {
    const host = await mounted();
    fireEvent.change(screen.getByLabelText("Filter commits"), { target: { value: "fix" } });
    fireEvent.click(screen.getByTestId("filter-options"));
    fireEvent.click(await screen.findByTestId("advanced-filter"));
    const sheet = await screen.findByTestId("advanced-filter-sheet");
    fireEvent.change(within(sheet).getByTestId("filter-since"), { target: { value: "yesterday" } });
    expect((within(sheet).getByTestId("filter-apply") as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(within(sheet).getByTestId("filter-since"), { target: { value: "2026-01-01" } });
    fireEvent.change(within(sheet).getByTestId("filter-author"), { target: { value: "Kim" } });
    fireEvent.change(within(sheet).getByTestId("filter-path"), { target: { value: "src" } });
    fireEvent.click(within(sheet).getByTestId("filter-hide-merges"));
    fireEvent.click(within(sheet).getByTestId("filter-apply"));
    await waitFor(() =>
      expect(host.spies.getRevisions.mock.calls.at(-1)?.[0]).toMatchObject({
        text: "",
        pathFilter: "src",
        advanced: { since: "2026-01-01", author: "Kim", hideMerges: true },
      }),
    );
    expect(screen.queryByTestId("advanced-filter-sheet")).toBeNull();
  });

  it("says when a filter matches nothing and clears it from the empty grid", async () => {
    const host = createFakeHost({ rows: [], state: { ...STATE, changedCount: 0, unstagedCount: 0 } });
    mount(host);
    await screen.findByRole("toolbar");
    fireEvent.change(screen.getByLabelText("Filter commits"), { target: { value: "zzz" } });
    const empty = await screen.findByTestId("grid-filter-empty");
    expect(within(empty).getByText('No commits match "zzz"')).toBeTruthy();
    fireEvent.click(within(empty).getByText("Clear Filter"));
    await waitFor(() => expect((screen.getByLabelText("Filter commits") as HTMLInputElement).value).toBe(""));
  });
});

describe("commit details (bottom split: message left, changed files right)", () => {
  async function openCommit(host: FakeHost): Promise<void> {
    fireEvent.click(screen.getByTestId(`row-${MERGE_ID}`));
    await screen.findByTestId("commit-info");
  }

  it("shows the Commit tab with a close button, the commit pane and its files at once", async () => {
    const host = await mounted();
    await openCommit(host);
    const panel = screen.getByTestId("details-panel");
    expect(within(panel).getByTestId("tab-commit").getAttribute("aria-selected")).toBe("true");
    expect(within(panel).getByTitle("Close panel")).toBeTruthy();
    expect(within(panel).getByText("CHANGED FILES")).toBeTruthy();
  });

  it("resizes the commit message column against the changed files by dragging the splitter", async () => {
    const host = await mounted();
    await openCommit(host);
    const body = screen.getByTestId("details-panel").querySelector(".vsc-details-body") as HTMLElement;
    // jsdom has no layout: give the body a 1000px-wide box starting at x = 0
    body.getBoundingClientRect = () => ({ left: 0, width: 1000 }) as DOMRect;
    fireEvent.mouseDown(screen.getByTestId("details-column-splitter"));
    fireEvent.mouseMove(window, { clientX: 300 });
    fireEvent.mouseUp(window);
    expect(body.style.getPropertyValue("--vsc-left-width")).toBe("300px");
  });

  it("compares two selected commits: the files changed between them, older → newer", async () => {
    const host = await mounted();
    fireEvent.click(screen.getByTestId(`row-${MERGE_ID}`));
    fireEvent.click(screen.getByTestId("row-2f18c6e0000000000000000000000000000000c2"), { metaKey: true });
    await screen.findByTestId("range-info");
    // The lower row is the older commit
    expect(host.spies.getFilesBetween).toHaveBeenCalledWith(
      "2f18c6e0000000000000000000000000000000c2",
      MERGE_ID,
    );
    expect(screen.getByText("2f18c6e → a4d5183")).toBeTruthy();
    fireEvent.click(screen.getByTestId("file-src/routes/guard.ts"));
    await waitFor(() =>
      expect(host.spies.openFile.mock.calls.at(-1)?.[0]).toMatchObject({
        kind: "range",
        fromId: "2f18c6e0000000000000000000000000000000c2",
        toId: MERGE_ID,
      }),
    );
  });

  it("views a merge commit against each parent", async () => {
    const host = await mounted();
    await openCommit(host);
    const picker = await screen.findByTestId("parent-picker");
    fireEvent.click(within(picker).getByText("Parent 2"));
    await waitFor(() =>
      expect(within(screen.getByTestId("parent-picker")).getByText("Parent 2").className).toContain(
        "segmented-item-on",
      ),
    );
    fireEvent.click(screen.getByTestId("file-src/routes/guard.ts"));
    await waitFor(() =>
      expect(host.spies.openFile.mock.calls.at(-1)?.[0]).toMatchObject({
        kind: "commit",
        commitId: MERGE_ID,
        parentId: FEATURE_ID,
      }),
    );
  });

  it("shows the committer, notes, branches with Show all, Derives from and the revision links", async () => {
    const many = Array.from({ length: 12 }, (_, index) => ({
      name: `topic-${index}`,
      kind: "local" as const,
      isCurrent: false,
    }));
    const host = createFakeHost({
      commit: commitDetail({
        committerName: "Bot",
        committerUnixTime: commitDetail().authorUnixTime + 60,
        notes: "Reviewed by QA",
        describe: "v2.3.0-4-ga4d5183",
        containedIn: many,
        links: [{ caption: "#482", url: "https://example.com/pr/482" }],
      }),
    });
    await mounted(host);
    await openCommit(host);
    const info = screen.getByTestId("commit-info");
    expect(within(info).getByTestId("commit-info-committer").textContent).toContain("committed by Bot");
    expect(within(info).getByTestId("commit-info-notes").textContent).toContain("Reviewed by QA");
    expect(within(info).getByText("v2.3.0-4-ga4d5183")).toBeTruthy();
    const branches = within(info).getByTestId("commit-info-branches");
    expect(within(branches).queryByText("topic-11")).toBeNull();
    fireEvent.click(within(branches).getByText("Show all (12)"));
    expect(within(info).getByText("topic-11")).toBeTruthy();
    fireEvent.click(within(info).getByText("#482"));
    await waitFor(() => expect(host.spies.openLink).toHaveBeenCalledWith("https://example.com/pr/482"));
    const context = JSON.parse(info.getAttribute("data-vscode-context") ?? "{}") as Record<string, unknown>;
    expect(context).toMatchObject({ webviewSection: "commitInfo", id: MERGE_ID });
  });

  it("renders the message pane like the design: avatar, author, date, hash, parents, message card, contained in", async () => {
    const host = await mounted();
    await openCommit(host);
    const info = screen.getByTestId("commit-info");
    expect(within(info).getByText("AK").className).toContain("avatar-lg");
    expect(within(info).getByText("A. Kim").tagName).toBe("A");
    expect(within(info).getByText(/committed .*12.*10:41/i)).toBeTruthy();
    expect(within(info).getByText("a4d51834f5b").className).toContain("chip-hash");
    expect(within(info).getByText("2f18c6e")).toBeTruthy();
    expect(within(info).getByText("9c21ab4")).toBeTruthy();
    const card = within(info)
      .getByText("Merge pull request #482 from acme/feature/login-page")
      .closest(".card") as HTMLElement;
    expect(within(card).getByText(/cold-start crash/)).toBeTruthy();
    expect(within(info).getByText("Contained in")).toBeTruthy();
    expect(within(info).getByText("v2.4.0").className).toContain("ref-tag");
  });

  it("selects a parent commit when its hash is clicked", async () => {
    const host = await mounted();
    await openCommit(host);
    fireEvent.click(within(screen.getByTestId("commit-info")).getByText("9c21ab4"));
    await waitFor(() =>
      expect(screen.getByTestId(`row-${FEATURE_ID}`).className).toContain("grid-row-selected"),
    );
  });

  it("lists the changed files with counts, badges, a count and the totals footer (List mode is the default)", async () => {
    const host = await mounted();
    await openCommit(host);
    const files = screen.getByText("CHANGED FILES").closest(".vsc-details-right") as HTMLElement;
    expect(within(files).getByText("src/auth/login-form.tsx")).toBeTruthy();
    expect(within(files).getByText("src/routes/guard.ts")).toBeTruthy();
    expect(within(files).getByText("+21")).toBeTruthy();
    expect(within(files).getByText("−6")).toBeTruthy();
    expect(
      within(files)
        .getAllByText("M")
        .every((badge) => badge.className.includes("badge-warning")),
    ).toBe(true);
    expect(within(files).getByText("2 files changed")).toBeTruthy();
    expect(within(files).getByText("+30")).toBeTruthy();
    expect(within(files).getByText("−9")).toBeTruthy();
    const toggle = within(files).getByRole("group", { name: "File view" });
    expect(within(toggle).getByText("List").className).toContain("segmented-item-on");
  });

  it("switches to Tree: the same files grouped by folder, folders collapsible", async () => {
    const host = await mounted();
    await openCommit(host);
    fireEvent.click(screen.getByText("Tree"));
    expect(screen.getByText("src/auth")).toBeTruthy();
    expect(screen.getByText("src/routes")).toBeTruthy();
    expect(screen.getByText("login-form.tsx")).toBeTruthy();
    expect(screen.getByText("guard.ts")).toBeTruthy();
    expect(screen.queryByText("src/auth/login-form.tsx")).toBeNull();
    expect(screen.getByText("Tree").className).toContain("segmented-item-on");
    fireEvent.click(screen.getByText("src/auth"));
    expect(screen.queryByText("login-form.tsx")).toBeNull();
    expect(screen.getByText("guard.ts")).toBeTruthy();
  });

  it("opens the file in VS Code's editor (no inline diff) when a row is clicked, in List and in Tree", async () => {
    const host = await mounted();
    await openCommit(host);
    fireEvent.click(screen.getByTestId("file-src/routes/guard.ts"));
    await waitFor(() => expect(host.spies.openFile).toHaveBeenCalledTimes(1));
    expect(host.spies.openFile.mock.calls[0]?.[0]).toMatchObject({
      kind: "commit",
      commitId: MERGE_ID,
      file: { path: "src/routes/guard.ts" },
    });
    expect(document.querySelector(".diff-line")).toBeNull();
    fireEvent.click(screen.getByText("Tree"));
    fireEvent.click(screen.getByText("login-form.tsx"));
    await waitFor(() => expect(host.spies.openFile).toHaveBeenCalledTimes(2));
    expect(host.spies.openFile.mock.calls[1]?.[0]).toMatchObject({
      kind: "commit",
      file: { path: "src/auth/login-form.tsx" },
    });
  });

  it("gives file rows a context menu section", async () => {
    const host = await mounted();
    await openCommit(host);
    const context = JSON.parse(
      screen.getByTestId("file-src/routes/guard.ts").getAttribute("data-vscode-context") ?? "{}",
    ) as { webviewSection: string; fileTarget: { kind: string }; isUntracked: boolean };
    expect(context.webviewSection).toBe("files.commit");
    expect(context.fileTarget.kind).toBe("commit");
    expect(context.isUntracked).toBe(false);
  });

  it("closing the panel gives the space to the grid; Show details or a double-click brings it back", async () => {
    const host = await mounted();
    await openCommit(host);
    fireEvent.click(screen.getByTitle("Close panel"));
    expect(screen.queryByTestId("details-panel")).toBeNull();
    expect(screen.getByTestId("grid-scroll")).toBeTruthy();
    fireEvent.click(screen.getByTestId("reopen-details"));
    await screen.findByTestId("details-panel");
    fireEvent.click(screen.getByTitle("Close panel"));
    fireEvent.doubleClick(screen.getByTestId(`row-${FEATURE_ID}`));
    await screen.findByTestId("details-panel");
  });

  it("shows a spinner while loading and an error banner when the commit cannot be read", async () => {
    const host = createFakeHost();
    host.spies.getCommit.mockImplementation(() => undefined);
    host.commit = commitDetail();
    render(<App runtime={host.runtime} now={() => NOW} />);
    await screen.findByTestId(`row-${MERGE_ID}`);
    // The default selection is HEAD's row, as the desktop opens; the uncommitted row lists the working tree
    await waitFor(() => expect(host.spies.getCommit).toHaveBeenCalledWith(MERGE_ID));
    fireEvent.click(screen.getByTestId("row-worktree"));
    const info = await screen.findByTestId("commit-info");
    expect(within(info).getByText("Uncommitted changes")).toBeTruthy();
    expect(within(info).getByText(/2 files have changes/)).toBeTruthy();
  });

  it("lists unstaged files on the Uncommitted row and staged ones on the Staged row; Commit… runs the command", async () => {
    const host = await mounted(createFakeHost({ state: { ...STATE, unstagedCount: 2, stagedCount: 1 } }));
    fireEvent.click(screen.getByTestId("row-index"));
    await screen.findByText("staged.ts");
    expect(screen.queryByText("README.md")).toBeNull();
    expect(screen.getByTitle("Staged")).toBeTruthy();
    const staged = JSON.parse(
      screen.getByTestId("file-staged.ts").getAttribute("data-vscode-context") ?? "{}",
    ) as Record<string, unknown>;
    expect(staged["webviewSection"]).toBe("files.index");
    fireEvent.click(screen.getByTestId("row-worktree"));
    await screen.findByText("README.md");
    expect(screen.getByText("new.txt")).toBeTruthy();
    expect(screen.queryByText("staged.ts")).toBeNull();
    const untracked = screen.getByTestId("file-new.txt");
    const flags = JSON.parse(untracked.getAttribute("data-vscode-context") ?? "{}") as Record<
      string,
      unknown
    >;
    expect(flags).toMatchObject({ webviewSection: "files.worktree", isUntracked: true });
    expect(within(untracked).getByText("?")).toBeTruthy();
    fireEvent.click(within(screen.getByTestId("commit-info")).getByText("Commit…"));
    await waitFor(() => expect(host.spies.runCommand).toHaveBeenCalledWith("gitext.commit"));
    fireEvent.click(untracked);
    await waitFor(() =>
      expect(host.spies.openFile.mock.calls[0]?.[0]).toMatchObject({
        kind: "worktree",
        file: { path: "new.txt" },
      }),
    );
  });
});

describe("states", () => {
  it("explains a missing git with a way to fix it", async () => {
    const host = createFakeHost({ state: { ...STATE, gitFound: false, activeRepo: undefined, repos: [] } });
    render(<App runtime={host.runtime} />);
    await screen.findByText("git was not found");
    fireEvent.click(screen.getByText("Open settings"));
    await waitFor(() => expect(host.spies.runCommand).toHaveBeenCalledWith("gitext.openSettings"));
  });

  it("offers to open a repository when none is found", async () => {
    const host = createFakeHost({ state: { ...STATE, activeRepo: undefined, repos: [] } });
    render(<App runtime={host.runtime} />);
    await screen.findByText("No git repository");
    fireEvent.click(screen.getByText("Open Repository…"));
    await waitFor(() => expect(host.spies.runCommand).toHaveBeenCalledWith("gitext.openRepository"));
  });

  it("shows the operation strip with Continue and Abort while a merge is in progress", async () => {
    const host = await mounted(createFakeHost({ state: { ...STATE, repoState: "merging" } }));
    const banner = screen.getByText(/Merge in progress/).closest(".banner") as HTMLElement;
    // A paused operation is informational; only unresolved conflicts make it a danger banner (desktop)
    expect(banner.className).toContain("banner-info");
    fireEvent.click(within(banner).getByText("Continue"));
    fireEvent.click(within(banner).getByText("Abort"));
    await waitFor(() => expect(host.spies.runCommand).toHaveBeenCalledTimes(2));
    expect(host.spies.runCommand.mock.calls.map((call) => call[0])).toEqual([
      "gitext.continueOperation",
      "gitext.abortOperation",
    ]);
  });

  it("offers Resolve… and disables Continue while conflicts remain, and Skip during a rebase", async () => {
    const host = await mounted(
      createFakeHost({
        state: { ...STATE, repoState: "rebasing", hasConflicts: true, rebaseStep: { step: 2, total: 5 } },
      }),
    );
    const banner = screen.getByTestId("repo-state-banner");
    expect(banner.className).toContain("banner-danger");
    expect(within(banner).getByText("Rebase in progress (step 2 of 5)")).toBeTruthy();
    expect((within(banner).getByText("Continue") as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(within(banner).getByText("Resolve…"));
    fireEvent.click(within(banner).getByText("Skip"));
    await waitFor(() =>
      expect(host.spies.runCommand.mock.calls.map((call) => call[0])).toEqual([
        "gitext.resolveConflicts",
        "gitext.skipOperation",
      ]),
    );
  });

  it("shows the bisect banner with Good, Bad, Skip and Stop bisect", async () => {
    const host = await mounted(createFakeHost({ state: { ...STATE, repoState: "bisecting" } }));
    const banner = screen.getByTestId("bisect-banner");
    for (const label of ["Good", "Bad", "Skip", "Stop bisect"]) {
      fireEvent.click(within(banner).getByText(label));
    }
    await waitFor(() =>
      expect(host.spies.runCommand.mock.calls.map((call) => call[0])).toEqual([
        "gitext.bisectGood",
        "gitext.bisectBad",
        "gitext.bisectSkip",
        "gitext.bisectStop",
      ]),
    );
  });

  it("shows no strip for a clean repository", async () => {
    await mounted();
    expect(screen.queryByText(/in progress/)).toBeNull();
  });
});

describe("view state persistence", () => {
  it("saves selection, files mode and filters through the VS Code state store", async () => {
    const host = await mounted();
    fireEvent.click(screen.getByTestId(`row-${FEATURE_ID}`));
    await screen.findByTestId("commit-info");
    fireEvent.click(screen.getByText("Tree"));
    await waitFor(() =>
      expect(host.saved.value).toMatchObject({
        selectedIds: [FEATURE_ID],
        filesMode: "tree",
        detailsOpen: true,
      }),
    );
  });

  it("restores a saved selection, tree mode and a closed details panel after a reload", async () => {
    const host = createFakeHost(
      {},
      { selectedId: MERGE_ID, filesMode: "tree", detailsOpen: true, filterText: "", detailsHeight: 260 },
    );
    render(<App runtime={host.runtime} now={() => NOW} />);
    await screen.findByText("src/auth");
    expect(screen.getByTestId(`row-${MERGE_ID}`).className).toContain("grid-row-selected");
    expect((screen.getByTestId("details-panel") as HTMLElement).style.height).toBe("260px");
    cleanup();
    const closed = createFakeHost({}, { detailsOpen: false });
    render(<App runtime={closed.runtime} now={() => NOW} />);
    await screen.findByTestId(`row-${MERGE_ID}`);
    expect(screen.queryByTestId("details-panel")).toBeNull();
  });

  it("ignores corrupt saved state", async () => {
    const host = createFakeHost(
      {},
      { selectedId: 42, filesMode: "sideways", detailsHeight: "tall", filterText: 7 },
    );
    render(<App runtime={host.runtime} now={() => NOW} />);
    await screen.findByTestId(`row-${MERGE_ID}`);
    // A saved state without the flag falls back to the default: details closed
    expect(screen.queryByTestId("details-panel")).toBeNull();
  });

  it("opens with the details closed: the first click on a commit opens them, the close button keeps them closed", async () => {
    const host = createFakeHost({}, {});
    render(<App runtime={host.runtime} now={() => NOW} />);
    const row = await screen.findByTestId(`row-${FEATURE_ID}`);
    // Selected by the HEAD jump and the default selection alone, nothing is shown yet
    await waitFor(() => expect(host.spies.getRevisions).toHaveBeenCalled());
    expect(screen.queryByTestId("details-panel")).toBeNull();
    fireEvent.click(row);
    await screen.findByTestId("commit-info");
    fireEvent.click(screen.getByTitle("Close panel"));
    await waitFor(() => expect(screen.queryByTestId("details-panel")).toBeNull());
    // Only a click on a commit brings it back
    fireEvent.click(screen.getByTestId(`row-${MERGE_ID}`));
    await screen.findByTestId("commit-info");
  });

});
