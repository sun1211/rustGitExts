import { describe, expect, it } from "vitest";
import { findRevisionLinks, parseLinkDefinitions, type LinkDefinition } from "../../../src/features/external-links/index.js";

const github: LinkDefinition = { name: "gh", category: "GitHub", enabled: true, searchIn: ["message"], searchPattern: "#\\d+", nestedPattern: "\\d+", urlTemplate: "https://x/issues/{0}" };

describe("findRevisionLinks", () => {
  it("turns issue ids in the message into links, once each", () => {
    const links = findRevisionLinks([github], { message: "Fix #12 and #12 and #7", localBranches: [], remoteBranches: [] });
    expect(links).toEqual([
      { caption: "#12", url: "https://x/issues/12" },
      { caption: "#7", url: "https://x/issues/7" },
    ]);
  });

  it("searches branch names when asked, skips disabled rules and invalid regexes", () => {
    const jira: LinkDefinition = { ...github, name: "jira", searchIn: ["localBranch"], searchPattern: "[A-Z]+-\\d+", nestedPattern: "", urlTemplate: "https://j/{0}" };
    const context = { message: "#5", localBranches: ["feature/ABC-42-thing"], remoteBranches: [] };
    expect(findRevisionLinks([jira], context)).toEqual([{ caption: "ABC-42", url: "https://j/ABC-42" }]);
    expect(findRevisionLinks([{ ...jira, enabled: false }], context)).toEqual([]);
    expect(findRevisionLinks([{ ...jira, searchPattern: "(" }], context)).toEqual([]);
  });

  it("parses stored definitions and ignores junk", () => {
    expect(parseLinkDefinitions(JSON.stringify([github, { nope: 1 }]))).toEqual([github]);
    expect(parseLinkDefinitions("not json")).toEqual([]);
    expect(parseLinkDefinitions(undefined)).toEqual([]);
  });
});
