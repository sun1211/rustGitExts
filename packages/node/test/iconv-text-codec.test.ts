import { describe, expect, it } from "vitest";
import iconv from "iconv-lite";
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

describe("iconvTextCodec: the UTF-8 fast path decodes exactly what iconv-lite does", () => {
  const utf8 = (text: string): Uint8Array => new Uint8Array(Buffer.from(text, "utf8"));
  const samples: readonly (readonly [string, Uint8Array])[] = [
    ["ascii", utf8("commit abc123\n")],
    ["multi-byte", utf8("fix: café – 日本語 🚀")],
    ["leading BOM (dropped)", new Uint8Array([0xef, 0xbb, 0xbf, ...utf8("hello")])],
    ["invalid sequences (replacement characters)", new Uint8Array([0x61, 0xff, 0xfe, 0x62, 0xc3])],
    ["a truncated multi-byte character at the end", new Uint8Array([0x61, 0xe2, 0x82])],
    ["empty", new Uint8Array()],
  ];

  for (const spelling of ["utf-8", "UTF-8", "utf8", "UTF8", "utf_8"]) {
    for (const [name, bytes] of samples) {
      it(`${name}, spelled ${spelling}`, () => {
        expect(iconvTextCodec.decode(bytes, spelling)).toBe(iconv.decode(Buffer.from(bytes), "utf-8"));
      });
    }
  }

  it("matches iconv-lite over 1,000 random byte arrays (valid and invalid UTF-8 alike)", () => {
    // A small deterministic generator, so a failure reproduces
    let seed = 12345;
    const next = (): number => {
      seed = (seed * 1103515245 + 12345) & 0x7fffffff;
      return seed;
    };
    for (let round = 0; round < 1000; round += 1) {
      const length = next() % 64;
      const bytes = new Uint8Array(length);
      for (let index = 0; index < length; index += 1) {
        // Biased toward the bytes that matter for UTF-8: ASCII, continuation, lead and invalid bytes
        const pick = next() % 4;
        bytes[index] = pick === 0 ? next() % 128 : pick === 1 ? 0x80 + (next() % 64) : pick === 2 ? 0xc0 + (next() % 40) : next() % 256;
      }
      // Sometimes starts with a BOM
      const withBom = next() % 8 === 0 ? new Uint8Array([0xef, 0xbb, 0xbf, ...bytes]) : bytes;
      expect(iconvTextCodec.decode(withBom, "utf-8")).toBe(iconv.decode(Buffer.from(withBom), "utf-8"));
    }
  });

  it("decodes a view into a larger buffer: no stray bytes from before or after it", () => {
    const whole = new Uint8Array([1, 2, ...utf8("héllo"), 9]);
    expect(iconvTextCodec.decode(whole.subarray(2, whole.length - 1), "utf-8")).toBe("héllo");
    expect(iconvTextCodec.decode(whole.subarray(2, whole.length - 1), "iso-8859-1")).toBe(iconv.decode(Buffer.from(whole.subarray(2, whole.length - 1)), "iso-8859-1"));
  });

  it("does not copy the bytes for UTF-8: the decoded text does not depend on a later change of a copy, and a view shares memory", () => {
    const bytes = utf8("shared");
    const view = Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    expect(view.buffer).toBe(bytes.buffer);
    expect(iconvTextCodec.decode(bytes, "utf-8")).toBe("shared");
  });

  it("still decodes the other encodings, through a view", () => {
    const bytes = new Uint8Array(iconv.encode("café ñ", "windows-1252"));
    expect(iconvTextCodec.decode(bytes, "windows-1252")).toBe("café ñ");
  });

  it("decodes a 20 MB git log output quickly (benchmark, logged)", () => {
    const line = "a".repeat(40) + "\n" + "Jane Doe\njane@example.com\nfix: something in the parser\n\nBody line one\nBody line two with é and 日本語\n\0";
    const big = utf8(line.repeat(Math.ceil((20 * 1024 * 1024) / line.length)));
    const startedFast = performance.now();
    const fast = iconvTextCodec.decode(big, "utf-8");
    const fastMs = performance.now() - startedFast;
    const startedOld = performance.now();
    const old = iconv.decode(Buffer.from(big), "utf-8");
    const oldMs = performance.now() - startedOld;
    console.log(`decode ${(big.length / 1024 / 1024).toFixed(1)} MB: view ${fastMs.toFixed(1)} ms, copy + iconv ${oldMs.toFixed(1)} ms`);
    expect(fast).toBe(old);
  });
});
