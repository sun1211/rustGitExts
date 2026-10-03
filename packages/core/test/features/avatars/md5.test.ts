import { describe, expect, it } from "vitest";
import { md5Hex } from "../../../src/features/avatars/md5.js";

describe("md5Hex", () => {
  it("matches the RFC 1321 test vectors", () => {
    expect(md5Hex("")).toBe("d41d8cd98f00b204e9800998ecf8427e");
    expect(md5Hex("abc")).toBe("900150983cd24fb0d6963f7d28e17f72");
    expect(md5Hex("The quick brown fox jumps over the lazy dog")).toBe("9e107d9d372bb6826bd81d3542a419d6");
  });

  it("matches a known Gravatar-style email hash", () => {
    expect(md5Hex("test@example.com")).toBe("55502f40dc8b7c769880b10874abc9d0");
  });

  it("handles inputs that straddle the 64-byte block/padding boundary", () => {
    expect(md5Hex("a".repeat(63))).toBe("b06521f39153d618550606be297466d5");
    expect(md5Hex("a".repeat(64))).toBe("014842d480b571495a4a0363793f7367");
    expect(md5Hex("a".repeat(65))).toBe("c743a45e0d2e6a95cb859adae0248435");
  });
});
