import { describe, expect, it } from "vitest";
import { redactArgv, redactUrl, redactUrlsInText } from "../../src/log/redact.js";

describe("redactUrl / redactArgv", () => {
  it("strips userinfo from a URL and keeps scheme and host", () => {
    expect(redactUrl("https://someone:secret@example.com/x.git")).toBe("https://***@example.com/x.git");
  });

  it("redacts URL tokens and token-looking flags in argv", () => {
    expect(redactArgv(["remote", "add", "o", "https://u:p@h/x.git", "--token=abc"])).toEqual(["remote", "add", "o", "https://***@h/x.git", "--token=***"]);
  });
});

describe("redactUrlsInText", () => {
  it("redacts every URL's userinfo inside command output, on every line", () => {
    const output = "origin\thttps://a:pw1@host.example/r.git (fetch)\norigin\thttps://a:pw1@host.example/r.git (push)\nremote.x.url=ssh://git:tok@h/y";
    expect(redactUrlsInText(output)).toBe("origin\thttps://***@host.example/r.git (fetch)\norigin\thttps://***@host.example/r.git (push)\nremote.x.url=ssh://***@h/y");
  });

  it("leaves text without credentials untouched (including scp-style and plain URLs)", () => {
    const text = "git@github.com:owner/repo.git\nhttps://example.com/a@b\nnothing here";
    expect(redactUrlsInText(text)).toBe(text);
  });
});
