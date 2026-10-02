/**
 * The settings registry (architect §4.3 `features/settings`): a declarative description of every
 * page, group and control of the original's settings dialog (`FormSettings` + `SettingsDialog/Pages`).
 * The UI renders pages from this data, so the ~300 keys of the original are data, not code, and the
 * web and mobile shells reuse the same catalogue.
 *
 * Three kinds of setting exist: `app` (stored in `AppSettings`, either in a typed field via `path`
 * or in the generic `values` map by `key`), and `git` (a `git config` key, editable per scope).
 */
import type { AppSettings } from "./schema.js";

export type SettingValue = boolean | number | string;

export interface SettingChoice {
  readonly value: string;
  readonly label: string;
}

export interface SettingDef {
  /** Unique id; for `values`-backed app settings this is also the storage key. */
  readonly key: string;
  readonly label: string;
  readonly kind: "boolean" | "number" | "string" | "choice" | "path" | "multiline";
  readonly default: SettingValue;
  readonly choices?: readonly SettingChoice[];
  readonly min?: number;
  readonly max?: number;
  readonly hint?: string;
  readonly restartRequired?: boolean;
  /** Only editable while the boolean setting with this key is on. */
  readonly enabledBy?: string;
  /** Dotted path into a typed `AppSettings` field (`"diff.contextLines"`); absent = the `values` map. */
  readonly path?: string;
  /** For `git` pages: the `git config` key this control edits. */
  readonly gitKey?: string;
  /** Marks the control that selects an external tool: the page offers a Browse button for its executable. */
  readonly tool?: "mergetool" | "difftool";
}

export interface SettingsGroupDef {
  readonly title?: string;
  readonly settings: readonly SettingDef[];
}

export type SettingsPageKind = "app" | "git" | "custom" | "intro";

export interface SettingsPageDef {
  readonly id: string;
  readonly title: string;
  readonly kind: SettingsPageKind;
  readonly icon?: string;
  readonly parent?: string;
  readonly groups: readonly SettingsGroupDef[];
  readonly intro?: string;
  /** Windows-only pages (shell extension) are dropped from the tree elsewhere. */
  readonly windowsOnly?: boolean;
  /** Changes on this page save immediately (the Checklist, per the original). */
  readonly instantSave?: boolean;
  readonly restartNote?: string;
}

const bool = (key: string, label: string, def: boolean, extra: Partial<SettingDef> = {}): SettingDef => ({ key, label, kind: "boolean", default: def, ...extra });
const num = (key: string, label: string, def: number, extra: Partial<SettingDef> = {}): SettingDef => ({ key, label, kind: "number", default: def, ...extra });
const str = (key: string, label: string, def = "", extra: Partial<SettingDef> = {}): SettingDef => ({ key, label, kind: "string", default: def, ...extra });
const choice = (key: string, label: string, def: string, choices: readonly SettingChoice[], extra: Partial<SettingDef> = {}): SettingDef => ({ key, label, kind: "choice", default: def, choices, ...extra });
const gitBool = (gitKey: string, label: string): SettingDef => ({ key: `git:${gitKey}`, gitKey, label: `${label} [${gitKey}]`, kind: "boolean", default: false });
const gitStr = (gitKey: string, label: string, extra: Partial<SettingDef> = {}): SettingDef => ({ key: `git:${gitKey}`, gitKey, label, kind: "string", default: "", ...extra });

const c = (value: string, label: string): SettingChoice => ({ value, label });

export const SETTINGS_PAGES: readonly SettingsPageDef[] = [
  { id: "gitext", title: "Git Extensions", kind: "custom", icon: "GitLogo16", groups: [], instantSave: true },
  {
    id: "general",
    title: "General",
    kind: "app",
    parent: "gitext",
    groups: [
      {
        title: "Behaviour",
        settings: [
          bool("general.startWithRecent", "Open last working directory on startup", false),
          choice("git.defaultPullAction", "Default Pull button action", "merge", [c("merge", "Pull - merge"), c("rebase", "Pull - rebase"), c("fetch", "Fetch")], { path: "git.defaultPullAction" }),
        ],
      },
    ],
  },
  {
    id: "appearance",
    title: "Appearance",
    kind: "app",
    parent: "gitext",
    groups: [
      {
        title: "General",
        settings: [
          choice("appearance.dateFormat", "Date format", "relative", [c("relative", "Relative (3 minutes ago)"), c("iso", "ISO 8601"), c("locale", "Locale default")], { path: "appearance.dateFormat" }),
          num("appearance.fontSizePx", "Interface font size (px)", 13, { min: 10, max: 24, path: "appearance.fontSizePx" }),
          choice("appearance.interfaceStyle", "Interface style (macOS)", "native", [c("native", "Native (macOS look and menu bar)"), c("classic", "Classic (Windows-style layout)")], {
            restartRequired: true,
            hint: "Only affects macOS. Native uses the system menu bar, title bar and colors; Classic keeps the original Git Extensions layout.",
          }),
          choice("appearance.dockBadge", "Dock badge (macOS)", "off", [c("off", "Off"), c("changes", "Number of changed files"), c("aheadBehind", "Commits to push")]),
          choice("appearance.notifications", "Notify when a background operation finishes (macOS)", "inactive", [c("never", "Never"), c("inactive", "Only when GitExt is not the active app"), c("always", "Always")]),
        ],
      },
    ],
  },
  {
    id: "colors",
    title: "Colors",
    kind: "custom",
    parent: "appearance",
    groups: [
      {
        title: "Revision graph",
        settings: [
          bool("colors.alternateBackground", "Draw alternate background", true),
          bool("colors.nonRelativesGray", "Draw non relatives graph gray", true),
          bool("colors.nonRelativesTextGray", "Draw non relatives text gray", true),
          bool("colors.highlightAuthored", "Highlight authored revisions", true),
          bool("colors.fillRefLabels", "Fill git ref labels", true),
        ],
      },
    ],
  },
  { id: "links", title: "Revision links", kind: "custom", parent: "gitext", groups: [] },
  { id: "scripts", title: "Scripts", kind: "custom", parent: "gitext", groups: [] },
  { id: "hotkeys", title: "Hotkeys", kind: "custom", parent: "gitext", groups: [] },
  { id: "shell", title: "Shell extension", kind: "custom", parent: "gitext", groups: [], windowsOnly: true },
  {
    id: "advanced",
    title: "Advanced",
    kind: "app",
    parent: "gitext",
    groups: [
      { title: "Updates", settings: [bool("advanced.checkForUpdates", "Check for updates weekly", false), bool("advanced.checkForRc", "Check for release candidate versions", false, { enabledBy: "advanced.checkForUpdates" })] },
    ],
  },
  {
    id: "confirmations",
    title: "Confirmations",
    kind: "app",
    parent: "advanced",
    groups: [
      {
        title: "Commits",
        settings: [
          bool("confirmations.amend", "Amend last commit", true, { path: "confirmations.amend" }),
          bool("confirmations.resetHard", "Reset changes (discard uncommitted work)", true, { path: "confirmations.resetHard" }),
          bool("confirmations.cleanUntracked", "Clean untracked files", true, { path: "confirmations.cleanUntracked" }),
        ],
      },
      {
        title: "Branches",
        settings: [
          bool("confirmations.push", "Push a new branch for the remote", false, { path: "confirmations.push" }),
          bool("confirmations.deleteUnmergedBranch", "Delete unmerged branches", true, { path: "confirmations.deleteUnmergedBranch" }),
          bool("confirmations.forcePush", "Force push", true, { path: "confirmations.forcePush" }),
        ],
      },
      {
        title: "Stash",
        settings: [
          bool("confirmations.dropStash", "Drop stash", true, { path: "confirmations.dropStash" }),
        ],
      },
    ],
  },
  {
    id: "browse",
    title: "Browse repository window",
    kind: "app",
    parent: "advanced",
    groups: [
      {
        title: "General",
        settings: [
          str("browse.terminalApp", "Terminal application (macOS)", "Terminal", { hint: "Name of the app used by Open in Terminal, e.g. Terminal, iTerm, Warp, Ghostty." }),
        ],
      },
    ],
  },
  { id: "git", title: "Git", kind: "intro", icon: "GitLogo16", intro: "Select one of the subnodes to view or edit the Git settings", groups: [] },
  {
    id: "gitconfig",
    title: "Config",
    kind: "git",
    parent: "git",
    groups: [
      {
        settings: [
          gitStr("user.name", "User name"),
          gitStr("user.email", "User email"),
          gitStr("credential.helper", "Credential helper"),
          gitStr("core.editor", "Editor", { kind: "path", hint: "Used by git when it asks for text (commit messages, interactive rebase) outside this app; the app's own operations never open it." }),
          gitStr("merge.tool", "Mergetool", { tool: "mergetool" }),
          gitStr("mergetool.path", "Path to mergetool", { kind: "path" }),
          gitStr("mergetool.cmd", "Mergetool command"),
          gitStr("diff.tool", "Difftool", { tool: "difftool" }),
          gitStr("difftool.path", "Path to difftool", { kind: "path" }),
          gitStr("difftool.cmd", "Difftool command"),
          gitStr("commit.template", "Path to commit template", { kind: "path" }),
          { key: "git:core.autocrlf", gitKey: "core.autocrlf", label: "Line endings", kind: "choice", default: "", choices: [c("true", 'Checkout Windows-style, commit Unix-style ("core.autocrlf" is set to "true")'), c("input", 'Checkout as-is, commit Unix-style ("core.autocrlf" is set to "input")'), c("false", 'Checkout as-is, commit as-is ("core.autocrlf" is set to "false")'), c("", "Not set")] },
          gitStr("i18n.filesEncoding", "Files content encoding"),
        ],
      },
    ],
  },
  {
    id: "gitadvanced",
    title: "Advanced",
    kind: "git",
    parent: "git",
    groups: [
      {
        settings: [
          gitBool("pull.rebase", "Rebase local branch when pulling (instead of merge)"),
          gitBool("fetch.prune", "Prune remote branches during fetch"),
          gitBool("merge.autostash", "Automatically stash before doing a merge"),
          gitBool("rebase.autostash", "Automatically stash before doing a rebase"),
          gitBool("rebase.autosquash", "Automatically squash commits when doing an interactive rebase"),
          gitBool("rebase.updaterefs", "Rebase also dependent branches"),
          gitBool("rerere.enabled", "Reuse recorded resolution of conflicted merges"),
          gitBool("rerere.autoupdate", "Automatically apply recorded resolution of conflicted merges"),
        ],
      },
    ],
  },
];

/** All registry settings, flattened. */
export function getAllSettingDefs(): readonly SettingDef[] {
  return SETTINGS_PAGES.flatMap((page) => page.groups.flatMap((group) => group.settings));
}

/** Reads a setting's current value from `settings`, falling back to its registry default. */
export function readSetting(settings: AppSettings, def: SettingDef): SettingValue {
  if (def.path !== undefined) {
    const typed = readPath(settings, def.path);
    if (typed !== undefined) {
      return typed;
    }
    return def.default;
  }
  return settings.values[def.key] ?? def.default;
}

/**
 * The `Partial<AppSettings>` that stores `value` for `def`: a typed field rewrites its whole
 * top-level section (the service merges shallowly), everything else lands in the `values` map.
 */
export function buildSettingPatch(settings: AppSettings, def: SettingDef, value: SettingValue): Partial<AppSettings> {
  if (def.path === undefined) {
    return { values: { ...settings.values, [def.key]: value } };
  }
  const [section, field] = def.path.split(".");
  if (field === undefined || section === undefined) {
    return { [section ?? def.path]: value } as Partial<AppSettings>;
  }
  const current = (settings as unknown as Record<string, Record<string, unknown>>)[section] ?? {};
  return { [section]: { ...current, [field]: value } } as unknown as Partial<AppSettings>;
}

function readPath(settings: AppSettings, path: string): SettingValue | undefined {
  let cursor: unknown = settings;
  for (const part of path.split(".")) {
    if (typeof cursor !== "object" || cursor === null) {
      return undefined;
    }
    cursor = (cursor as Record<string, unknown>)[part];
  }
  if (typeof cursor === "boolean" || typeof cursor === "number" || typeof cursor === "string") {
    return cursor;
  }
  return undefined;
}

export type InterfaceStyle = "native" | "classic";

/** The user's interface-style choice (macOS only ever looks at it). */
export function interfaceStyleOf(settings: AppSettings): InterfaceStyle {
  return settings.values["appearance.interfaceStyle"] === "classic" ? "classic" : "native";
}

export type DockBadgeMode = "off" | "changes" | "aheadBehind";
export type NotificationMode = "never" | "inactive" | "always";

export function dockBadgeModeOf(settings: AppSettings): DockBadgeMode {
  const value = settings.values["appearance.dockBadge"];
  return value === "changes" || value === "aheadBehind" ? value : "off";
}

export function notificationModeOf(settings: AppSettings): NotificationMode {
  const value = settings.values["appearance.notifications"];
  return value === "never" || value === "always" ? value : "inactive";
}

export function terminalAppOf(settings: AppSettings): string {
  const value = settings.values["browse.terminalApp"];
  return typeof value === "string" && value.trim().length > 0 ? value.trim() : "Terminal";
}

/** Which parts of the revision grid dim commits that are not ancestors of the checked-out one. */
export interface NonRelativeDimming {
  readonly graph: boolean;
  readonly text: boolean;
}

export function nonRelativeDimmingOf(settings: AppSettings | undefined): NonRelativeDimming {
  // Absent (never saved, or not loaded yet) means the registry default, so an untouched install dims both
  const values = settings?.values ?? {};
  return {
    graph: values["colors.nonRelativesGray"] !== false,
    text: values["colors.nonRelativesTextGray"] !== false,
  };
}
