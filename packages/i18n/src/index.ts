/**
 * `@gitext/i18n`: pure translation helpers over catalog data (architect §4.3, README). Apps load
 * catalog JSON themselves (`@gitext/i18n/catalogs/<lang>/<feature>.json`) and own i18next/whatever
 * runtime; this package only has locale-resolution and lookup logic with no I/O.
 *
 * **Reduced scope**: the original ships ~30 languages converted from `.xlf`. Only `en` exists so
 * far (`catalogs/en/common.json`) — the same "reduced now, full port later" approach as
 * `@gitext/tokens` and `features/settings/schema.ts`.
 */

/** One catalog: translation key → translated string. Feature catalogs are merged with `mergeCatalogs`. */
export type Catalog = Readonly<Record<string, string>>;

export const DEFAULT_LOCALE = "en";

/** Combines several feature catalogs (e.g. `common.json` + `browse.json`) into one lookup table; later catalogs win on key collisions. */
export function mergeCatalogs(...catalogs: readonly Catalog[]): Catalog {
  return Object.assign({}, ...catalogs) as Catalog;
}

/**
 * Picks the best available locale for `preferred` (e.g. `navigator.languages`, most-preferred
 * first), matching a bare language subtag when an exact `available` entry isn't present (`en-GB`
 * falls back to `en`). Returns `fallback` (default `DEFAULT_LOCALE`) when nothing matches.
 */
export function resolveLocale(preferred: readonly string[], available: readonly string[], fallback = DEFAULT_LOCALE): string {
  const availableSet = new Set(available.map((locale) => locale.toLowerCase()));
  for (const candidate of preferred) {
    const lower = candidate.toLowerCase();
    if (availableSet.has(lower)) {
      return available[available.findIndex((locale) => locale.toLowerCase() === lower)] ?? fallback;
    }
    const bareLanguage = lower.split("-")[0];
    if (bareLanguage !== undefined && availableSet.has(bareLanguage)) {
      return available[available.findIndex((locale) => locale.toLowerCase() === bareLanguage)] ?? fallback;
    }
  }
  return fallback;
}

export type Translator = (key: string, params?: Readonly<Record<string, string | number>>) => string;

/**
 * Builds a `t(key, params?)` function over `catalog`, falling back to `fallbackCatalog` (typically
 * the `en` catalog) for a missing key, and finally to the raw key itself so a missing translation
 * never crashes the UI — just shows the untranslated key, which is easy to spot and file a bug on.
 * `{{name}}`-style placeholders in the translated string are replaced from `params`.
 */
export function createTranslator(catalog: Catalog, fallbackCatalog: Catalog = {}): Translator {
  return (key: string, params?: Readonly<Record<string, string | number>>): string => {
    const template = catalog[key] ?? fallbackCatalog[key] ?? key;
    return interpolate(template, params);
  };
}

function interpolate(template: string, params: Readonly<Record<string, string | number>> | undefined): string {
  if (params === undefined) {
    return template;
  }
  return template.replace(/\{\{(\w+)\}\}/g, (match, name: string) => {
    const value = params[name];
    return value === undefined ? match : String(value);
  });
}
