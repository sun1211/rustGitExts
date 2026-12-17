/**
 * Exports `$SRC` platform results to `fixtures/platform/cases.json` (P2-07).
 * Run from `packages/node`:  pnpm exec vite-node ../../fixtures/platform/export.ts
 * Sections: paths (Node's path.posix / path.win32 join, normalize, dirname, isAbsolute over seeded strings),
 * prepends (windowsPathPrependFor), decodes (iconvTextCodec.decode over seeded bytes and several encodings),
 * encodes (iconvTextCodec.encode of seeded text).
 * Left out on purpose (documented deviations in crates/platform/src/text_codec.rs): iso-8859-1/latin1/ascii bytes
 * 0x80-0x9F (WHATWG maps them to windows-1252) and characters a single-byte encoding cannot hold when iconv-lite and
 * encoding_rs disagree on the substitute.
 */
import { writeFileSync } from "node:fs";
import { dirname, join, posix, win32 } from "node:path";
import { fileURLToPath } from "node:url";
import { windowsPathPrependFor } from "../../packages/node/src/git-discovery.js";
import { iconvTextCodec } from "../../packages/node/src/iconv-text-codec.js";

const here = dirname(fileURLToPath(import.meta.url));

function prng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const random = prng(2030);
const int = (n: number): number => Math.floor(random() * n);
const pick = <T>(items: readonly T[]): T => items[int(items.length)] as T;

const SEGMENTS = ["usr", "lib", "git-core", "mingw64", "libexec", "Program Files", "Git", ".", "..", "...", ".x", "a b", "é", "", "x.y"];
const ROOTS = ["", "/", "//", "///", "\\", "\\\\", "C:", "C:\\", "C:/", "c:\\", "D:", "\\\\server\\share", "\\\\server\\share\\", "//server/share/", "\\\\server", "\\\\", "1:\\", "C:x"];
const SEPS = ["/", "\\", "//", "\\\\", "/\\"];
function pathLike(): string {
  let out = pick(ROOTS);
  for (let i = int(5); i > 0; i -= 1) out += pick(SEGMENTS) + (i > 1 || random() < 0.7 ? pick(SEPS) : "");
  return out;
}

const paths = Array.from({ length: 1500 }, () => {
  const a = pathLike();
  const b = random() < 0.3 ? "" : pick(["git", "git.exe", "bin", "usr", "..", pathLike()]);
  const c = random() < 0.5 ? "" : pick(["bin", "x", "..", ""]);
  // Node's colon guard for relative win32 paths with ":" (>= v20) is not ported: leave those out
  const winSafe = ![a, b, c].some((part) => !win32.isAbsolute(part) && part.includes(":") && !/^[A-Za-z]:/.test(part)) && !(a.length > 0 && !win32.isAbsolute(a) && win32.normalize(a).includes(":") && !/^[A-Za-z]:/.test(a) );
  return {
    a, b, c,
    posix: { normalize: posix.normalize(a), join: posix.join(a, b, c), isAbsolute: posix.isAbsolute(a) },
    win32: winSafe ? { normalize: win32.normalize(a), join: win32.join(a, b, c), dirname: win32.dirname(a), isAbsolute: win32.isAbsolute(a) } : null,
  };
});
paths.push(...["", ".", "/", "a", "a/", "../a", "a/../..", "/..", "/a/./b//c/", "a//b"].map((a) => ({ a, b: "x", c: "", posix: { normalize: posix.normalize(a), join: posix.join(a, "x", ""), isAbsolute: posix.isAbsolute(a) }, win32: null })));

const EXEC_PATHS = ["C:\\Program Files\\Git\\mingw64\\libexec\\git-core", "D:\\tools\\Git\\mingw64\\libexec\\git-core", "C:/Program Files/Git/mingw64/libexec/git-core", "C:\\Git\\mingw64\\libexec\\git-core\\", "\\\\server\\share\\Git\\mingw64\\libexec\\git-core", "C:\\a\\b", "C:\\", "git-core", "a\\b\\c\\d"];
const prepends = EXEC_PATHS.map((exec) => ({ exec, result: windowsPathPrependFor(exec) }));

const utf8 = (text: string): Uint8Array => new Uint8Array(Buffer.from(text, "utf8"));
const hex = (bytes: Uint8Array): string => Buffer.from(bytes).toString("hex");
const decodes: { hex: string; encoding: string; text: string }[] = [];
const SAMPLES: Uint8Array[] = [utf8("commit abc123\n"), utf8("fix: café – 日本語 🚀"), new Uint8Array([0xef, 0xbb, 0xbf, ...utf8("hello")]), new Uint8Array([0x61, 0xff, 0xfe, 0x62, 0xc3]), new Uint8Array([0x61, 0xe2, 0x82]), new Uint8Array(), new Uint8Array([0xef, 0xbb, 0xbf]), new Uint8Array([0xef, 0xbb, 0xbf, 0xef, 0xbb, 0xbf, 0x61])];
for (const spelling of ["utf-8", "UTF-8", "utf8", "UTF8", "utf_8"]) for (const bytes of SAMPLES) decodes.push({ hex: hex(bytes), encoding: spelling, text: iconvTextCodec.decode(bytes, spelling) });
for (let round = 0; round < 1500; round += 1) {
  const bytes = new Uint8Array(int(64));
  for (let index = 0; index < bytes.length; index += 1) {
    const roll = int(4);
    bytes[index] = roll === 0 ? int(128) : roll === 1 ? 0x80 + int(64) : roll === 2 ? 0xc0 + int(40) : int(256);
  }
  const withBom = int(8) === 0 ? new Uint8Array([0xef, 0xbb, 0xbf, ...bytes]) : bytes;
  decodes.push({ hex: hex(withBom), encoding: "utf-8", text: iconvTextCodec.decode(withBom, "utf-8") });
}
// Every byte of some single-byte encodings, and pairs of bytes of a few multi-byte ones
for (const encoding of ["windows-1252", "windows-1251", "iso-8859-2", "iso-8859-15", "koi8-r", "windows-1250"]) {
  // One byte at a time, so a byte the table leaves undefined is its own case
  for (let byte = 0; byte < 256; byte += 1) {
    const single = new Uint8Array([byte]);
    decodes.push({ hex: hex(single), encoding, text: iconvTextCodec.decode(single, encoding) });
  }
  const all = new Uint8Array(256).map((_, index) => index).filter((byte) => iconvTextCodec.decode(new Uint8Array([byte]), encoding) !== "\ufffd");
  decodes.push({ hex: hex(all), encoding, text: iconvTextCodec.decode(all, encoding) });
}
for (const encoding of ["utf-16le", "utf-16be"]) {
  for (const text of ["", "a", "héllo 😀", "\u{feff}x"]) {
    const bytes = new Uint8Array(Buffer.from(text, encoding === "utf-16le" ? "utf16le" : "utf16le"));
    const swapped = encoding === "utf-16be" ? new Uint8Array(bytes.map((_, i) => bytes[i ^ 1] ?? 0)) : bytes;
    decodes.push({ hex: hex(swapped), encoding, text: iconvTextCodec.decode(swapped, encoding) });
  }
}

const TEXTS = ["", "héllo wörld", "café", "ñandú", "日本語", "😀", "mixed é ß ж", "line\nbreak", "\u{feff}bom"];
const encodes = ["utf-8", "utf-16le", "utf-16be", "windows-1252", "windows-1251", "iso-8859-2"].flatMap((encoding) => TEXTS.map((text) => ({ text, encoding, hex: hex(iconvTextCodec.encode(text, encoding)) })));

writeFileSync(join(here, "cases.json"), JSON.stringify({ paths, prepends, decodes, encodes }));
console.log(`paths=${paths.length} win=${paths.filter((p) => p.win32 !== null).length} decodes=${decodes.length} encodes=${encodes.length}`);
