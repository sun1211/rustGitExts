import { describe, expect, it } from "vitest";
import { createTranslator, mergeCatalogs, resolveLocale } from "../src/index.js";

describe("mergeCatalogs", () => {
  it("merges catalogs left to right, later keys winning", () => {
    const merged = mergeCatalogs({ a: "1", b: "2" }, { b: "3", c: "4" });
    expect(merged).toEqual({ a: "1", b: "3", c: "4" });
  });
});

describe("resolveLocale", () => {
  it("picks an exact match from the preferred list", () => {
    expect(resolveLocale(["fr", "en"], ["en", "fr"])).toBe("fr");
  });

  it("falls back to the bare language subtag (en-GB -> en)", () => {
    expect(resolveLocale(["en-GB"], ["en"])).toBe("en");
  });

  it("falls back to the default locale when nothing matches", () => {
    expect(resolveLocale(["de"], ["en", "fr"])).toBe("en");
  });
});

describe("createTranslator", () => {
  it("looks up keys in the primary catalog", () => {
    const t = createTranslator({ "common.ok": "OK" });
    expect(t("common.ok")).toBe("OK");
  });

  it("falls back to the fallback catalog, then to the raw key", () => {
    const t = createTranslator({}, { "common.ok": "OK" });
    expect(t("common.ok")).toBe("OK");
    expect(t("common.missing")).toBe("common.missing");
  });

  it("interpolates {{param}} placeholders", () => {
    const t = createTranslator({ greeting: "Hello, {{name}}!" });
    expect(t("greeting", { name: "Ada" })).toBe("Hello, Ada!");
  });
});
