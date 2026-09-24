import { describe, expect, it } from "vitest";
import { iconvTextCodec } from "../src/iconv-text-codec.js";

describe("iconvTextCodec", () => {
  it("round-trips UTF-8 text", () => {
    const bytes = iconvTextCodec.encode("héllo wörld", "utf-8");
    expect(iconvTextCodec.decode(bytes, "utf-8")).toBe("héllo wörld");
  });

  it("decodes a non-UTF-8 encoding (ISO-8859-1)", () => {
    const bytes = iconvTextCodec.encode("café", "iso-8859-1");
    expect(iconvTextCodec.decode(bytes, "iso-8859-1")).toBe("café");
  });
});
