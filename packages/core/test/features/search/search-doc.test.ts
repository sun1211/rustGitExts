import { describe, expect, it } from "vitest";
import { embeddingTextOf, termFrequencies, toSearchDoc } from "../../../src/features/search/search-doc.js";
import { SEARCH_DOC_TEXT_MAX_CHARS } from "../../../src/features/search/limits.js";
import { INDEX_ID, WORK_TREE_ID } from "../../../src/domain/primitives.js";
import { fakeCommitId, makeFakeRevision } from "../../../src/testing/index.js";

describe("toSearchDoc", () => {
  it("keeps the display fields of a commit", () => {
    const doc = toSearchDoc(makeFakeRevision(7, { subject: "fix: crash", author: "Ana Silva", authorEmail: "ana@example.com", time: 1234 }));
    expect(doc).toMatchObject({ id: fakeCommitId(7), subject: "fix: crash", author: "Ana Silva", authorEmail: "ana@example.com", unixTime: 1234 });
  });

  it("uses the subject as the whole message of a single-line commit", () => {
    expect(toSearchDoc(makeFakeRevision(1, { subject: "just a subject" }))?.message).toBe("just a subject");
  });

  it("uses the full body (subject first) of a multi-line commit", () => {
    const doc = toSearchDoc(makeFakeRevision(1, { subject: "subject", body: "line one\nline two" }));
    expect(doc?.message).toBe("subject\n\nline one\nline two");
  });

  it("cuts a huge message to the named limit", () => {
    // A pasted log or patch must not bloat the index
    const doc = toSearchDoc(makeFakeRevision(1, { subject: "subject", body: "x".repeat(SEARCH_DOC_TEXT_MAX_CHARS * 3) }));
    expect(doc?.message.length).toBe(SEARCH_DOC_TEXT_MAX_CHARS);
  });

  it("collapses whitespace in the literal-match text and includes the author", () => {
    const doc = toSearchDoc(makeFakeRevision(1, { subject: "retry   the\n\nfetch", author: "Ana  Silva" }));
    expect(doc?.haystack).toBe("retry the fetch Ana Silva");
  });

  it("skips the artificial working-tree and index rows: they are not commits", () => {
    const base = makeFakeRevision(1, { subject: "uncommitted" });
    expect(toSearchDoc({ ...base, objectId: WORK_TREE_ID })).toBeUndefined();
    expect(toSearchDoc({ ...base, objectId: INDEX_ID })).toBeUndefined();
  });
});

describe("termFrequencies", () => {
  it("weights a subject word above an author word above a body word", () => {
    const doc = toSearchDoc(makeFakeRevision(1, { subject: "alpha", body: "beta", author: "gamma" }));
    expect(doc).toBeDefined();
    const frequencies = termFrequencies(doc ?? makeFakeRevisionDoc());
    expect(frequencies.get("alpha")).toBe(3);
    expect(frequencies.get("gamma")).toBe(2);
    expect(frequencies.get("beta")).toBe(1);
  });

  it("does not count the subject twice when the body repeats it as its first line", () => {
    const doc = toSearchDoc(makeFakeRevision(1, { subject: "alpha", body: "beta" }));
    expect(termFrequencies(doc ?? makeFakeRevisionDoc()).get("alpha")).toBe(3);
  });
});

describe("embeddingTextOf", () => {
  it("embeds the message without the author (a name says nothing about the change)", () => {
    const doc = toSearchDoc(makeFakeRevision(1, { subject: "fix crash", author: "Zed Zebra" }));
    expect(embeddingTextOf(doc ?? makeFakeRevisionDoc())).toBe("fix crash");
  });
});

function makeFakeRevisionDoc(): never {
  // Unreachable in these tests (toSearchDoc returned a doc); keeps the types honest without a non-null assertion
  throw new Error("expected a SearchDoc");
}
