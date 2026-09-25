import { describe, expect, it } from "vitest";
import { buildCredentialInput, parseCredentialOutput } from "../../../src/git/parsers/credential.js";

describe("parseCredentialOutput", () => {
  it("parses key=value lines into a FilledCredential", () => {
    const output = "protocol=https\nhost=github.com\nusername=alice\npassword=hunter2\n";
    expect(parseCredentialOutput(output)).toEqual({ protocol: "https", host: "github.com", username: "alice", password: "hunter2" });
  });

  it("ignores unknown keys and malformed lines", () => {
    expect(parseCredentialOutput("username=bob\nnot-a-line\nunknown=x\n")).toEqual({ username: "bob" });
  });

  it("returns an empty object for empty input", () => {
    expect(parseCredentialOutput("")).toEqual({});
  });
});

describe("buildCredentialInput", () => {
  it("builds a url= line terminated by a blank line", () => {
    const bytes = buildCredentialInput("https://github.com/x/y.git");
    expect(new TextDecoder().decode(bytes)).toBe("url=https://github.com/x/y.git\n\n");
  });
});
