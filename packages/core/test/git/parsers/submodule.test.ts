import { describe, expect, it } from "vitest";
import { parseSubmoduleStatusOutput } from "../../../src/git/parsers/submodule.js";

const H = "a".repeat(40);

describe("parseSubmoduleStatusOutput", () => {
  it("parses an up-to-date submodule", () => {
    const [sub] = parseSubmoduleStatusOutput(` ${H} libs/foo (heads/main)`);
    expect(sub).toMatchObject({ path: "libs/foo", state: "up-to-date", commitId: H });
  });

  it("parses a not-initialized submodule", () => {
    const [sub] = parseSubmoduleStatusOutput(`-${H} libs/foo`);
    expect(sub?.state).toBe("not-initialized");
  });

  it("parses a dirty (different-commit) submodule", () => {
    const [sub] = parseSubmoduleStatusOutput(`+${H} libs/foo (heads/main)`);
    expect(sub).toMatchObject({ state: "different-commit", isDirty: true });
  });

  it("parses a merge-conflict submodule", () => {
    const [sub] = parseSubmoduleStatusOutput(`U${H} libs/foo`);
    expect(sub?.state).toBe("merge-conflicts");
  });
});
