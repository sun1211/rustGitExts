/**
 * A small, dependency-free MD5 implementation (RFC 1321). Gravatar's URL scheme is hard-wired to
 * MD5 of the lowercased, trimmed email address, and the Web Crypto `SubtleCrypto` API does not
 * offer MD5 (only the SHA family), so this is the only way to build a Gravatar URL without adding
 * a Node-only dependency that would break `core`'s "no Node built-ins" rule (it must also run
 * under `test:browser`).
 */

// Per-round left-rotation amounts and the sine-derived additive constants (RFC 1321 §3.4).
const SHIFT_AMOUNTS = [7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21];
const ADD_CONSTANTS = Array.from({ length: 64 }, (_, index) => Math.floor(Math.abs(Math.sin(index + 1)) * 2 ** 32) >>> 0);

function rotateLeft(value: number, amount: number): number {
  return ((value << amount) | (value >>> (32 - amount))) >>> 0;
}

/** UTF-8 encode, then pad to a multiple of 64 bytes per the MD5 message-padding rule. */
function toPaddedBlocks(text: string): readonly number[] {
  const bytes = [...new TextEncoder().encode(text)];
  const bitLength = bytes.length * 8;
  bytes.push(0x80);
  while (bytes.length % 64 !== 56) {
    bytes.push(0);
  }
  for (let index = 0; index < 8; index += 1) {
    // Message length as a 64-bit little-endian integer; bitLength fits in 32 bits for any realistic email.
    bytes.push(index < 4 ? (bitLength >>> (8 * index)) & 0xff : 0);
  }
  const words: number[] = [];
  for (let index = 0; index < bytes.length; index += 4) {
    words.push((bytes[index] ?? 0) | ((bytes[index + 1] ?? 0) << 8) | ((bytes[index + 2] ?? 0) << 16) | ((bytes[index + 3] ?? 0) << 24));
  }
  return words;
}

/** The MD5 hex digest of `text` (lowercase hex, no leading `0x`), for Gravatar URL hashes. */
export function md5Hex(text: string): string {
  const words = toPaddedBlocks(text);
  let [a0, b0, c0, d0] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476];
  for (let chunkStart = 0; chunkStart < words.length; chunkStart += 16) {
    const chunk = words.slice(chunkStart, chunkStart + 16);
    let [a, b, c, d] = [a0, b0, c0, d0];
    for (let round = 0; round < 64; round += 1) {
      let f: number;
      let g: number;
      if (round < 16) {
        f = (b & c) | (~b & d);
        g = round;
      } else if (round < 32) {
        f = (d & b) | (~d & c);
        g = (5 * round + 1) % 16;
      } else if (round < 48) {
        f = b ^ c ^ d;
        g = (3 * round + 5) % 16;
      } else {
        f = c ^ (b | ~d);
        g = (7 * round) % 16;
      }
      const temp = d;
      d = c;
      c = b;
      const sum = (a + f + (ADD_CONSTANTS[round] ?? 0) + (chunk[g] ?? 0)) >>> 0;
      b = (b + rotateLeft(sum, SHIFT_AMOUNTS[round] ?? 0)) >>> 0;
      a = temp;
    }
    a0 = (a0 + a) >>> 0;
    b0 = (b0 + b) >>> 0;
    c0 = (c0 + c) >>> 0;
    d0 = (d0 + d) >>> 0;
  }
  return [a0, b0, c0, d0].map(toLittleEndianHex).join("");
}

function toLittleEndianHex(word: number): string {
  let hex = "";
  for (let byteIndex = 0; byteIndex < 4; byteIndex += 1) {
    hex += ((word >>> (8 * byteIndex)) & 0xff).toString(16).padStart(2, "0");
  }
  return hex;
}
