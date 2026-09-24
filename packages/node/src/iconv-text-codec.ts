/**
 * `TextCodec` over `iconv-lite` (architect §4.4 adapter matrix): decodes git output with the
 * repo's configured commit/log encoding, which is very often not UTF-8 for older repositories.
 */
import iconv from "iconv-lite";
import type { TextCodec } from "@gitext/core/interfaces";

export const iconvTextCodec: TextCodec = {
  decode: (bytes, encoding) => iconv.decode(Buffer.from(bytes), encoding),
  encode: (text, encoding) => new Uint8Array(iconv.encode(text, encoding)),
};
