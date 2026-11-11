// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { App } from "../../src/webview/App.js";
import { SearchPanel } from "../../src/webview/browse/search/SearchPanel.js";
import { HOST_EVENTS, type SearchHitModel, type SearchRequestModel, type SearchResponseModel } from "../../src/shared/service-contract.js";
import { EMPTY_SEARCH_RESPONSE, FEATURE_ID, MERGE_ID, NOW, createFakeHost, type FakeHost } from "../support/fake-services.js";

afterEach(cleanup);

function hit(overrides: Partial<SearchHitModel> = {}): SearchHitModel {
  return {
    objectId: "a".repeat(40),
    subject: "Retry the fetch after a timeout",
    author: "Ana Silva",
    unixTime: Math.floor(new Date(2026, 0, 5, 12).getTime() / 1000),
    score: 0.03,
    matchedBy: ["lexical"],
    signals: { lexical: { rank: 1, score: 4.2, contribution: 0.0164 } },
    subjectRanges: [{ start: 0, end: 5 }],
    snippet: undefined,
    ...overrides,
  };
}

function respond(hits: readonly SearchHitModel[], overrides: Partial<SearchResponseModel> = {}): SearchResponseModel {
  return { ...EMPTY_SEARCH_RESPONSE, hits, poolSize: hits.length, status: { ...EMPTY_SEARCH_RESPONSE.status, indexedCommits: 42 }, ...overrides };
}

/** The panel with a recording `search` and spies for what the user does with a result. */
function mountPanel(search: (request: SearchRequestModel) => Promise<SearchResponseModel>): { onReveal: ReturnType<typeof vi.fn>; onClose: ReturnType<typeof vi.fn> } {
  const onReveal = vi.fn();
  const onClose = vi.fn();
  render(<SearchPanel search={search} onReveal={onReveal} onClose={onClose} />);
  return { onReveal, onClose };
}

const input = (): HTMLElement => screen.getByTestId("search-input");

/** Types into the box and waits until the status line answers exactly that text. */
async function typeAndWait(text: string): Promise<void> {
  fireEvent.change(input(), { target: { value: text } });
  await waitFor(() => expect(screen.getByTestId("search-status").getAttribute("data-query")).toBe(text));
}

describe("SearchPanel", () => {
  it("searches after the user stops typing and lists the hits with highlights, details and signal badges", async () => {
    const search = vi.fn(async () => respond([hit()]));
    mountPanel(search);
    await typeAndWait("retry");
    expect(search).toHaveBeenCalledTimes(1);
    const row = screen.getByTestId("search-hit");
    expect(within(row).getByText("Retry").tagName).toBe("MARK");
    expect(row.textContent).toContain("Retry the fetch after a timeout");
    expect(row.textContent).toContain("Ana Silva");
    expect(row.textContent).toContain("2026-01-05");
    expect(row.textContent).toContain("aaaaaaaa");
    // Each badge explains itself on hover
    expect(within(row).getByTestId("search-badge-lexical").getAttribute("title")).toBe("keyword: rank 1, score 4.20, adds 0.0164");
    expect(screen.getByTestId("search-status").textContent).toBe("1 result · 42 commits searched");
  });

  it("does not ask the host for an empty box, and clears the list when the box is emptied", async () => {
    const search = vi.fn(async () => respond([hit()]));
    mountPanel(search);
    expect(screen.queryByTestId("search-results")).toBeNull();
    await typeAndWait("retry");
    expect(screen.getByTestId("search-results")).toBeTruthy();
    fireEvent.change(input(), { target: { value: "   " } });
    await waitFor(() => expect(screen.queryByTestId("search-results")).toBeNull());
    expect(search).toHaveBeenCalledTimes(1);
  });

  it("sends the toggles with the request", async () => {
    const search = vi.fn(async (_request: SearchRequestModel) => respond([hit()]));
    mountPanel(search);
    await typeAndWait("retry");
    expect(search.mock.calls[0]?.[0]).toEqual({ query: "retry", scope: "current-branch", matchCase: false, wholeWord: false, semantic: false });
    fireEvent.click(screen.getByTestId("search-match-case"));
    fireEvent.click(screen.getByTestId("search-whole-word"));
    fireEvent.click(screen.getByTestId("search-semantic"));
    fireEvent.click(screen.getByTestId("search-scope"));
    await waitFor(() => expect(search.mock.calls.at(-1)?.[0]).toEqual({ query: "retry", scope: "all-branches", matchCase: true, wholeWord: true, semantic: true }));
    // The toggles say they are on
    for (const id of ["search-match-case", "search-whole-word", "search-semantic", "search-scope"]) {
      expect(screen.getByTestId(id).getAttribute("aria-pressed")).toBe("true");
    }
  });

  it("ignores a late answer to an older query (latest request wins)", async () => {
    const resolvers = new Map<string, (response: SearchResponseModel) => void>();
    const search = vi.fn((request: SearchRequestModel) => new Promise<SearchResponseModel>((resolve) => resolvers.set(request.query, resolve)));
    mountPanel(search);
    fireEvent.change(input(), { target: { value: "old" } });
    await waitFor(() => expect(resolvers.has("old")).toBe(true));
    fireEvent.change(input(), { target: { value: "new" } });
    await waitFor(() => expect(resolvers.has("new")).toBe(true));
    // The newer query answers first, then the older one limps in
    resolvers.get("new")?.(respond([hit({ objectId: "b".repeat(40), subject: "the new answer", subjectRanges: [] })]));
    await waitFor(() => expect(screen.getByTestId("search-status").getAttribute("data-query")).toBe("new"));
    resolvers.get("old")?.(respond([hit({ objectId: "c".repeat(40), subject: "the stale answer", subjectRanges: [] })]));
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(screen.queryByText(/stale answer/)).toBeNull();
    expect(screen.getByText(/new answer/)).toBeTruthy();
  });

  it("keeps showing the previous results (marked as searching) while a newer search runs", async () => {
    let release: (response: SearchResponseModel) => void = () => undefined;
    const search = vi.fn(async (request: SearchRequestModel) => {
      if (request.query === "second") {
        return new Promise<SearchResponseModel>((resolve) => (release = resolve));
      }
      return respond([hit({ subject: "first answer", subjectRanges: [] })]);
    });
    mountPanel(search);
    await typeAndWait("first");
    fireEvent.change(input(), { target: { value: "second" } });
    await waitFor(() => expect(screen.getByTestId("search-status").textContent).toBe("Searching…"));
    // No flicker: the old list is still there
    expect(screen.getByText(/first answer/)).toBeTruthy();
    release(respond([hit({ subject: "second answer", subjectRanges: [] })]));
    await waitFor(() => expect(screen.getByText(/second answer/)).toBeTruthy());
  });

  it("reveals a result on click and the active one on Enter, moving with the arrow keys", async () => {
    const hits = [hit({ objectId: "a".repeat(40), subject: "first hit" }), hit({ objectId: "b".repeat(40), subject: "second hit" })];
    const { onReveal } = mountPanel(async () => respond(hits));
    await typeAndWait("hit");
    fireEvent.click(screen.getAllByTestId("search-hit")[1] as HTMLElement);
    expect(onReveal).toHaveBeenLastCalledWith("b".repeat(40));
    fireEvent.keyDown(input(), { key: "ArrowDown" });
    fireEvent.keyDown(input(), { key: "ArrowUp" });
    fireEvent.keyDown(input(), { key: "Enter" });
    expect(onReveal).toHaveBeenLastCalledWith("a".repeat(40));
    fireEvent.keyDown(input(), { key: "ArrowDown" });
    expect(screen.getAllByTestId("search-hit")[1]?.getAttribute("aria-selected")).toBe("true");
    fireEvent.keyDown(input(), { key: "Enter" });
    expect(onReveal).toHaveBeenLastCalledWith("b".repeat(40));
  });

  it("closes on Escape and on the close button", () => {
    const { onClose } = mountPanel(async () => respond([]));
    fireEvent.keyDown(input(), { key: "Escape" });
    fireEvent.click(screen.getByTestId("search-close"));
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it("says when nothing matches, and shows the host's notices", async () => {
    mountPanel(async () => respond([], { notices: [{ kind: "invalid-path", detail: "../x" }, { kind: "window-truncated" }] }));
    await typeAndWait("zzz");
    expect(screen.getByTestId("search-empty").textContent).toBe("No commits match.");
    const notices = screen.getByTestId("search-notices").textContent ?? "";
    expect(notices).toContain("../x");
    expect(notices).toContain("newest commits");
  });

  it("shows a failed search as an error and recovers on the next one", async () => {
    let shouldFail = true;
    mountPanel(async () => {
      if (shouldFail) {
        throw new Error("git is not available");
      }
      return respond([hit()]);
    });
    fireEvent.change(input(), { target: { value: "retry" } });
    await waitFor(() => expect(screen.getByRole("alert").textContent).toContain("git is not available"));
    expect(screen.queryByTestId("search-results")).toBeNull();
    shouldFail = false;
    await typeAndWait("retry now");
    expect(screen.getByTestId("search-hit")).toBeTruthy();
  });

  it("shows a snippet line with its own highlight when the subject has no match", async () => {
    mountPanel(async () => respond([hit({ subjectRanges: [], snippet: { text: "Uses exponential backoff.", ranges: [{ start: 5, end: 16 }] } })]));
    await typeAndWait("exponential");
    expect(screen.getByText("exponential").tagName).toBe("MARK");
  });

  it("renders commit text as text, never as HTML (a hostile message cannot inject markup)", async () => {
    const evil = '<img src=x onerror="window.__pwned = true"> <script>window.__pwned = true</script>';
    mountPanel(async () => respond([hit({ subject: evil, subjectRanges: [{ start: 0, end: 4 }], author: "<b>bold</b>" })]));
    await typeAndWait("img");
    const row = screen.getByTestId("search-hit");
    expect(row.querySelector("img")).toBeNull();
    expect(row.querySelector("script")).toBeNull();
    expect(row.querySelector("b")).toBeNull();
    expect(row.textContent).toContain("<img src=x");
    expect((window as unknown as { __pwned?: boolean }).__pwned).toBeUndefined();
  });
});

describe("Smart Search inside the Browse panel", () => {
  async function mounted(host: FakeHost = createFakeHost()): Promise<FakeHost> {
    render(<App runtime={host.runtime} now={() => NOW} />);
    await screen.findByRole("toolbar");
    await screen.findByTestId(`row-${MERGE_ID}`);
    return host;
  }

  it("opens when a command asks for it, and the Find bar keeps working beside it", async () => {
    const host = await mounted();
    expect(screen.queryByTestId("search-panel")).toBeNull();
    host.emit(HOST_EVENTS.browseRequest, { kind: "search" });
    await screen.findByTestId("search-panel");
    // The old find bar is still its own surface
    host.emit(HOST_EVENTS.browseRequest, { kind: "find" });
    await screen.findByTestId("find-bar");
    expect(screen.getByTestId("search-panel")).toBeTruthy();
  });

  it("opens from the Find bar's Smart search button", async () => {
    const host = await mounted();
    host.emit(HOST_EVENTS.browseRequest, { kind: "find" });
    await screen.findByTestId("find-bar");
    fireEvent.click(screen.getByTestId("find-smart-search"));
    await screen.findByTestId("search-panel");
  });

  it("asks the host to search, and selects the clicked commit in the grid", async () => {
    const host = createFakeHost();
    host.searchResponse = respond([hit({ objectId: FEATURE_ID, subject: "Login form", subjectRanges: [{ start: 0, end: 5 }] })]);
    await mounted(host);
    host.emit(HOST_EVENTS.browseRequest, { kind: "search" });
    await screen.findByTestId("search-panel");
    await typeAndWait("login");
    expect(host.spies.searchCommits).toHaveBeenCalledWith({ query: "login", scope: "current-branch", matchCase: false, wholeWord: false, semantic: false });
    fireEvent.click(screen.getByTestId("search-hit"));
    // Revealing selects the commit: the host is told the new selection
    await waitFor(() => expect(host.spies.setSelection).toHaveBeenLastCalledWith([FEATURE_ID]));
  });

  it("closes with Escape and leaves the grid as it was", async () => {
    const host = await mounted();
    host.emit(HOST_EVENTS.browseRequest, { kind: "search" });
    await screen.findByTestId("search-panel");
    fireEvent.keyDown(screen.getByTestId("search-input"), { key: "Escape" });
    await waitFor(() => expect(screen.queryByTestId("search-panel")).toBeNull());
    expect(screen.getByTestId(`row-${MERGE_ID}`)).toBeTruthy();
  });

  it("shows a failed search without breaking the panel", async () => {
    const host = createFakeHost();
    host.searchError = "repository closed";
    await mounted(host);
    host.emit(HOST_EVENTS.browseRequest, { kind: "search" });
    await screen.findByTestId("search-panel");
    fireEvent.change(screen.getByTestId("search-input"), { target: { value: "login" } });
    await waitFor(() => expect(screen.getByRole("alert").textContent).toContain("repository closed"));
    expect(screen.getByTestId(`row-${MERGE_ID}`)).toBeTruthy();
  });
});
