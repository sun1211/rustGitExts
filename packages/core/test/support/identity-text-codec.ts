import type { TextCodec } from "../../src/interfaces/git-runner.js";

/** A `TextCodec` fake for tests: always UTF-8, via the platform-independent TextEncoder/TextDecoder globals. */
export const identityTextCodec: TextCodec = {
  decode: (bytes) => new TextDecoder().decode(bytes),
  encode: (text) => new TextEncoder().encode(text),
};

export function utf8(text: string): Uint8Array {
  return new TextEncoder().encode(text);
}
