//! The settings registry: a declarative description of every page, group and control of the original's settings
//! dialog (`FormSettings` + `SettingsDialog/Pages`). The UI renders pages from this data, so the ~300 keys of the
//! original are data, not code. Ported: $SRC `features/settings/registry.ts`.
//!
//! Three kinds of setting exist: `app` (stored in `AppSettings`, either in a typed field via `path` or in the generic
//! `values` map by `key`) and `git` (a `git config` key, editable per scope).

use crate::schema::AppSettings;
use serde_json::{Map, Value};
use std::sync::OnceLock;

/// A setting's value: a boolean, a number or a string.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingValue {
    Bool(bool),
    Number(f64),
    Text(String),
}

impl SettingValue {
    /// The JSON form (`13`, `true`, `"x"`); whole numbers print without a fraction, like JS.
    pub fn to_json(&self) -> Value {
        match self {
            SettingValue::Bool(b) => Value::Bool(*b),
            SettingValue::Number(n) => {
                if n.fract() == 0.0 && n.abs() < 9.0e15 {
                    Value::from(*n as i64)
                } else {
                    Value::from(*n)
                }
            }
            SettingValue::Text(t) => Value::String(t.clone()),
        }
    }

    /// A bool, number or string JSON value as a `SettingValue`.
    pub fn from_json(value: &Value) -> Option<SettingValue> {
        match value {
            Value::Bool(b) => Some(SettingValue::Bool(*b)),
            Value::Number(n) => n.as_f64().map(SettingValue::Number),
            Value::String(s) => Some(SettingValue::Text(s.clone())),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingChoice {
    pub value: String,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingKind {
    Boolean,
    Number,
    String,
    Choice,
    Path,
    Multiline,
}

impl SettingKind {
    /// The name `$SRC` uses.
    pub fn as_str(self) -> &'static str {
        match self {
            SettingKind::Boolean => "boolean",
            SettingKind::Number => "number",
            SettingKind::String => "string",
            SettingKind::Choice => "choice",
            SettingKind::Path => "path",
            SettingKind::Multiline => "multiline",
        }
    }
}

/// Marks the control that selects an external tool: the page offers a Browse button for its executable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingTool {
    Mergetool,
    Difftool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SettingDef {
    /// Unique id; for `values`-backed app settings this is also the storage key.
    pub key: String,
    pub label: String,
    pub kind: SettingKind,
    pub default: SettingValue,
    pub choices: Option<Vec<SettingChoice>>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub hint: Option<String>,
    pub restart_required: bool,
    /// Only editable while the boolean setting with this key is on.
    pub enabled_by: Option<String>,
    /// Dotted path into a typed `AppSettings` field (`"diff.contextLines"`); `None` = the `values` map.
    pub path: Option<String>,
    /// For `git` pages: the `git config` key this control edits.
    pub git_key: Option<String>,
    pub tool: Option<SettingTool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SettingsGroupDef {
    pub title: Option<String>,
    pub settings: Vec<SettingDef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsPageKind {
    App,
    Git,
    Custom,
    Intro,
}

impl SettingsPageKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SettingsPageKind::App => "app",
            SettingsPageKind::Git => "git",
            SettingsPageKind::Custom => "custom",
            SettingsPageKind::Intro => "intro",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SettingsPageDef {
    pub id: String,
    pub title: String,
    pub kind: SettingsPageKind,
    pub icon: Option<String>,
    pub parent: Option<String>,
    pub groups: Vec<SettingsGroupDef>,
    pub intro: Option<String>,
    /// Windows-only pages (shell extension) are dropped from the tree elsewhere.
    pub windows_only: bool,
    /// Changes on this page save immediately (the Checklist, per the original).
    pub instant_save: bool,
    pub restart_note: Option<String>,
}

/// A setting with only its required fields; the builders below set the rest.
fn def(key: &str, label: &str, kind: SettingKind, default: SettingValue) -> SettingDef {
    SettingDef {
        key: key.to_string(),
        label: label.to_string(),
        kind,
        default,
        choices: None,
        min: None,
        max: None,
        hint: None,
        restart_required: false,
        enabled_by: None,
        path: None,
        git_key: None,
        tool: None,
    }
}

fn boolean(key: &str, label: &str, default: bool) -> SettingDef {
    def(key, label, SettingKind::Boolean, SettingValue::Bool(default))
}

fn number(key: &str, label: &str, default: f64) -> SettingDef {
    def(key, label, SettingKind::Number, SettingValue::Number(default))
}

fn text(key: &str, label: &str, default: &str) -> SettingDef {
    def(
        key,
        label,
        SettingKind::String,
        SettingValue::Text(default.to_string()),
    )
}

fn choice(key: &str, label: &str, default: &str, choices: &[(&str, &str)]) -> SettingDef {
    let mut d = def(
        key,
        label,
        SettingKind::Choice,
        SettingValue::Text(default.to_string()),
    );
    d.choices = Some(
        choices
            .iter()
            .map(|(value, label)| SettingChoice {
                value: (*value).to_string(),
                label: (*label).to_string(),
            })
            .collect(),
    );
    d
}

/// A `git config` boolean: key `git:<gitKey>`, label with the key appended.
fn git_bool(git_key: &str, label: &str) -> SettingDef {
    let mut d = def(
        &format!("git:{git_key}"),
        &format!("{label} [{git_key}]"),
        SettingKind::Boolean,
        SettingValue::Bool(false),
    );
    d.git_key = Some(git_key.to_string());
    d
}

/// A `git config` string: key `git:<gitKey>`.
fn git_text(git_key: &str, label: &str) -> SettingDef {
    let mut d = def(
        &format!("git:{git_key}"),
        label,
        SettingKind::String,
        SettingValue::Text(String::new()),
    );
    d.git_key = Some(git_key.to_string());
    d
}

fn with_path(mut d: SettingDef, path: &str) -> SettingDef {
    d.path = Some(path.to_string());
    d
}

fn with_range(mut d: SettingDef, min: f64, max: f64) -> SettingDef {
    d.min = Some(min);
    d.max = Some(max);
    d
}

fn with_hint(mut d: SettingDef, hint: &str) -> SettingDef {
    d.hint = Some(hint.to_string());
    d
}

fn restart_required(mut d: SettingDef) -> SettingDef {
    d.restart_required = true;
    d
}

fn enabled_by(mut d: SettingDef, key: &str) -> SettingDef {
    d.enabled_by = Some(key.to_string());
    d
}

fn as_path_kind(mut d: SettingDef) -> SettingDef {
    d.kind = SettingKind::Path;
    d
}

fn with_tool(mut d: SettingDef, tool: SettingTool) -> SettingDef {
    d.tool = Some(tool);
    d
}

fn group(title: Option<&str>, settings: Vec<SettingDef>) -> SettingsGroupDef {
    SettingsGroupDef {
        title: title.map(str::to_string),
        settings,
    }
}

fn page(
    id: &str,
    title: &str,
    kind: SettingsPageKind,
    parent: Option<&str>,
    groups: Vec<SettingsGroupDef>,
) -> SettingsPageDef {
    SettingsPageDef {
        id: id.to_string(),
        title: title.to_string(),
        kind,
        icon: None,
        parent: parent.map(str::to_string),
        groups,
        intro: None,
        windows_only: false,
        instant_save: false,
        restart_note: None,
    }
}

/// Builds the 14 pages, in the order of `$SRC` `SETTINGS_PAGES`.
fn build_pages() -> Vec<SettingsPageDef> {
    use SettingsPageKind::{App, Custom, Git, Intro};
    let mut gitext = page("gitext", "Git Extensions", Custom, None, vec![]);
    gitext.icon = Some("GitLogo16".to_string());
    gitext.instant_save = true;

    let general = page(
        "general",
        "General",
        App,
        Some("gitext"),
        vec![group(
            Some("Behaviour"),
            vec![
                boolean(
                    "general.startWithRecent",
                    "Open last working directory on startup",
                    false,
                ),
                with_path(
                    choice(
                        "git.defaultPullAction",
                        "Default Pull button action",
                        "merge",
                        &[
                            ("merge", "Pull - merge"),
                            ("rebase", "Pull - rebase"),
                            ("fetch", "Fetch"),
                        ],
                    ),
                    "git.defaultPullAction",
                ),
            ],
        )],
    );

    let appearance = page(
        "appearance",
        "Appearance",
        App,
        Some("gitext"),
        vec![group(
            Some("General"),
            vec![
                with_path(
                    choice(
                        "appearance.dateFormat",
                        "Date format",
                        "relative",
                        &[("relative", "Relative (3 minutes ago)"), ("iso", "ISO 8601"), ("locale", "Locale default")],
                    ),
                    "appearance.dateFormat",
                ),
                with_path(
                    with_range(number("appearance.fontSizePx", "Interface font size (px)", 13.0), 10.0, 24.0),
                    "appearance.fontSizePx",
                ),
                with_hint(
                    restart_required(choice(
                        "appearance.interfaceStyle",
                        "Interface style (macOS)",
                        "native",
                        &[
                            ("native", "Native (macOS look and menu bar)"),
                            ("classic", "Classic (Windows-style layout)"),
                        ],
                    )),
                    "Only affects macOS. Native uses the system menu bar, title bar and colors; Classic keeps the original Git Extensions layout.",
                ),
                choice(
                    "appearance.dockBadge",
                    "Dock badge (macOS)",
                    "off",
                    &[("off", "Off"), ("changes", "Number of changed files"), ("aheadBehind", "Commits to push")],
                ),
                choice(
                    "appearance.notifications",
                    "Notify when a background operation finishes (macOS)",
                    "inactive",
                    &[("never", "Never"), ("inactive", "Only when GitExt is not the active app"), ("always", "Always")],
                ),
            ],
        )],
    );

    let colors = page(
        "colors",
        "Colors",
        Custom,
        Some("appearance"),
        vec![group(
            Some("Revision graph"),
            vec![
                boolean("colors.alternateBackground", "Draw alternate background", true),
                boolean("colors.nonRelativesGray", "Draw non relatives graph gray", true),
                boolean(
                    "colors.nonRelativesTextGray",
                    "Draw non relatives text gray",
                    true,
                ),
                boolean("colors.highlightAuthored", "Highlight authored revisions", true),
                boolean("colors.fillRefLabels", "Fill git ref labels", true),
            ],
        )],
    );

    let links = page("links", "Revision links", Custom, Some("gitext"), vec![]);
    let scripts = page("scripts", "Scripts", Custom, Some("gitext"), vec![]);
    let hotkeys = page("hotkeys", "Hotkeys", Custom, Some("gitext"), vec![]);
    let mut shell = page("shell", "Shell extension", Custom, Some("gitext"), vec![]);
    shell.windows_only = true;

    let advanced = page(
        "advanced",
        "Advanced",
        App,
        Some("gitext"),
        vec![group(
            Some("Updates"),
            vec![
                boolean("advanced.checkForUpdates", "Check for updates weekly", false),
                enabled_by(
                    boolean(
                        "advanced.checkForRc",
                        "Check for release candidate versions",
                        false,
                    ),
                    "advanced.checkForUpdates",
                ),
            ],
        )],
    );

    let confirmations = page(
        "confirmations",
        "Confirmations",
        App,
        Some("advanced"),
        vec![
            group(
                Some("Commits"),
                vec![
                    with_path(
                        boolean("confirmations.amend", "Amend last commit", true),
                        "confirmations.amend",
                    ),
                    with_path(
                        boolean(
                            "confirmations.resetHard",
                            "Reset changes (discard uncommitted work)",
                            true,
                        ),
                        "confirmations.resetHard",
                    ),
                    with_path(
                        boolean("confirmations.cleanUntracked", "Clean untracked files", true),
                        "confirmations.cleanUntracked",
                    ),
                ],
            ),
            group(
                Some("Branches"),
                vec![
                    with_path(
                        boolean("confirmations.push", "Push a new branch for the remote", false),
                        "confirmations.push",
                    ),
                    with_path(
                        boolean(
                            "confirmations.deleteUnmergedBranch",
                            "Delete unmerged branches",
                            true,
                        ),
                        "confirmations.deleteUnmergedBranch",
                    ),
                    with_path(
                        boolean("confirmations.forcePush", "Force push", true),
                        "confirmations.forcePush",
                    ),
                ],
            ),
            group(
                Some("Stash"),
                vec![with_path(
                    boolean("confirmations.dropStash", "Drop stash", true),
                    "confirmations.dropStash",
                )],
            ),
        ],
    );

    let browse = page(
        "browse",
        "Browse repository window",
        App,
        Some("advanced"),
        vec![group(
            Some("General"),
            vec![with_hint(
                text("browse.terminalApp", "Terminal application (macOS)", "Terminal"),
                "Name of the app used by Open in Terminal, e.g. Terminal, iTerm, Warp, Ghostty.",
            )],
        )],
    );

    let mut git = page("git", "Git", Intro, None, vec![]);
    git.icon = Some("GitLogo16".to_string());
    git.intro = Some("Select one of the subnodes to view or edit the Git settings".to_string());

    let mut autocrlf = choice(
        "git:core.autocrlf",
        "Line endings",
        "",
        &[
            (
                "true",
                "Checkout Windows-style, commit Unix-style (\"core.autocrlf\" is set to \"true\")",
            ),
            (
                "input",
                "Checkout as-is, commit Unix-style (\"core.autocrlf\" is set to \"input\")",
            ),
            (
                "false",
                "Checkout as-is, commit as-is (\"core.autocrlf\" is set to \"false\")",
            ),
            ("", "Not set"),
        ],
    );
    autocrlf.git_key = Some("core.autocrlf".to_string());

    let gitconfig = page(
        "gitconfig",
        "Config",
        Git,
        Some("git"),
        vec![group(
            None,
            vec![
                git_text("user.name", "User name"),
                git_text("user.email", "User email"),
                git_text("credential.helper", "Credential helper"),
                as_path_kind(git_text("core.editor", "Editor")),
                with_tool(git_text("merge.tool", "Mergetool"), SettingTool::Mergetool),
                as_path_kind(git_text("mergetool.path", "Path to mergetool")),
                git_text("mergetool.cmd", "Mergetool command"),
                with_tool(git_text("diff.tool", "Difftool"), SettingTool::Difftool),
                as_path_kind(git_text("difftool.path", "Path to difftool")),
                git_text("difftool.cmd", "Difftool command"),
                as_path_kind(git_text("commit.template", "Path to commit template")),
                autocrlf,
                git_text("i18n.filesEncoding", "Files content encoding"),
            ],
        )],
    );

    let gitadvanced = page(
        "gitadvanced",
        "Advanced",
        Git,
        Some("git"),
        vec![group(
            None,
            vec![
                git_bool(
                    "pull.rebase",
                    "Rebase local branch when pulling (instead of merge)",
                ),
                git_bool("fetch.prune", "Prune remote branches during fetch"),
                git_bool("merge.autostash", "Automatically stash before doing a merge"),
                git_bool("rebase.autostash", "Automatically stash before doing a rebase"),
                git_bool(
                    "rebase.autosquash",
                    "Automatically squash commits when doing an interactive rebase",
                ),
                git_bool("rebase.updaterefs", "Rebase also dependent branches"),
                git_bool("rerere.enabled", "Reuse recorded resolution of conflicted merges"),
                git_bool(
                    "rerere.autoupdate",
                    "Automatically apply recorded resolution of conflicted merges",
                ),
            ],
        )],
    );

    vec![
        gitext,
        general,
        appearance,
        colors,
        links,
        scripts,
        hotkeys,
        shell,
        advanced,
        confirmations,
        browse,
        git,
        gitconfig,
        gitadvanced,
    ]
}

/// The 14 settings pages.
pub fn settings_pages() -> &'static [SettingsPageDef] {
    static PAGES: OnceLock<Vec<SettingsPageDef>> = OnceLock::new();
    PAGES.get_or_init(build_pages)
}

/// The two controls the Colors page adds under its registry group (`ColorsPage` in `custom-pages.tsx`): the theme, stored in
/// `appearance.theme`, and "Colorblind", stored in `values["colors.colorblind"]`. They are not registry settings (the original keeps them
/// out of it), so `get_all_setting_defs` does not list them.
pub fn colors_theme_settings() -> &'static [SettingDef] {
    static THEME: OnceLock<Vec<SettingDef>> = OnceLock::new();
    THEME.get_or_init(|| {
        vec![
            with_path(
                choice(
                    "appearance.theme",
                    "Theme",
                    "system",
                    &[
                        ("system", "System"),
                        ("light", "Light"),
                        ("light+", "Light+"),
                        ("dark", "Dark"),
                        ("dark+", "Dark+"),
                    ],
                ),
                "appearance.theme",
            ),
            boolean("colors.colorblind", "Colorblind", false),
        ]
    })
}

/// The one value the Revision links page edits (`RevisionLinksPage` in `custom-pages.tsx`): the rules as JSON text in
/// `values["links.definitions"]`. Not a registry setting either.
pub fn links_definitions_setting() -> &'static SettingDef {
    static LINKS: OnceLock<SettingDef> = OnceLock::new();
    LINKS.get_or_init(|| text("links.definitions", "Revision links", ""))
}

/// All registry settings, flattened.
pub fn get_all_setting_defs() -> Vec<&'static SettingDef> {
    settings_pages()
        .iter()
        .flat_map(|page| page.groups.iter().flat_map(|group| group.settings.iter()))
        .collect()
}

/// A typed value at a dotted path of the settings JSON (`appearance.fontSizePx`), if it is a bool, number or string.
fn read_path(settings: &AppSettings, path: &str) -> Option<SettingValue> {
    let root = settings.to_json_value();
    let mut cursor = &root;
    for part in path.split('.') {
        cursor = cursor.as_object()?.get(part)?;
    }
    SettingValue::from_json(cursor)
}

/// Reads a setting's current value from `settings`, falling back to its registry default.
pub fn read_setting(settings: &AppSettings, def: &SettingDef) -> SettingValue {
    if let Some(path) = &def.path {
        return read_path(settings, path).unwrap_or_else(|| def.default.clone());
    }
    settings
        .values
        .get(&def.key)
        .and_then(SettingValue::from_json)
        .unwrap_or_else(|| def.default.clone())
}

/// The partial settings (as a JSON object) that store `value` for `def`: a typed field rewrites its whole top-level
/// section (the service merges shallowly), everything else lands in the `values` map.
pub fn build_setting_patch(settings: &AppSettings, def: &SettingDef, value: &SettingValue) -> Value {
    let mut patch = Map::new();
    let Some(path) = &def.path else {
        let mut values = settings.values.clone();
        values.insert(def.key.clone(), value.to_json());
        patch.insert("values".to_string(), Value::Object(values));
        return Value::Object(patch);
    };
    match path.split_once('.') {
        // 1. `section.field`: the section as it is now, with the field replaced.
        Some((section, field)) => {
            let current = settings.to_json_value();
            let mut section_value = current
                .get(section)
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            section_value.insert(field.to_string(), value.to_json());
            patch.insert(section.to_string(), Value::Object(section_value));
        }
        // 2. A top-level field: just the value.
        None => {
            patch.insert(path.clone(), value.to_json());
        }
    }
    Value::Object(patch)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InterfaceStyle {
    Native,
    Classic,
}

/// The user's interface-style choice (macOS only ever looks at it).
pub fn interface_style_of(settings: &AppSettings) -> InterfaceStyle {
    match settings
        .values
        .get("appearance.interfaceStyle")
        .and_then(Value::as_str)
    {
        Some("classic") => InterfaceStyle::Classic,
        _ => InterfaceStyle::Native,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockBadgeMode {
    Off,
    Changes,
    AheadBehind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationMode {
    Never,
    Inactive,
    Always,
}

pub fn dock_badge_mode_of(settings: &AppSettings) -> DockBadgeMode {
    match settings
        .values
        .get("appearance.dockBadge")
        .and_then(Value::as_str)
    {
        Some("changes") => DockBadgeMode::Changes,
        Some("aheadBehind") => DockBadgeMode::AheadBehind,
        _ => DockBadgeMode::Off,
    }
}

pub fn notification_mode_of(settings: &AppSettings) -> NotificationMode {
    match settings
        .values
        .get("appearance.notifications")
        .and_then(Value::as_str)
    {
        Some("never") => NotificationMode::Never,
        Some("always") => NotificationMode::Always,
        _ => NotificationMode::Inactive,
    }
}

/// The terminal app's name, trimmed (JS `trim`); blank or non-text means `Terminal`.
pub fn terminal_app_of(settings: &AppSettings) -> String {
    match settings.values.get("browse.terminalApp").and_then(Value::as_str) {
        Some(value) if !js_trim(value).is_empty() => js_trim(value).to_string(),
        _ => "Terminal".to_string(),
    }
}

/// JS `String.prototype.trim`: Unicode space separators, tab/VT/FF, line terminators and U+FEFF (not U+0085).
fn js_trim(text: &str) -> &str {
    text.trim_matches(|c: char| (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}')
}

/// Which parts of the revision grid dim commits that are not ancestors of the checked-out one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NonRelativeDimming {
    pub graph: bool,
    pub text: bool,
}

pub fn non_relative_dimming_of(settings: Option<&AppSettings>) -> NonRelativeDimming {
    // Absent (never saved, or not loaded yet) means the registry default, so an untouched install dims both.
    let off = |key: &str| settings.is_some_and(|s| s.values.get(key) == Some(&Value::Bool(false)));
    NonRelativeDimming {
        graph: !off("colors.nonRelativesGray"),
        text: !off("colors.nonRelativesTextGray"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::default_app_settings;
    use std::collections::HashSet;

    fn find(key: &str) -> &'static SettingDef {
        get_all_setting_defs()
            .into_iter()
            .find(|d| d.key == key)
            .expect("setting exists")
    }

    // Ported: $SRC test/features/settings/registry.test.ts
    #[test]
    fn settings_registry_has_unique_keys_and_resolvable_page_parents() {
        let keys: Vec<&str> = get_all_setting_defs().iter().map(|d| d.key.as_str()).collect();
        assert_eq!(keys.iter().collect::<HashSet<_>>().len(), keys.len());
        let ids: HashSet<&str> = settings_pages().iter().map(|p| p.id.as_str()).collect();
        for page in settings_pages() {
            assert!(
                page.parent.as_deref().is_none_or(|p| ids.contains(p)),
                "{}",
                page.id
            );
        }
    }

    #[test]
    fn settings_registry_has_the_14_pages_in_order() {
        let ids: Vec<&str> = settings_pages().iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "gitext",
                "general",
                "appearance",
                "colors",
                "links",
                "scripts",
                "hotkeys",
                "shell",
                "advanced",
                "confirmations",
                "browse",
                "git",
                "gitconfig",
                "gitadvanced"
            ]
        );
        let shell = settings_pages().iter().find(|p| p.id == "shell");
        assert_eq!(shell.map(|p| p.windows_only), Some(true));
        // `enabledBy` points at a boolean setting that exists.
        let all = get_all_setting_defs();
        for def in &all {
            if let Some(by) = &def.enabled_by {
                assert!(
                    all.iter().any(|d| &d.key == by && d.kind == SettingKind::Boolean),
                    "{}",
                    def.key
                );
            }
        }
    }

    #[test]
    fn settings_registry_lists_enough_settings() {
        assert!(get_all_setting_defs().len() > 20);
    }

    #[test]
    fn settings_registry_reads_typed_and_generic_settings_falling_back_to_defaults() {
        let settings = default_app_settings();
        assert_eq!(
            read_setting(&settings, find("appearance.fontSizePx")),
            SettingValue::Number(13.0)
        );
        assert_eq!(
            read_setting(&settings, find("general.startWithRecent")),
            SettingValue::Bool(false)
        );
    }

    #[test]
    fn settings_registry_patches_a_typed_field_within_its_section_and_a_generic_one_within_values() {
        let settings = default_app_settings();
        let typed = build_setting_patch(
            &settings,
            find("appearance.fontSizePx"),
            &SettingValue::Number(9.0),
        );
        assert_eq!(
            typed,
            serde_json::json!({"appearance": {"theme": "system", "locale": "en", "dateFormat": "relative", "fontSizePx": 9}})
        );
        let generic = build_setting_patch(
            &settings,
            find("general.startWithRecent"),
            &SettingValue::Bool(true),
        );
        assert_eq!(
            generic,
            serde_json::json!({"values": {"general.startWithRecent": true}})
        );
    }

    /// Spec (`ColorsPage`): the theme select offers System, Light, Light+, Dark and Dark+ in that order and stores into the typed
    /// `appearance.theme`; "Colorblind" is a plain `values` boolean that starts off.
    #[test]
    fn settings_colors_page_adds_a_theme_and_a_colorblind_control() {
        let controls = colors_theme_settings();
        assert_eq!(controls.len(), 2);
        let theme = &controls[0];
        let offered: Vec<(&str, &str)> = theme
            .choices
            .iter()
            .flatten()
            .map(|c| (c.value.as_str(), c.label.as_str()))
            .collect();
        assert_eq!(
            offered,
            [
                ("system", "System"),
                ("light", "Light"),
                ("light+", "Light+"),
                ("dark", "Dark"),
                ("dark+", "Dark+")
            ]
        );
        let settings = default_app_settings();
        assert_eq!(
            read_setting(&settings, theme),
            SettingValue::Text("system".into())
        );
        let patch = build_setting_patch(&settings, theme, &SettingValue::Text("dark".into()));
        assert_eq!(patch["appearance"]["theme"], "dark");
        let colorblind = &controls[1];
        assert_eq!(read_setting(&settings, colorblind), SettingValue::Bool(false));
        assert_eq!(
            build_setting_patch(&settings, colorblind, &SettingValue::Bool(true)),
            serde_json::json!({"values": {"colors.colorblind": true}})
        );
        // Neither is a registry setting.
        assert!(get_all_setting_defs()
            .iter()
            .all(|d| d.key != "appearance.theme" && d.key != "colors.colorblind"));
    }

    /// Spec (`RevisionLinksPage`): the rules are one JSON text in `values["links.definitions"]`, empty until the first rule is added.
    #[test]
    fn settings_links_page_keeps_its_rules_as_text_in_the_values_map() {
        let def = links_definitions_setting();
        let settings = default_app_settings();
        assert_eq!(def.key, "links.definitions");
        assert_eq!(read_setting(&settings, def), SettingValue::Text(String::new()));
        assert_eq!(
            build_setting_patch(&settings, def, &SettingValue::Text("[]".into())),
            serde_json::json!({"values": {"links.definitions": "[]"}})
        );
        assert!(get_all_setting_defs()
            .iter()
            .all(|d| d.key != "links.definitions"));
    }

    #[test]
    fn settings_registry_reads_macos_settings_with_safe_defaults() {
        let base = default_app_settings();
        assert_eq!(interface_style_of(&base), InterfaceStyle::Native);
        assert_eq!(dock_badge_mode_of(&base), DockBadgeMode::Off);
        assert_eq!(notification_mode_of(&base), NotificationMode::Inactive);
        assert_eq!(terminal_app_of(&base), "Terminal");
        let mut custom = default_app_settings();
        for (k, v) in [
            ("appearance.interfaceStyle", "classic"),
            ("appearance.dockBadge", "changes"),
            ("appearance.notifications", "never"),
            ("browse.terminalApp", " iTerm "),
        ] {
            custom.values.insert(k.to_string(), Value::from(v));
        }
        assert_eq!(interface_style_of(&custom), InterfaceStyle::Classic);
        assert_eq!(dock_badge_mode_of(&custom), DockBadgeMode::Changes);
        assert_eq!(notification_mode_of(&custom), NotificationMode::Never);
        assert_eq!(terminal_app_of(&custom), "iTerm");
    }

    // Edge: blank terminal name, a value of the wrong type, and the dimming defaults.
    #[test]
    fn settings_registry_edge_blank_terminal_wrong_types_and_dimming_defaults() {
        let mut s = default_app_settings();
        s.values.insert("browse.terminalApp".into(), Value::from("   "));
        assert_eq!(terminal_app_of(&s), "Terminal");
        s.values.insert("browse.terminalApp".into(), Value::from(5));
        assert_eq!(terminal_app_of(&s), "Terminal");
        s.values
            .insert("appearance.dockBadge".into(), Value::from("bogus"));
        assert_eq!(dock_badge_mode_of(&s), DockBadgeMode::Off);
        assert_eq!(
            non_relative_dimming_of(None),
            NonRelativeDimming {
                graph: true,
                text: true
            }
        );
        s.values
            .insert("colors.nonRelativesTextGray".into(), Value::Bool(false));
        assert_eq!(
            non_relative_dimming_of(Some(&s)),
            NonRelativeDimming {
                graph: true,
                text: false
            }
        );
    }
}
