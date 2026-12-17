/**
 * Exports `$SRC` settings results to `fixtures/settings/cases.json` (P2-03).
 * Run from `packages/core`:  pnpm exec vite-node ../../fixtures/settings/export.ts
 * `pages`: the whole registry; `decodes`: stored texts -> what decodeAppSettings + encodeAppSettings gave (or "throws");
 * `reads`: readSetting of every def for several settings; `patches`: buildSettingPatch for every def and a value;
 * `getters`: the macOS/dimming accessors for several settings.
 */
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { SETTINGS_PAGES, buildSettingPatch, dockBadgeModeOf, getAllSettingDefs, interfaceStyleOf, nonRelativeDimmingOf, notificationModeOf, readSetting, terminalAppOf } from "../../packages/core/src/features/settings/registry.js";
import { decodeAppSettings, encodeAppSettings, getDefaultAppSettings, themeAppearanceOf, THEME_NAMES } from "../../packages/core/src/features/settings/schema.js";

const here = dirname(fileURLToPath(import.meta.url));

const TEXTS: (string | undefined)[] = [
  undefined,
  "{}",
  '{"appearance":{"theme":"dark","fontSizePx":14},"diff":{"contextLines":10,"whitespaceMode":"ignore-eol","wordWrap":true}}',
  '{"git":{"defaultPullAction":"rebase","signOffCommits":true,"pruneOnFetch":true,"autoFetchIntervalMinutes":1440}}',
  '{"confirmations":{"resetHard":false,"push":true,"dropStash":false}}',
  '{"recentRepositoriesLimit":100,"telemetryEnabled":true}',
  '{"values":{"a":true,"b":2,"c":"text","d":2.5,"e":-1}}',
  '{"appearance":{"theme":"light+","locale":"en","dateFormat":"iso"}}',
  '{"appearance":{"fontSizePx":14.0},"values":{"n":2.0}}',
  '{"appearance":{"fontSizePx":9}}',
  '{"appearance":{"fontSizePx":25}}',
  '{"appearance":{"fontSizePx":13.5}}',
  '{"appearance":{"theme":"not-a-theme"}}',
  '{"appearance":{"theme":null}}',
  '{"appearance":5}',
  '{"appearance":null}',
  '{"diff":{"contextLines":-1}}',
  '{"diff":{"contextLines":51}}',
  '{"git":{"autoFetchIntervalMinutes":1441}}',
  '{"recentRepositoriesLimit":0}',
  '{"recentRepositoriesLimit":101}',
  '{"values":{"a":null}}',
  '{"values":{"a":[1]}}',
  '{"values":{"a":{"b":1}}}',
  '{"values":[]}',
  '{"telemetryEnabled":"yes"}',
  "[]",
  "null",
  "5",
  '"text"',
  "true",
  "",
  "{not json",
  '{"a":1,}',
  "\ufeff{}",
  '{"appearance":{"theme":"dark"},"appearance2":{"x":1}}',
  '{"appearance":{"theme":"system"},"theme":"dark"}',
  '{"values":{"appearance.interfaceStyle":"classic","appearance.dockBadge":"aheadBehind","appearance.notifications":"always","browse.terminalApp":"  Warp  ","colors.nonRelativesGray":false,"colors.nonRelativesTextGray":false}}',
  '{"values":{"appearance.interfaceStyle":"weird","appearance.dockBadge":5,"appearance.notifications":true,"browse.terminalApp":"   ","colors.nonRelativesGray":0}}',
  // Not included on purpose: a `__proto__` key. zod drops it (a JS prototype-pollution guard); in Rust it is an ordinary key and is kept.
  '{"values":{"constructor":"x","toString":1}}',
  '{"appearance":{"theme":"dark","theme":"light"}}',
];

const decodes = TEXTS.map((text) => {
  try {
    const settings = decodeAppSettings(text);
    return { text: text ?? null, encoded: encodeAppSettings(settings) };
  } catch {
    return { text: text ?? null, encoded: "throws" };
  }
});

// Settings objects to read from: every decodable text above (the parsed JSON, so values come from real decoding)
const variants = decodes.filter((d) => d.encoded !== "throws").map((d) => d.encoded);
const defs = getAllSettingDefs();
const NEW_VALUES = [true, false, 0, 9, 24.5, "x", ""];
const reads = variants.map((encoded) => {
  const settings = decodeAppSettings(encoded);
  return {
    settings: encoded,
    reads: defs.map((def) => readSetting(settings, def)),
    patches: defs.map((def, index) => buildSettingPatch(settings, def, NEW_VALUES[index % NEW_VALUES.length] as boolean | number | string)),
    getters: {
      interfaceStyle: interfaceStyleOf(settings),
      dockBadge: dockBadgeModeOf(settings),
      notifications: notificationModeOf(settings),
      terminalApp: terminalAppOf(settings),
      dimming: nonRelativeDimmingOf(settings),
    },
  };
});

const out = {
  pages: JSON.parse(JSON.stringify(SETTINGS_PAGES)) as unknown,
  defaults: encodeAppSettings(getDefaultAppSettings()),
  themeAppearance: THEME_NAMES.map((name) => [name, themeAppearanceOf(name)]),
  dimmingUndefined: nonRelativeDimmingOf(undefined),
  newValues: NEW_VALUES,
  decodes,
  reads,
};
writeFileSync(join(here, "cases.json"), JSON.stringify(out));
console.log(`pages=${SETTINGS_PAGES.length} defs=${defs.length} decodes=${decodes.length} throws=${decodes.filter((d) => d.encoded === "throws").length} reads=${reads.length}`);
