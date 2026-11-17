// @vitest-environment jsdom
import { useState, type ReactElement } from "react";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { App } from "../../src/webview/App.js";
import { SearchPanel } from "../../src/webview/browse/search/SearchPanel.js";
import { useSmartSearch } from "../../src/webview/browse/search/use-smart-search.js";
import { DEFAULT_REVISION_FILTER, HOST_EVENTS, type RevisionFilterModel, type SearchHitModel, type SearchRequestModel, type SearchResponseModel } from "../../src/shared/service-contract.js";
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

/**
 * The toolbar's filter field in miniature: the real Toolbar owns the toggles and the input, so this stands in for it
 * with a plain input, a button per toggle and the hit list, wired through the same `useSmartSearch` the Browse panel uses.
 */
function Harness(props: { readonly search: (request: SearchRequestModel) => Promise<SearchResponseModel>; readonly onReveal: (objectId: string) => void }): ReactElement {
  const [filter, setFilter] = useState<RevisionFilterModel>({ ...DEFAULT_REVISION_FILTER, smart: true });
  const change = (patch: Partial<RevisionFilterModel>): void => setFilter((current) => ({ ...current, ...patch }));
  const smart = useSmartSearch({ filter, onFilterChange: change, search: props.search, onReveal: props.onReveal });
  return (
    <>
      <input data-testid="search-input" value={filter.text} onChange={(event) => change({ text: event.target.value })} onKeyDown={smart.handleKey} />
      <button data-testid="h-match-case" aria-pressed={filter.matchCase} onClick={() => change({ matchCase: !filter.matchCase })} />
      <button data-testid="h-whole-word" aria-pressed={filter.wholeWord} onClick={() => change({ wholeWord: !filter.wholeWord })} />
      <button data-testid="h-current" aria-pressed={filter.scope === "current"} onClick={() => change({ scope: "current" })} />
      <button data-testid="h-plain" onClick={() => change({ smart: false })} />
      <SearchPanel search={smart} />
    </>
  );
}

/** The harness with a recording `search` and a spy for what the user does with a result. */
function mountPanel(search: (request: SearchRequestModel) => Promise<SearchResponseModel>): { onReveal: ReturnType<typeof vi.fn> } {
  const onReveal = vi.fn();
  render(<Harness search={search} onReveal={onReveal} />);
  return { onReveal };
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

  it("sends the field's toggles and the grid's branch scope with the request, and ranks by meaning only while both precision toggles are off", async () => {
    const search = vi.fn(async (_request: SearchRequestModel) => respond([hit()]));
    mountPanel(search);
    await typeAndWait("retry");
    // The grid starts on every branch, so the search reads every branch
    expect(search.mock.calls[0]?.[0]).toEqual({ query: "retry", scope: "all-branches", matchCase: false, wholeWord: false, semantic: true });
    fireEvent.click(screen.getByTestId("h-match-case"));
    fireEvent.click(screen.getByTestId("h-whole-word"));
    fireEvent.click(screen.getByTestId("h-current"));
    // Match case and Whole word ask for literal precision: no match by meaning, and the scope follows the grid
    await waitFor(() => expect(search.mock.calls.at(-1)?.[0]).toEqual({ query: "retry", scope: "current-branch", matchCase: true, wholeWord: true, semantic: false }));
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

  it("clears the text on Escape, which closes the list", async () => {
    mountPanel(async () => respond([hit()]));
    await typeAndWait("retry");
    expect(screen.getByTestId("search-panel")).toBeTruthy();
    fireEvent.keyDown(input(), { key: "Escape" });
    await waitFor(() => expect(screen.queryByTestId("search-panel")).toBeNull());
    expect((input() as HTMLInputElement).value).toBe("");
  });

  it("is not a search at all once the field is back to a plain filter: no list, no request", async () => {
    const search = vi.fn(async () => respond([hit()]));
    mountPanel(search);
    await typeAndWait("retry");
    fireEvent.click(screen.getByTestId("h-plain"));
    await waitFor(() => expect(screen.queryByTestId("search-panel")).toBeNull());
    expect(search).toHaveBeenCalledTimes(1);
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

  const field = (): HTMLElement => screen.getByTestId("toolbar-search");
  const pressed = (id: string): string | null => screen.getByTestId(id).getAttribute("aria-pressed");

  /** Types into the toolbar's field and waits until the status line answers exactly that text. */
  async function searchFor(text: string): Promise<void> {
    fireEvent.change(field(), { target: { value: text } });
    await waitFor(() => expect(screen.getByTestId("search-status").getAttribute("data-query")).toBe(text));
  }

  it("is off until the Smart toggle is switched on, and then lists hits above the grid without filtering it", async () => {
    const host = createFakeHost();
    host.searchResponse = respond([hit({ objectId: FEATURE_ID, subject: "Login form", subjectRanges: [{ start: 0, end: 5 }] })]);
    await mounted(host);
    // Plain mode: typing filters the grid through the host, nothing is searched
    fireEvent.change(field(), { target: { value: "login" } });
    await waitFor(() => expect(host.spies.getRevisions.mock.calls.some((call) => (call[0] as { text: string }).text === "login")).toBe(true));
    expect(host.spies.searchCommits).not.toHaveBeenCalled();
    expect(screen.queryByTestId("search-panel")).toBeNull();
    // Smart on: the same text now searches, and the grid is asked for everything again
    fireEvent.click(screen.getByTestId("toolbar-smart"));
    await screen.findByTestId("search-panel");
    await waitFor(() => expect(screen.getByTestId("search-status").getAttribute("data-query")).toBe("login"));
    await waitFor(() => expect(host.spies.getRevisions.mock.calls.at(-1)?.[0]).toMatchObject({ text: "", smart: false }));
    expect(pressed("toolbar-smart")).toBe("true");
    // Typing more in smart mode searches again but does not read the history again: the grid does not depend on it
    const reads = host.spies.getRevisions.mock.calls.length;
    await searchFor("login form");
    expect(host.spies.getRevisions.mock.calls.length).toBe(reads);
  });

  it("opens when a command asks for it: Smart on and the cursor in the field, with the Find bar still its own surface", async () => {
    const host = await mounted();
    expect(screen.queryByTestId("search-panel")).toBeNull();
    host.emit(HOST_EVENTS.browseRequest, { kind: "search" });
    await waitFor(() => expect(pressed("toolbar-smart")).toBe("true"));
    expect(document.activeElement).toBe(field());
    host.emit(HOST_EVENTS.browseRequest, { kind: "find" });
    await screen.findByTestId("find-bar");
  });

  it("opens from the Find bar's Smart search button", async () => {
    // The Find bar stays its own surface; its button only leads to the field
    const host = await mounted();
    host.emit(HOST_EVENTS.browseRequest, { kind: "find" });
    await screen.findByTestId("find-bar");
    fireEvent.click(screen.getByTestId("find-smart-search"));
    await waitFor(() => expect(pressed("toolbar-smart")).toBe("true"));
    expect(document.activeElement).toBe(field());
  });

  it("asks the host to search with the field's toggles, and selects the clicked commit in the grid", async () => {
    const host = createFakeHost();
    host.searchResponse = respond([hit({ objectId: FEATURE_ID, subject: "Login form", subjectRanges: [{ start: 0, end: 5 }] })]);
    await mounted(host);
    fireEvent.click(screen.getByTestId("toolbar-smart"));
    await searchFor("login");
    expect(host.spies.searchCommits).toHaveBeenCalledWith({ query: "login", scope: "all-branches", matchCase: false, wholeWord: false, semantic: true });
    fireEvent.click(screen.getByTestId("search-hit"));
    // Revealing selects the commit: the host is told the new selection
    await waitFor(() => expect(host.spies.setSelection).toHaveBeenLastCalledWith([FEATURE_ID]));
  });

  it("drives the hits from the field: Enter reveals the active one, and Escape clears the text and leaves the grid as it was", async () => {
    const host = createFakeHost();
    host.searchResponse = respond([hit({ objectId: FEATURE_ID, subject: "Login form", subjectRanges: [] })]);
    await mounted(host);
    fireEvent.click(screen.getByTestId("toolbar-smart"));
    await searchFor("login");
    fireEvent.keyDown(field(), { key: "Enter" });
    await waitFor(() => expect(host.spies.setSelection).toHaveBeenLastCalledWith([FEATURE_ID]));
    fireEvent.keyDown(field(), { key: "Escape" });
    await waitFor(() => expect(screen.queryByTestId("search-panel")).toBeNull());
    expect((field() as HTMLInputElement).value).toBe("");
    expect(screen.getByTestId(`row-${MERGE_ID}`)).toBeTruthy();
    // Smart stays on: the next thing typed searches again
    expect(pressed("toolbar-smart")).toBe("true");
  });

  it("greys out Regex while Smart is on, and gives it back (still on) when Smart is switched off", async () => {
    // Regex is set first, in plain mode, so the test can tell "forced off" from "never on"
    await mounted();
    fireEvent.click(screen.getByTestId("toolbar-regex"));
    expect(pressed("toolbar-regex")).toBe("true");
    fireEvent.click(screen.getByTestId("toolbar-smart"));
    expect((screen.getByTestId("toolbar-regex") as HTMLButtonElement).disabled).toBe(true);
    expect(pressed("toolbar-regex")).toBe("false");
    fireEvent.click(screen.getByTestId("toolbar-smart"));
    expect((screen.getByTestId("toolbar-regex") as HTMLButtonElement).disabled).toBe(false);
    expect(pressed("toolbar-regex")).toBe("true");
  });

  it("gives every toggle a tooltip that says what it does, and the greyed-out Regex says why", async () => {
    // Each button is named by its tooltip (title and accessible name), so a hover or a screen reader says what it does
    await mounted();
    const tip = (id: string): string => screen.getByTestId(id).getAttribute("title") ?? "";
    expect(tip("toolbar-match-case")).toBe("Match case");
    expect(tip("toolbar-whole-word")).toBe("Match whole word");
    expect(tip("toolbar-regex")).toBe("Use regular expression");
    // Smart's tooltip is long (it lists the operators), so only its opening words are pinned
    expect(tip("toolbar-smart")).toMatch(/^Smart search: rank commits by words and by meaning/);
    expect(screen.getByTestId("toolbar-match-case").getAttribute("aria-label")).toBe("Match case");
    // Smart on: Regex is disabled, and its tooltip explains it instead of leaving a dead button
    fireEvent.click(screen.getByTestId("toolbar-smart"));
    // The tooltip's reason: regular expressions are for the filter, not for Smart search
    expect(tip("toolbar-regex")).toMatch(/not to Smart search/);
  });

  it("names the mode in the field's hint", async () => {
    await mounted();
    expect(field().getAttribute("placeholder")).toBe("Filter commits, files…");
    fireEvent.click(screen.getByTestId("toolbar-smart"));
    expect(field().getAttribute("placeholder")).toBe("Smart search commits…");
  });

  it("shows a failed search without breaking the panel", async () => {
    // The host rejects the search; the grid beside the panel must stay as it was
    const host = createFakeHost();
    host.searchError = "repository closed";
    await mounted(host);
    fireEvent.click(screen.getByTestId("toolbar-smart"));
    fireEvent.change(field(), { target: { value: "login" } });
    await waitFor(() => expect(screen.getByRole("alert").textContent).toContain("repository closed"));
    expect(screen.getByTestId(`row-${MERGE_ID}`)).toBeTruthy();
  });
});

describe("the toolbar field's toggles in plain mode", () => {
  async function mounted(host: FakeHost = createFakeHost()): Promise<FakeHost> {
    render(<App runtime={host.runtime} now={() => NOW} />);
    await screen.findByRole("toolbar");
    await screen.findByTestId(`row-${MERGE_ID}`);
    return host;
  }

  it("send Match case, Whole word and Regex to the host with the filter request", async () => {
    // The toggles are part of the filter, so the host maps them to git flags and a pattern (see revision-request)
    const host = await mounted();
    fireEvent.change(screen.getByTestId("toolbar-search"), { target: { value: "login" } });
    fireEvent.click(screen.getByTestId("toolbar-match-case"));
    fireEvent.click(screen.getByTestId("toolbar-whole-word"));
    fireEvent.click(screen.getByTestId("toolbar-regex"));
    await waitFor(() => expect(host.spies.getRevisions.mock.calls.at(-1)?.[0]).toMatchObject({ text: "login", matchCase: true, wholeWord: true, regex: true, smart: false }));
    expect(screen.getByTestId("toolbar-match-case").getAttribute("aria-pressed")).toBe("true");
  });

  it("keep the typed text and the focus when a toggle is clicked, so typing goes on", async () => {
    await mounted();
    const field = screen.getByTestId("toolbar-search");
    fireEvent.change(field, { target: { value: "login" } });
    // A press on a toggle is stopped from taking the focus away from the field
    const notPrevented = fireEvent.mouseDown(screen.getByTestId("toolbar-whole-word"));
    expect(notPrevented).toBe(false);
    expect((field as HTMLInputElement).value).toBe("login");
  });
});
