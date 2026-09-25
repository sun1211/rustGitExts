import { describe, expect, it } from "vitest";
import { buildRebaseTodo, validateRebaseTodo, type RebaseTodoEntry } from "../../../src/features/rebase-todo/index.js";

const entries: RebaseTodoEntry[] = [
  { action: "pick", objectId: "aaa", subject: "first" },
  { action: "reword", objectId: "bbb", subject: "second", message: "new" },
  { action: "squash", objectId: "ccc", subject: "third" },
  { action: "drop", objectId: "ddd", subject: "multi\nline" },
];

describe("buildRebaseTodo", () => {
  it("writes each action, expressing reword as pick + exec amend", () => {
    const text = buildRebaseTodo(entries, (index) => `/tmp/msg ${index}`);
    expect(text.split("\n")).toEqual([
      "pick aaa first",
      "pick bbb second",
      "exec git commit --amend -F '/tmp/msg 1'",
      "squash ccc third",
      "drop ddd multi line",
      "",
    ]);
  });
});

describe("validateRebaseTodo", () => {
  it("rejects a leading squash/fixup and an all-dropped list", () => {
    expect(validateRebaseTodo([{ action: "squash", objectId: "a", subject: "x" }])).toMatch(/cannot be "squash"/);
    expect(validateRebaseTodo([{ action: "drop", objectId: "a", subject: "x" }])).toMatch(/nothing to rebase/);
    expect(validateRebaseTodo(entries)).toBeUndefined();
  });
});
