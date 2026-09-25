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
        title: "Performance",
        settings: [
          bool("general.showStatusInToolbar", "Show number of changed files on commit button", true),
          bool("general.showStatusForArtificial", "Show number of changed files for artificial commits", true),
          bool("general.showSubmoduleStatus", "Show submodule status in browse menu", false, { enabledBy: "general.showStatusInToolbar" }),
          bool("general.showStashCount", "Show stash count on status bar in browse window", false),
          bool("general.showAheadBehind", "Show ahead and behind information on status bar in browse window", true),
          bool("general.checkUncommittedInCheckout", "Check for uncommitted changes in checkout branch dialog", true),
          bool("general.limitCommits", "Limit number of commits to be loaded", true),
          num("general.maxCommits", "Maximum number of commits", 100000, { min: 1, enabledBy: "general.limitCommits" }),
        ],
      },
      {
        title: "Behaviour",
        settings: [
          bool("general.closeProcessDialog", "Close Process dialog when process succeeds", false),
          bool("general.showGitCommandLine", "Show console window when executing git process", false),
          bool("general.useHistogramDiff", "Use histogram diff algorithm", false),
          bool("general.stashUntrackedInAutostash", "Include untracked files in autostash", false),
          bool("general.followRenames", "Follow renames in file history", true),
          bool("general.followRenamesExact", "Follow exact renames and copies only", false, { enabledBy: "general.followRenames" }),
          bool("general.startWithRecent", "Open last working directory on startup", false),
          choice("general.updateSubmodules", "Update submodules on checkout", "ask", [c("ask", "Ask"), c("always", "Always"), c("never", "Never")]),
          str("general.cloneDestination", "Default clone destination", "", { kind: "path" }),
          choice("git.defaultPullAction", "Default Pull button action", "merge", [c("merge", "Pull - merge"), c("rebase", "Pull - rebase"), c("fetch", "Fetch")], { path: "git.defaultPullAction" }),
          num("general.quickSearchTimeout", "Revision grid quick search timeout [ms]", 4000, { min: 0 }),
        ],
      },
      {
        title: "Telemetry",
        settings: [bool("telemetryEnabled", "Yes, I allow telemetry!", false, { path: "telemetryEnabled", hint: "Off by default; nothing about your repositories is ever sent." })],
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
          bool("appearance.showRepoBranch", "Show current branch names in the dashboard and the recent repositories dropdown menu", true),
          bool("appearance.autoScale", "Auto scale user interface when high DPI is used", true),
          choice("appearance.truncatePath", "Truncate long filenames", "compact", [c("none", "None"), c("compact", "Compact"), c("trimStart", "TrimStart"), c("fileNameOnly", "FileNameOnly")]),
          num("appearance.fontSizePx", "Interface font size (px)", 13, { min: 10, max: 24, path: "appearance.fontSizePx" }),
          choice("appearance.interfaceStyle", "Interface style (macOS)", "native", [c("native", "Native (macOS look and menu bar)"), c("classic", "Classic (Windows-style layout)")], {
            restartRequired: true,
            hint: "Only affects macOS. Native uses the system menu bar, title bar and colors; Classic keeps the original Git Extensions layout.",
          }),
          choice("appearance.dockBadge", "Dock badge (macOS)", "off", [c("off", "Off"), c("changes", "Number of changed files"), c("aheadBehind", "Commits to push")]),
          choice("appearance.notifications", "Notify when a background operation finishes (macOS)", "inactive", [c("never", "Never"), c("inactive", "Only when GitExt is not the active app"), c("always", "Always")]),
        ],
      },
      {
        title: "Author images",
        settings: [
          bool("appearance.showAuthorAvatars", "Show author's avatar column in the commit graph", true, { path: "appearance.showAuthorAvatars" }),
          bool("appearance.avatarInCommitInfo", "Show author's avatar in the commit info view", true),
          num("appearance.avatarCacheDays", "Cache images (days)", 30, { min: 0 }),
          choice("appearance.avatarProvider", "Avatar provider", "initials", [c("initials", "Generated initials (no network)"), c("gravatar", "Gravatar"), c("custom", "Custom")]),
          choice("appearance.noImageService", "Fallback generated avatar style", "identicon", [c("identicon", "Identicon"), c("monsterid", "MonsterID"), c("wavatar", "Wavatar"), c("retro", "Retro"), c("robohash", "Robohash")]),
          str("appearance.customAvatarTemplate", "Custom avatar template", "", { enabledBy: "" }),
        ],
      },
      {
        title: "Language",
        settings: [
          choice("appearance.locale", "Language", "en", [c("en", "English")], { path: "appearance.locale", restartRequired: true }),
          str("appearance.dictionary", "Dictionary for spelling checker", "en_US"),
        ],
      },
    ],
  },
  {
    id: "sorting",
    title: "Sorting",
    kind: "app",
    parent: "appearance",
    groups: [
      {
        title: "Sorting",
        settings: [
          choice("sorting.revisions", "Sort revisions by", "topo", [c("topo", "Topological (default)"), c("date", "Commit date"), c("authorDate", "Author date")], { hint: "Sorting by date is faster but may render the graph less clearly." }),
          choice("sorting.branchesBy", "Sort branches by", "name", [c("name", "Name"), c("date", "Last commit date")]),
          choice("sorting.branchesOrder", "Branches order", "asc", [c("asc", "Ascending"), c("desc", "Descending")]),
          str("sorting.prioBranchNames", "Prioritized branch names (regex)", "master|main|develop"),
          str("sorting.prioRemoteNames", "Prioritized remote names (regex)", "origin|upstream"),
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
          bool("colors.multicolorBranches", "Multicolor branches", true),
          bool("colors.alternateBackground", "Draw alternate background", true),
          bool("colors.nonRelativesGray", "Draw non relatives graph gray", true),
          bool("colors.nonRelativesTextGray", "Draw non relatives text gray", true),
          bool("colors.highlightAuthored", "Highlight authored revisions", true),
          bool("colors.fillRefLabels", "Fill git ref labels", true),
        ],
      },
    ],
  },
  {
    id: "fonts",
    title: "Fonts",
    kind: "app",
    parent: "appearance",
    restartNote: "restart required",
    groups: [
      {
        title: "Fonts (restart required)",
        settings: [
          str("fonts.application", "Application font", "Segoe UI"),
          str("fonts.code", "Code font", "Consolas"),
          str("fonts.commit", "Commit font", "Segoe UI"),
          str("fonts.monospace", "Monospace font", "Consolas"),
          bool("fonts.eolGlyph", 'Show end-of-line markers as glyph instead of "\\r\\n" etc.', false),
        ],
      },
    ],
  },
  {
    id: "console",
    title: "Console style",
    kind: "app",
    parent: "appearance",
    groups: [
      {
        title: "Console settings (restart required)",
        settings: [
          choice("console.emulator", "Console emulator", "plain", [c("plain", "Plain text")]),
          choice("console.style", "Console style", "default", [c("default", "Default")]),
          str("console.font", "Console font", "Consolas"),
        ],
      },
    ],
  },
  { id: "links", title: "Revision links", kind: "custom", parent: "gitext", groups: [] },
  {
    id: "buildserver",
    title: "Build server integration",
    kind: "app",
    parent: "gitext",
    groups: [
      {
        settings: [
          bool("buildServer.enabled", "Enable build server integration", false),
          bool("buildServer.showResultPage", "Show build result page", false, { enabledBy: "buildServer.enabled" }),
          choice("buildServer.type", "Build server type", "none", [c("none", "None"), c("github", "GitHub Actions"), c("appveyor", "AppVeyor"), c("azure", "Azure DevOps"), c("jenkins", "Jenkins"), c("teamcity", "TeamCity"), c("gitlab", "GitLab CI")], { enabledBy: "buildServer.enabled" }),
          str("buildServer.url", "Server URL", "", { enabledBy: "buildServer.enabled" }),
          str("buildServer.projectId", "Project / repository id", "", { enabledBy: "buildServer.enabled" }),
        ],
      },
    ],
  },
  { id: "scripts", title: "Scripts", kind: "custom", parent: "gitext", groups: [] },
  { id: "hotkeys", title: "Hotkeys", kind: "custom", parent: "gitext", groups: [] },
  { id: "shell", title: "Shell extension", kind: "custom", parent: "gitext", groups: [], windowsOnly: true },
  {
    id: "advanced",
    title: "Advanced",
    kind: "app",
    parent: "gitext",
    groups: [
      {
        title: "Checkout",
        settings: [bool("advanced.alwaysShowCheckoutDialog", "Always show checkout dialog", false), choice("advanced.checkoutLocalChanges", "Default checkout branch action", "dont-change", [c("dont-change", "Don't change"), c("merge", "Merge"), c("stash", "Stash"), c("reset", "Reset")])],
      },
      {
        title: "General",
        settings: [
          bool("advanced.hideHelpImages", "Don't show help images", false),
          bool("advanced.alwaysShowAdvancedOptions", "Always show advanced options", false),
          bool("advanced.consoleEmulator", "Use Console Emulator for console output in command dialogs", false),
          bool("advanced.autoNormaliseBranch", "Auto normalise branch name", true),
          choice("advanced.normaliseSymbol", "Symbol to use", "_", [c("_", "_"), c("-", "-"), c("", "(none)")], { enabledBy: "advanced.autoNormaliseBranch" }),
        ],
      },
      { title: "Commit", settings: [bool("advanced.commitAndPushForcedWhenAmend", "Commit and push (forced) when amend", false)] },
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
          bool("confirm.undoLastCommit", "Undo last commit", true),
          bool("confirm.commitWhenNoBranch", "Commit when no branch is currently checked out (headless state)", true),
          bool("confirm.rebaseOnSelected", "Rebase on top of selected commit", true),
          bool("confirmations.resetHard", "Reset changes (discard uncommitted work)", true, { path: "confirmations.resetHard" }),
          bool("confirmations.cleanUntracked", "Clean untracked files", true, { path: "confirmations.cleanUntracked" }),
        ],
      },
      {
        title: "Branches",
        settings: [
          bool("confirm.fetchAndPrune", "Fetch and prune branches", true),
          bool("confirmations.push", "Push a new branch for the remote", false, { path: "confirmations.push" }),
          bool("confirm.addTrackingRef", "Add a tracking reference for newly pushed branch", true),
          bool("confirmations.deleteUnmergedBranch", "Delete unmerged branches", true, { path: "confirmations.deleteUnmergedBranch" }),
          bool("confirm.branchCheckoutFromPanel", "Checkout branch using left panel", false),
          bool("confirmations.forcePush", "Force push", true, { path: "confirmations.forcePush" }),
        ],
      },
      {
        title: "Stash",
        settings: [
          bool("confirm.applyStashAfterCheckout", "Apply stashed changes after successful checkout (else stash will be popped automatically)", false),
          bool("confirm.applyStashAfterPull", "Apply stashed changes after successful pull (else stash will be popped automatically)", false),
          bool("confirmations.dropStash", "Drop stash", true, { path: "confirmations.dropStash" }),
        ],
      },
      {
        title: "Rebase / conflict resolution",
        settings: [
          bool("confirm.resolveConflicts", "Resolve conflicts", true),
          bool("confirm.commitAfterResolved", "Commit changes after conflicts have been resolved", true),
          bool("confirm.secondAbort", "Confirm for the second time to abort a merge", true),
        ],
      },
      { title: "Submodules", settings: [bool("confirm.updateSubmodulesOnCheckout", "Update submodules on checkout", false)] },
      { title: "Worktrees", settings: [bool("confirm.switchWorktree", "Switch worktree", true)] },
    ],
  },
  {
    id: "detailed",
    title: "Detailed",
    kind: "app",
    parent: "advanced",
    groups: [
      {
        title: "Revision graph",
        settings: [
          bool("detailed.mergeGraphLanes", "Merge graph lanes having common parent", true),
          bool("detailed.renderDiagonals", "Render graph with diagonals", true),
          bool("detailed.straightenDiagonals", "Straighten graph diagonals", true),
        ],
      },
      { title: "Push window", settings: [bool("detailed.remotesFromServer", "Get remote branches directly from the remote", false)] },
      { title: "Merge window", settings: [bool("detailed.addMergeLogMessages", "Add log messages", false), num("detailed.mergeLogCount", "Number of log messages", 20, { min: 1, enabledBy: "detailed.addMergeLogMessages" })] },
    ],
  },
  {
    id: "browse",
    title: "Browse repository window",
    kind: "app",
    parent: "detailed",
    groups: [
      {
        title: "General",
        settings: [
          choice("browse.defaultShell", "Default shell", "default", [c("default", "System default")]),
          str("browse.terminalApp", "Terminal application (macOS)", "Terminal", { hint: "Name of the app used by Open in Terminal, e.g. Terminal, iTerm, Warp, Ghostty." }),
          bool("browse.fileHistoryInMain", "Show file history in the main window", false),
          bool("browse.blameInDiffViewer", "Show blame in diff viewer", false),
          bool("browse.showGitGrep", "Show 'Find in commit files using git-grep'", false),
          bool("browse.revisionTooltip", "Show revision tooltips (restart required)", true, { restartRequired: true }),
        ],
      },
      {
        title: "Tabs (restart required)",
        settings: [
          bool("browse.showConsoleTab", "Show the Console tab", false),
          bool("browse.showGpgInformation", "Show GPG information", false),
          bool("browse.outputHistoryAsTab", "Show output history as tab (otherwise as panel)", false),
          num("browse.outputHistoryDepth", "Output history depth (0 to disable):", 20, { min: 0, max: 500 }),
        ],
      },
    ],
  },
  {
    id: "commitdialog",
    title: "Commit dialog",
    kind: "app",
    parent: "detailed",
    groups: [
      {
        title: "Behaviour",
        settings: [
          bool("commit.autocomplete", "Provide auto-completion in commit dialog", true),
          bool("commit.showErrorsWhenStaging", "Show errors when staging files", true),
          bool("commit.ensureSecondLineEmpty", "Ensure the second line of commit message is empty", false),
          bool("commit.writeInWindow", "Write commit message in the commit window", true),
          num("commit.previousMessages", "Number of previous messages in commit dialog", 30, { min: 0, max: 200 }),
          bool("commit.rememberAmend", "Remember 'Amend commit' checkbox on commit form close", false),
          bool("git.signOffCommits", "Sign-off commits by default", false, { path: "git.signOffCommits" }),
        ],
      },
      {
        title: "Show additional buttons in commit button area",
        settings: [
          bool("commit.showCommitAndPush", "Commit && Push", true),
          bool("commit.showResetUnstaged", "Reset Unstaged Changes", false),
          bool("commit.showResetAll", "Reset All Changes", false),
        ],
      },
    ],
  },
  {
    id: "diffviewer",
    title: "Diff viewer",
    kind: "app",
    parent: "detailed",
    groups: [
      {
        title: "General",
        settings: [
          num("diff.contextLines", "Number of context lines", 3, { min: 0, max: 50, path: "diff.contextLines" }),
          choice("diff.whitespaceMode", "Whitespace handling", "show", [c("show", "Show whitespace changes"), c("ignore-eol", "Ignore whitespace at end of line"), c("ignore-all", "Ignore all whitespace")], { path: "diff.whitespaceMode" }),
          bool("diff.wordWrap", "Wrap long lines", false, { path: "diff.wordWrap" }),
          bool("diffviewer.rememberIgnoreWhitespace", "Remember the 'Ignore whitespaces' preference", true),
          bool("diffviewer.rememberNonPrinting", "Remember the 'Show nonprinting characters' preference", true),
          bool("diffviewer.rememberEntireFile", "Remember the 'Show entire file' preference", true),
          bool("diffviewer.rememberAppearance", "Remember the 'Diff appearance' preference", true),
          bool("diffviewer.rememberContextLines", "Remember the 'Number of context lines' preference", true),
          bool("diffviewer.rememberSyntaxHighlighting", "Remember the 'Show syntax highlighting' preference", true),
          bool("diffviewer.omitUninteresting", "Omit uninteresting changes from combined diff", true),
          bool("diffviewer.continuousScroll", "Enable automatic continuous scroll (without ALT button)", false),
          bool("diffviewer.submoduleInSeparateWindow", "Open Submodule Diff in separate window", false),
          bool("diffviewer.diffAllParents", "Show file differences for all parents in browse dialog", false),
          bool("diffviewer.allDifftools", "Show all available difftools", false),
          num("diffviewer.verticalRuler", "Vertical ruler position [chars]", 0, { min: 0, max: 400 }),
        ],
      },
      { title: "Diff coloring", settings: [bool("diffviewer.gitColoring", "Git coloring", false), bool("diffviewer.reverseBackground", "Reverse background color", false, { enabledBy: "diffviewer.gitColoring" })] },
    ],
  },
  {
    id: "blame",
    title: "Blame viewer",
    kind: "app",
    parent: "detailed",
    groups: [
      {
        title: "Blame settings",
        settings: [
          bool("blame.ignoreWhitespace", "Ignore whitespace", false),
          bool("blame.detectMoveInFile", "Detect moved or copied lines within blamed file", false),
          bool("blame.detectMoveInAllFiles", "Detect moved or copied lines from all files in same commit", false),
        ],
      },
      {
        title: "Display result settings",
        settings: [
          bool("blame.authorFirst", "Display author first", false),
          bool("blame.showAuthor", "Show author", true),
          bool("blame.showDate", "Show author date", true),
          bool("blame.showTime", "Show author time", false),
          bool("blame.showLineNumbers", "Show line numbers", true),
          bool("blame.showOriginalPath", "Show original file path", false),
          bool("blame.showAvatar", "Show author avatar", false),
        ],
      },
    ],
  },
  {
    id: "ssh",
    title: "SSH",
    kind: "app",
    parent: "gitext",
    groups: [
      {
        title: "Specify which ssh client to use",
        settings: [
          choice("ssh.client", "SSH client", "openssh", [c("openssh", "OpenSSH"), c("putty", "PuTTY"), c("other", "Other ssh client")]),
          str("ssh.otherPath", "Other ssh client", "", { kind: "path" }),
        ],
      },
      {
        title: "Configure PuTTY",
        settings: [
          str("ssh.plink", "Path to plink", "", { kind: "path" }),
          str("ssh.puttygen", "Path to puttygen", "", { kind: "path" }),
          str("ssh.pageant", "Path to pageant", "", { kind: "path" }),
          bool("ssh.autostartPageant", "Autostart Pageant", true),
        ],
      },
    ],
  },
  { id: "git", title: "Git", kind: "intro", icon: "GitLogo16", intro: "Select one of the subnodes to view or edit the Git settings", groups: [] },
  {
    id: "gitpaths",
    title: "Paths",
    kind: "app",
    parent: "git",
    groups: [
      {
        title: "Paths",
        settings: [
          str("git.path", "Command used to run git (git.cmd or git.exe)", "git", { kind: "path" }),
          str("git.linuxToolsDir", "Path to linux tools (sh). Leave empty when it is in the path.", "", { kind: "path" }),
        ],
      },
    ],
  },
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
          gitStr("core.editor", "Editor"),
          gitStr("merge.tool", "Mergetool"),
          gitStr("mergetool.path", "Path to mergetool", { kind: "path" }),
          gitStr("mergetool.cmd", "Mergetool command"),
          gitStr("diff.tool", "Difftool"),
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
  { id: "plugins", title: "Plugins", kind: "intro", icon: "plugin", intro: "Select one of the subnodes to view or edit plugin settings. No plugins are installed.", groups: [] },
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
