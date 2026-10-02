import { describe, expect, it } from "vitest";
import { BODY_PREVIEW_MAX_CHARS, BODY_PREVIEW_MAX_LINES, previewRevisionBody, type GitRevision } from "../../src/domain/models/revision.js";
import { parseObjectId } from "../../src/domain/primitives.js";

function revisionWithBody(body: string | undefined): GitRevision {
  return {
    objectId: parseObjectId("a".repeat(40)),
    refs: [],
    parentIds: [],
    treeId: undefined,
    author: "A",
    authorEmail: "a@example.com",
    authorUnixTime: 1,
    committer: "A",
    committerEmail: "a@example.com",
    commitUnixTime: 1,
    subject: "Subject",
    body,
    hasMultiLineMessage: body !== undefined,
    notes: undefined,
    isAutostash: false,
    reflogSelector: undefined,
  };
}

describe("previewRevisionBody", () => {
  it("leaves a short message untouched (same object, nothing flagged)", () => {
    const revision = revisionWithBody("Subject\n\nOne line of detail.");
    expect(previewRevisionBody(revision)).toBe(revision);
  });

  it("leaves a revision without a body untouched", () => {
    const revision = revisionWithBody(undefined);
    expect(previewRevisionBody(revision)).toBe(revision);
  });

  it("keeps the first lines of a long message and flags it as truncated", () => {
    const lines = Array.from({ length: 20 }, (_, index) => `line ${index}`);
    const preview = previewRevisionBody(revisionWithBody(lines.join("\n")));
    expect(preview.body).toBe(lines.slice(0, BODY_PREVIEW_MAX_LINES).join("\n"));
    expect(preview.isBodyTruncated).toBe(true);
  });

  it("cuts a message with few but very long lines at the character limit", () => {
    const preview = previewRevisionBody(revisionWithBody(`Subject\n\n${"x".repeat(5000)}`));
    expect(preview.body).toHaveLength(BODY_PREVIEW_MAX_CHARS);
    expect(preview.isBodyTruncated).toBe(true);
  });

  it("keeps a message of exactly the line limit whole", () => {
    const body = Array.from({ length: BODY_PREVIEW_MAX_LINES }, (_, index) => `l${index}`).join("\n");
    const revision = revisionWithBody(body);
    expect(previewRevisionBody(revision)).toBe(revision);
  });
});
