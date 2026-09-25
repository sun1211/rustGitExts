/**
 * App settings (architect §4.3 `features/settings`). This is a **reduced** schema: the original
 * has ~316 typed keys under `AppSettings*.cs`; porting the full Contract schema plus the
 * `GitExtensions.settings` XML importer is future work (plan card P1-29/P1-30). This subset covers
 * what the current services and the desktop settings UI need, using zod so unknown/future keys can
 * still round-trip once the full importer lands.
 */
import { z } from "zod";

export const PULL_ACTIONS = ["merge", "rebase", "fetch"] as const;
export type PullAction = (typeof PULL_ACTIONS)[number];

/**
 * The original's themes: `light` is its invariant theme, `light+` and `dark+` its variants with
 * slightly different panels, `dark` its dark theme; `system` follows the OS.
 */
export const THEME_NAMES = ["system", "light", "light+", "dark", "dark+"] as const;
export type ThemeName = (typeof THEME_NAMES)[number];

/** Whether a theme is a light or dark one (what the OS-level appearance is set to); `system` stays `system`. */
export function themeAppearanceOf(theme: ThemeName): "system" | "light" | "dark" {
  if (theme === "system") {
    return "system";
  }
  if (theme.startsWith("dark")) {
    return "dark";
  }
  return "light";
}

export const WHITESPACE_MODES = ["show", "ignore-eol", "ignore-all"] as const;
export type WhitespaceMode = (typeof WHITESPACE_MODES)[number];

export const DATE_FORMATS = ["relative", "iso", "locale"] as const;
export type DateFormat = (typeof DATE_FORMATS)[number];

/** BCP-47 tags for the catalogs `@gitext/i18n` ships; more get added as translations land. */
export const LOCALES = ["en"] as const;
export type Locale = (typeof LOCALES)[number];

const confirmationsSchema = z.object({
  resetHard: z.boolean().default(true),
  deleteUnmergedBranch: z.boolean().default(true),
  push: z.boolean().default(false),
  amend: z.boolean().default(true),
  forcePush: z.boolean().default(true),
  cleanUntracked: z.boolean().default(true),
  dropStash: z.boolean().default(true),
});

/** convention §11.4: safety-policy confirmations the UI must honour before a destructive action. */
export type Confirmations = z.infer<typeof confirmationsSchema>;

const appearanceSchema = z.object({
  theme: z.enum(THEME_NAMES).default("system"),
  locale: z.enum(LOCALES).default("en"),
  showAuthorAvatars: z.boolean().default(true),
  dateFormat: z.enum(DATE_FORMATS).default("relative"),
  fontSizePx: z.number().int().min(10).max(24).default(13),
});
export type AppearanceSettings = z.infer<typeof appearanceSchema>;

const diffSchema = z.object({
  contextLines: z.number().int().min(0).max(50).default(3),
  whitespaceMode: z.enum(WHITESPACE_MODES).default("show"),
  wordWrap: z.boolean().default(false),
});
export type DiffSettings = z.infer<typeof diffSchema>;

const gitBehaviorSchema = z.object({
  defaultPullAction: z.enum(PULL_ACTIONS).default("merge"),
  signOffCommits: z.boolean().default(false),
  pruneOnFetch: z.boolean().default(false),
  autoFetchIntervalMinutes: z.number().int().min(0).max(1440).default(0),
});
export type GitBehaviorSettings = z.infer<typeof gitBehaviorSchema>;

export const appSettingsSchema = z.object({
  appearance: appearanceSchema.default({}),
  diff: diffSchema.default({}),
  git: gitBehaviorSchema.default({}),
  confirmations: confirmationsSchema.default({}),
  recentRepositoriesLimit: z.number().int().min(1).max(100).default(20),
  /**
   * Every setting the registry (`registry.ts`) describes that has no dedicated typed field above,
   * keyed by its registry key. Keeps the ~300-key surface of the original as data rather than as
   * hundreds of schema fields; unknown keys round-trip untouched.
   */
  values: z.record(z.string(), z.union([z.boolean(), z.number(), z.string()])).default({}),
  /** Telemetry is opt-in and off by default (architect §11, convention §13). */
  telemetryEnabled: z.boolean().default(false),
});

export type AppSettings = z.infer<typeof appSettingsSchema>;

export function getDefaultAppSettings(): AppSettings {
  return appSettingsSchema.parse({});
}

/** Parses a stored JSON blob, falling back to defaults for anything missing or invalid. */
export function decodeAppSettings(json: string | undefined): AppSettings {
  if (json === undefined) {
    return getDefaultAppSettings();
  }
  const parsed = appSettingsSchema.safeParse(JSON.parse(json));
  return parsed.success ? parsed.data : getDefaultAppSettings();
}

export function encodeAppSettings(settings: AppSettings): string {
  return JSON.stringify(settings);
}
