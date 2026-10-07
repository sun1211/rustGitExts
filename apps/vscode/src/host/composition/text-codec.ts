/**
 * The host's `TextCodec`: UTF-8 (every call git makes unless the repository sets another log/commit
 * encoding) is decoded and encoded natively, and `iconv-lite` (about 480 KB, 2/3 of the host bundle) is only
 * loaded the first time another encoding is asked for. Output is identical to `iconvTextCodec` for both paths.
 */
import type { TextCodec } from "@gitext/core/interfaces";

interface IconvLike {
  decode(bytes: Buffer, encoding: string): string;
  encode(text: string, encoding: string): Buffer;
}

let iconv: IconvLike | undefined;

function loadIconv(): IconvLike {
  // Bundled, esbuild replaces the variable with the path of the separate `iconv.cjs` bundle next to
  // `extension.cjs`; from source (the tests) it is the package itself
  iconv ??= require(process.env["GITEXT_ICONV_PATH"] ?? "iconv-lite") as IconvLike;
  return iconv;
}

/** `utf-8`, `UTF8`, `utf_8`…: the spellings git config values use for UTF-8. */
function isUtf8(encoding: string): boolean {
  return /^utf[-_]?8$/i.test(encoding);
}

const BOM = "﻿";

export const textCodec: TextCodec = {
  decode(bytes, encoding) {
    if (!isUtf8(encoding)) {
      return loadIconv().decode(Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength), encoding);
    }
    // A view over the same bytes (no copy); invalid sequences become U+FFFD exactly as iconv-lite does
    const text = Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength).toString("utf8");
    // iconv-lite drops a leading byte-order mark when decoding; `toString` keeps it
    return text.startsWith(BOM) ? text.slice(1) : text;
  },
  encode(text, encoding) {
    if (!isUtf8(encoding)) {
      return new Uint8Array(loadIconv().encode(text, encoding));
    }
    return new Uint8Array(Buffer.from(text, "utf8"));
  },
};
