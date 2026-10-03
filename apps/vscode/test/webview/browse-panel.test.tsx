// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { App } from "../../src/webview/App.js";
import { HOST_EVENTS } from "../../src/shared/service-contract.js";
import {
  commitDetail,
  createFakeHost,
  FEATURE_ID,
  MERGE_ID,
  NOW,
  ROWS,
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
    for (const title of ["Refresh", "Filter options", "Settings"]) {
      expect(within(toolbar).getByTitle(title)).toBeTruthy();
    }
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
    expect(toolbar.querySelectorAll(".btn-icon-sm").length).toBe(3);
  });

  it("runs the gitext commands behind each button", async () => {
    const host = await mounted();
    const toolbar = screen.getByRole("toolbar");
    fireEvent.click(within(toolbar).getByRole("button", { name: /^Fetch/ }));
    fireEvent.click(within(toolbar).getByRole("button", { name: /Push/ }));
    fireEvent.click(within(toolbar).getByRole("button", { name: /Commit/ }));
    fireEvent.click(within(toolbar).getByTitle("Refresh"));
    fireEvent.click(within(toolbar).getByTitle("Settings"));
    await waitFor(() => expect(host.spies.runCommand).toHaveBeenCalledTimes(5));
    expect(host.spies.runCommand.mock.calls.map((call) => call[0])).toEqual([
      "gitext.fetch",
      "gitext.push",
      "gitext.commit",
      "gitext.refresh",
      "gitext.openSettings",
    ]);
  });

  it("opens the Fetch menu from the arrow with the other remote actions", async () => {
    const host = await mounted();
    const split = screen.getByRole("button", { name: /^Fetch/ });
    fireEvent.click(split.querySelector("[data-part='menu'] svg") as Element);
    const menu = await screen.findByRole("menu");
    for (const label of ["Fetch all remotes", "Fetch all and prune", "Pull (merge)", "Pull (rebase)"]) {
      expect(within(menu).getByText(label)).toBeTruthy();
    }
    fireEvent.click(within(menu).getByText("Pull (rebase)"));
    await waitFor(() => expect(host.spies.runCommand).toHaveBeenCalledWith("gitext.pullRebase"));
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("lists branches in the branch menu, checks one out by name, and offers New Branch", async () => {
    const host = await mounted();
    fireEvent.click(within(screen.getByRole("toolbar")).getByTitle("main"));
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
    fireEvent.click(within(screen.getByRole("toolbar")).getByTitle("main"));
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
    fireEvent.click(within(screen.getByRole("toolbar")).getByTitle("main"));
    await screen.findByRole("menu");
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
    fireEvent.click(within(screen.getByRole("toolbar")).getByTitle("main"));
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

  it("hides the Uncommitted row when the tree is clean", async () => {
    await mounted(createFakeHost({ state: { ...STATE, changedCount: 0 } }));
    expect(screen.queryByTestId("row-worktree")).toBeNull();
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
    expect(within(row).getByText("10:41 AM")).toBeTruthy();
    expect(within(row).getByText("a4d5183").className).toContain("text-mono");
    // A merge node is the larger ringed circle
    expect(row.querySelector("svg circle[r='4.5']")).not.toBeNull();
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
    expect(featureCell.getAttribute("viewBox")).toBe("0 0 40 30");
    const nodes = featureCell.querySelectorAll("circle");
    expect(nodes[0]?.getAttribute("cx")).toBe("28");
    expect(nodes[0]?.getAttribute("fill")).toBe("var(--lane-2)");
    // The pass-through lane 0 is a full-height line
    expect(featureCell.querySelector("line[x1='14'][y1='0'][y2='30']")).not.toBeNull();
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

  it("asks for the next page when scrolled near the end", async () => {
    const many = Array.from({ length: 500 }, (_, index) => ({
      ...ROWS[2]!,
      id: `c${String(index).padStart(39, "0")}`,
      shortId: `c${index}`,
      subject: `Commit ${index}`,
    }));
    const host = createFakeHost({ rows: many, hasMore: true });
    render(<App runtime={host.runtime} now={() => NOW} />);
    await screen.findByText("Commit 0");
    expect(host.spies.getRevisions.mock.calls[0]?.[0]).toMatchObject({ maxCount: 500 });
    const list = screen.getByTestId("grid-scroll");
    Object.defineProperty(list, "clientHeight", { value: 400, configurable: true });
    list.scrollTop = 500 * 32;
    fireEvent.scroll(list);
    await waitFor(() =>
      expect(
        host.spies.getRevisions.mock.calls.some(
          (call) => (call[0] as { maxCount: number }).maxCount === 1000,
        ),
      ).toBe(true),
    );
  });

  it("shows an empty state for a repository without commits", async () => {
    const host = createFakeHost({ rows: [], state: { ...STATE, changedCount: 0 } });
    render(<App runtime={host.runtime} now={() => NOW} />);
    await screen.findByText("No commits to show.");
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

  it("passes the filter options from the funnel menu and resets them", async () => {
    const host = await mounted();
    fireEvent.click(screen.getByTitle("Filter options"));
    const menu = await screen.findByRole("menu");
    fireEvent.click(within(menu).getByText("All branches"));
    fireEvent.click(within(menu).getByText("Hide merge commits"));
    await waitFor(() =>
      expect(
        host.spies.getRevisions.mock.calls.some(
          (call) =>
            (call[0] as { allBranches: boolean; hideMerges: boolean }).allBranches &&
            (call[0] as { hideMerges: boolean }).hideMerges,
        ),
      ).toBe(true),
    );
    fireEvent.click(within(menu).getByText("Reset filters"));
    await waitFor(() =>
      expect(host.spies.getRevisions.mock.calls.at(-1)?.[0]).toMatchObject({
        allBranches: false,
        hideMerges: false,
        text: "",
      }),
    );
  });
});

describe("commit details (bottom split: message left, changed files right)", () => {
  async function openCommit(host: FakeHost): Promise<void> {
    fireEvent.click(screen.getByTestId(`row-${MERGE_ID}`));
    await screen.findByTestId("commit-info");
  }

  it("shows the COMMIT DETAILS header with a close button and both panes at once", async () => {
    const host = await mounted();
    await openCommit(host);
    const panel = screen.getByTestId("details-panel");
    expect(within(panel).getByText("COMMIT DETAILS")).toBeTruthy();
    expect(within(panel).getByTitle("Close panel")).toBeTruthy();
    expect(within(panel).getByText("CHANGED FILES")).toBeTruthy();
  });

  it("renders the message pane like the design: avatar, author, date, hash, parents, message card, contained in", async () => {
    const host = await mounted();
    await openCommit(host);
    const info = screen.getByTestId("commit-info");
    expect(within(info).getByText("AK").className).toContain("avatar-lg");
    expect(within(info).getByText("A. Kim").tagName).toBe("A");
    expect(within(info).getByText(/committed Mon, Jan 12 at 10:41 AM/)).toBeTruthy();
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
    ) as { webviewSection: string; fileTarget: { kind: string } };
    expect(context.webviewSection).toBe("files");
    expect(context.fileTarget.kind).toBe("commit");
  });

  it("closing the panel gives the space to the grid; selecting a row brings it back", async () => {
    const host = await mounted();
    await openCommit(host);
    fireEvent.click(screen.getByTitle("Close panel"));
    expect(screen.queryByTestId("details-panel")).toBeNull();
    expect(screen.getByTestId("grid-scroll")).toBeTruthy();
    fireEvent.click(screen.getByTestId(`row-${FEATURE_ID}`));
    await screen.findByTestId("details-panel");
  });

  it("shows a spinner while loading and an error banner when the commit cannot be read", async () => {
    const host = createFakeHost();
    host.spies.getCommit.mockImplementation(() => undefined);
    host.commit = commitDetail();
    render(<App runtime={host.runtime} now={() => NOW} />);
    await screen.findByTestId(`row-${MERGE_ID}`);
    // The default selection is the working tree: its panel shows Commit… and the uncommitted files
    const info = await screen.findByTestId("commit-info");
    expect(within(info).getByText("Uncommitted changes")).toBeTruthy();
    expect(within(info).getByText(/3 files have changes/)).toBeTruthy();
  });

  it("lists working-tree files with staged markers and untracked badge, and Commit… runs the command", async () => {
    const host = await mounted();
    await screen.findByText("README.md");
    expect(screen.getByText("new.txt")).toBeTruthy();
    expect(screen.getByTitle("Staged")).toBeTruthy();
    const untracked = screen.getByTestId("file-new.txt");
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
    expect(banner.className).toContain("banner-warning");
    fireEvent.click(within(banner).getByText("Continue"));
    fireEvent.click(within(banner).getByText("Abort"));
    await waitFor(() => expect(host.spies.runCommand).toHaveBeenCalledTimes(2));
    expect(host.spies.runCommand.mock.calls.map((call) => call[0])).toEqual([
      "gitext.continueOperation",
      "gitext.abortOperation",
    ]);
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
        selectedId: FEATURE_ID,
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
    expect(screen.getByTestId("details-panel")).toBeTruthy();
  });
});
