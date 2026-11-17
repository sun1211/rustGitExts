import { describe, expect, it } from "vitest";
import { DEFAULT_REVISION_FILTER } from "../../src/shared/service-contract.js";
import { toHistoryFilter } from "../../src/webview/browse/hooks.js";

describe("toHistoryFilter", () => {
  it("leaves a filter that narrows the grid by text as it is", () => {
    const filter = { ...DEFAULT_REVISION_FILTER, text: "fix", matchCase: true, regex: true };
    expect(toHistoryFilter(filter)).toBe(filter);
  });

  it("drops the text and its toggles in smart mode, so typing there never reads the history again", () => {
    const smart = { ...DEFAULT_REVISION_FILTER, text: "retry", matchCase: true, wholeWord: true, regex: true, smart: true };
    expect(toHistoryFilter(smart)).toEqual(DEFAULT_REVISION_FILTER);
    // Each keystroke gives the same filter, hence the same request key
    expect(toHistoryFilter({ ...smart, text: "retry the" })).toEqual(toHistoryFilter(smart));
  });

  it("drops the toggles when nothing is typed, so switching them on an empty field does not reload the grid", () => {
    expect(toHistoryFilter({ ...DEFAULT_REVISION_FILTER, text: "  ", wholeWord: true })).toEqual(DEFAULT_REVISION_FILTER);
  });

  it("keeps everything else the filter says", () => {
    const filter = { ...DEFAULT_REVISION_FILTER, text: "x", smart: true, scope: "current" as const, pathFilter: "src", firstParentOnly: true };
    expect(toHistoryFilter(filter)).toMatchObject({ scope: "current", pathFilter: "src", firstParentOnly: true });
  });
});
