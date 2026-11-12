/**
 * `TextCodec` over `iconv-lite` (architect §4.4 adapter matrix): decodes git output with the
 * repo's configured commit/log encoding, which is very often not UTF-8 for older repositories.
 *
 * UTF-8, which is every call git makes unless the repository sets another log/commit encoding, is decoded natively
 * and without a copy (docs/plan/04-performance R5-04): `Buffer.from(bytes)` copied the whole output once more after it
 * had been concatenated from the process's chunks (a `git log` page is megabytes). A `Buffer` VIEW over the same bytes
 * decodes the same text with no extra allocation, and so do the other encodings, through a view instead of a copy.
 * The output is identical to `iconv.decode(..., "utf-8")`: invalid sequences become U+FFFD, a leading byte-order mark
 * is dropped, an empty input is an empty string (`iconv-text-codec.test.ts` checks it over random bytes).
 */
import iconv from "iconv-lite";
import type { TextCodec } from "@gitext/core/interfaces";

/** `utf-8`, `UTF8`, `utf_8`…: the spellings git config values use for UTF-8. */
function isUtf8(encoding: string): boolean {
  return /^utf[-_]?8$/i.test(encoding);
}

const BOM = "\uFEFF";

export const iconvTextCodec: TextCodec = {
  decode: (bytes, encoding) => {
    // A view over the same memory: no copy (`Buffer.from(Uint8Array)` would copy the whole output)
    const view = Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    if (!isUtf8(encoding)) {
      return iconv.decode(view, encoding);
    }
    const text = view.toString("utf8");
    // iconv-lite drops a leading byte-order mark when decoding; `toString` keeps it
    return text.startsWith(BOM) ? text.slice(1) : text;
  },
  encode: (text, encoding) => new Uint8Array(iconv.encode(text, encoding)),
};
