/**
 * App settings (architect §4.3 `features/settings`). This is a **reduced** schema: the original
 * has ~316 typed keys under `AppSettings*.cs`; porting the full Contract schema plus the
 * `GitExtensions.settings` XML importer is future work (plan card P1-29/P1-30). This subset covers
 * what the current services need, using zod so unknown/future keys can still round-trip once the
 * full importer lands.
 */
import { z } from "zod";

export const PULL_ACTIONS = ["merge", "rebase", "fetch"] as const;
export type PullAction = (typeof PULL_ACTIONS)[number];

export const THEME_NAMES = ["system", "light", "dark"] as const;
export type ThemeName = (typeof THEME_NAMES)[number];

const confirmationsSchema = z.object({
  resetHard: z.boolean().default(true),
  deleteUnmergedBranch: z.boolean().default(true),
  push: z.boolean().default(false),
  amend: z.boolean().default(true),
});

/** convention §11.4: safety-policy confirmations the UI must honour before a destructive action. */
export type Confirmations = z.infer<typeof confirmationsSchema>;

export const appSettingsSchema = z.object({
  theme: z.enum(THEME_NAMES).default("system"),
  defaultPullAction: z.enum(PULL_ACTIONS).default("merge"),
  confirmations: confirmationsSchema.default({ resetHard: true, deleteUnmergedBranch: true, push: false, amend: true }),
  signOffCommits: z.boolean().default(false),
  showAuthorAvatars: z.boolean().default(true),
  recentRepositoriesLimit: z.number().int().min(1).max(100).default(20),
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
