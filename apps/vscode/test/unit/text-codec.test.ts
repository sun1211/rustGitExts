import { iconvTextCodec } from "@gitext/node";
import { describe, expect, it } from "vitest";
import { textCodec } from "../../src/host/composition/text-codec.js";

const utf8 = (text: string): Uint8Array => new Uint8Array(Buffer.from(text, "utf8"));

describe("textCodec matches the iconv-lite codec it replaced", () => {
  const samples: readonly (readonly [string, Uint8Array])[] = [
    ["ascii", utf8("commit abc123\n")],
    ["multi-byte", utf8("fix: café – 日本語 🚀")],
    ["leading BOM (dropped, as iconv-lite does)", new Uint8Array([0xef, 0xbb, 0xbf, ...utf8("hello")])],
    ["invalid bytes (U+FFFD)", new Uint8Array([0x61, 0xff, 0xfe, 0x62, 0xc3])],
    ["empty", new Uint8Array()],
  ];

  for (const spelling of ["utf-8", "UTF-8", "utf8", "UTF8", "utf_8"]) {
    for (const [name, bytes] of samples) {
      it(`decodes ${name} as ${spelling}`, () => {
        expect(textCodec.decode(bytes, spelling)).toBe(iconvTextCodec.decode(bytes, spelling));
      });
    }
  }

  it("decodes a view into a larger buffer (no stray bytes)", () => {
    const whole = new Uint8Array([1, 2, ...utf8("héllo"), 9]);
    const view = whole.subarray(2, whole.length - 1);
    expect(textCodec.decode(view, "utf-8")).toBe("héllo");
  });

  it("encodes UTF-8 without a BOM, like iconv-lite", () => {
    for (const text of ["", "plain", "café 日本語 🚀", "lone \ud800 surrogate"]) {
      expect([...textCodec.encode(text, "utf-8")]).toEqual([...iconvTextCodec.encode(text, "utf-8")]);
    }
  });

  it("still handles other encodings through iconv-lite (decode and encode)", () => {
    for (const encoding of ["iso-8859-1", "windows-1252", "shift_jis", "gbk", "euc-kr"]) {
      const bytes = iconvTextCodec.encode("abc é 日本", encoding);
      expect([...textCodec.encode("abc é 日本", encoding)]).toEqual([...bytes]);
      expect(textCodec.decode(bytes, encoding)).toBe(iconvTextCodec.decode(bytes, encoding));
    }
    // Latin-1 bytes that are not valid UTF-8 must not go through the UTF-8 path
    expect(textCodec.decode(new Uint8Array([0x63, 0x61, 0x66, 0xe9]), "iso-8859-1")).toBe("café");
  });
});
