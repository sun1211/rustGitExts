//! App settings schema. Ported: $SRC `features/settings/schema.ts` (a zod schema; every rule below mirrors a zod
//! rule). A **reduced** schema: the typed sections the services and UI read, plus the generic `values` map that holds
//! every other registry setting by key.
//!
//! Deviation from `$SRC` (docs/plan ARCHITECTURE §13 codec rule): keys this version does not know are kept in each
//! object's `extra` map and written back, where zod strips them. A newer app's file therefore survives a round trip
//! through this one.

use serde_json::{Map, Number, Value};

/// A stored settings blob could not be read at all (invalid JSON); schema violations are not errors, they give defaults.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsError {
    /// The text is not JSON (`JSON.parse` would throw).
    InvalidJson(String),
}

impl std::fmt::Display for SettingsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SettingsError::InvalidJson(why) => write!(f, "settings are not valid JSON: {why}"),
        }
    }
}

impl std::error::Error for SettingsError {}

/// Defines a string enum with its wire names, `as_str` and a parser.
macro_rules! wire_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($variant),+ }
        impl $name {
            /// Every value, in declaration order (the order of the `$SRC` `as const` array).
            pub const ALL: &'static [$name] = &[$($name::$variant),+];
            /// The wire name.
            pub fn as_str(self) -> &'static str {
                match self { $($name::$variant => $text),+ }
            }
            /// The value with that wire name.
            pub fn parse(text: &str) -> Option<$name> {
                match text { $($text => Some($name::$variant),)+ _ => None }
            }
        }
    };
}

wire_enum!(PullAction { Merge = "merge", Rebase = "rebase", Fetch = "fetch" });
wire_enum!(
    /// The original's themes: `light` is its invariant theme, `light+` and `dark+` its variants, `dark` its dark
    /// theme; `system` follows the OS.
    ThemeName { System = "system", Light = "light", LightPlus = "light+", Dark = "dark", DarkPlus = "dark+" }
);
wire_enum!(WhitespaceMode { Show = "show", IgnoreEol = "ignore-eol", IgnoreAll = "ignore-all" });
wire_enum!(DateFormat { Relative = "relative", Iso = "iso", Locale = "locale" });
wire_enum!(
    /// BCP-47 tags for the catalogs the app ships; more get added as translations land.
    Locale { En = "en" }
);

/// What the OS-level appearance is set to for a theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeAppearance {
    System,
    Light,
    Dark,
}

/// Whether a theme is a light or dark one; `system` stays `system`.
pub fn theme_appearance_of(theme: ThemeName) -> ThemeAppearance {
    match theme {
        ThemeName::System => ThemeAppearance::System,
        ThemeName::Dark | ThemeName::DarkPlus => ThemeAppearance::Dark,
        ThemeName::Light | ThemeName::LightPlus => ThemeAppearance::Light,
    }
}

impl ThemeName {
    /// Whether the app is drawn dark for this theme (`resolveBuiltInTheme`: `system` takes the OS's appearance, the others are what they
    /// say; `light+` and `dark+` are the light and dark family).
    pub fn is_dark(self, system_dark: bool) -> bool {
        match theme_appearance_of(self) {
            ThemeAppearance::System => system_dark,
            ThemeAppearance::Dark => true,
            ThemeAppearance::Light => false,
        }
    }
}

/// convention §11.4: safety-policy confirmations the UI must honour before a destructive action.
#[derive(Clone, Debug, PartialEq)]
pub struct Confirmations {
    pub reset_hard: bool,
    pub delete_unmerged_branch: bool,
    pub push: bool,
    pub amend: bool,
    pub force_push: bool,
    pub clean_untracked: bool,
    pub drop_stash: bool,
    /// Keys this version does not know.
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AppearanceSettings {
    pub theme: ThemeName,
    pub locale: Locale,
    pub date_format: DateFormat,
    /// 10..=24.
    pub font_size_px: i64,
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DiffSettings {
    /// 0..=50.
    pub context_lines: i64,
    pub whitespace_mode: WhitespaceMode,
    pub word_wrap: bool,
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GitBehaviorSettings {
    pub default_pull_action: PullAction,
    pub sign_off_commits: bool,
    pub prune_on_fetch: bool,
    /// 0..=1440.
    pub auto_fetch_interval_minutes: i64,
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AppSettings {
    pub appearance: AppearanceSettings,
    pub diff: DiffSettings,
    pub git: GitBehaviorSettings,
    pub confirmations: Confirmations,
    /// 1..=100.
    pub recent_repositories_limit: i64,
    /// Every registry setting without a typed field above, by registry key. Values are bool, number or string.
    pub values: Map<String, Value>,
    /// Telemetry is opt-in and off by default (architect §11, convention §13).
    pub telemetry_enabled: bool,
    /// Keys this version does not know.
    pub extra: Map<String, Value>,
}

/// A value failed its schema rule (the whole blob then decodes to defaults, like a failed zod `safeParse`).
struct Invalid;

type Parsed<T> = Result<T, Invalid>;

/// The field's value, `None` when absent (zod treats an absent field as "use the default").
fn field<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    object.get(key)
}

fn bool_field(object: &Map<String, Value>, key: &str, default: bool) -> Parsed<bool> {
    match field(object, key) {
        None => Ok(default),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(Invalid),
    }
}

/// `z.number().int().min(min).max(max)`: a JSON number with no fractional part (`13.0` counts) inside the range.
fn int_field(object: &Map<String, Value>, key: &str, default: i64, min: i64, max: i64) -> Parsed<i64> {
    let Some(value) = field(object, key) else {
        return Ok(default);
    };
    let Value::Number(number) = value else {
        return Err(Invalid);
    };
    // 1. Whole numbers only; `as_f64` covers integers written as `13.0` or `1e1`.
    let whole = match (number.as_i64(), number.as_f64()) {
        (Some(i), _) => i,
        (None, Some(f)) if f.fract() == 0.0 && f.abs() < 9.0e15 => f as i64,
        _ => return Err(Invalid),
    };
    if whole < min || whole > max {
        return Err(Invalid);
    }
    Ok(whole)
}

fn enum_field<T: Copy>(
    object: &Map<String, Value>,
    key: &str,
    default: T,
    parse: fn(&str) -> Option<T>,
) -> Parsed<T> {
    match field(object, key) {
        None => Ok(default),
        Some(Value::String(text)) => parse(text).ok_or(Invalid),
        Some(_) => Err(Invalid),
    }
}

/// An optional section object: absent → empty (all defaults); anything but an object → invalid.
fn section(object: &Map<String, Value>, key: &str) -> Parsed<Map<String, Value>> {
    match field(object, key) {
        None => Ok(Map::new()),
        Some(Value::Object(inner)) => Ok(inner.clone()),
        Some(_) => Err(Invalid),
    }
}

/// The keys of `object` that are not in `known`, with their values.
fn unknown_keys(object: &Map<String, Value>, known: &[&str]) -> Map<String, Value> {
    object
        .iter()
        .filter(|(k, _)| !known.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

fn parse_appearance(object: &Map<String, Value>) -> Parsed<AppearanceSettings> {
    Ok(AppearanceSettings {
        theme: enum_field(object, "theme", ThemeName::System, ThemeName::parse)?,
        locale: enum_field(object, "locale", Locale::En, Locale::parse)?,
        date_format: enum_field(object, "dateFormat", DateFormat::Relative, DateFormat::parse)?,
        font_size_px: int_field(object, "fontSizePx", 13, 10, 24)?,
        extra: unknown_keys(object, &["theme", "locale", "dateFormat", "fontSizePx"]),
    })
}

fn parse_diff(object: &Map<String, Value>) -> Parsed<DiffSettings> {
    Ok(DiffSettings {
        context_lines: int_field(object, "contextLines", 3, 0, 50)?,
        whitespace_mode: enum_field(
            object,
            "whitespaceMode",
            WhitespaceMode::Show,
            WhitespaceMode::parse,
        )?,
        word_wrap: bool_field(object, "wordWrap", false)?,
        extra: unknown_keys(object, &["contextLines", "whitespaceMode", "wordWrap"]),
    })
}

fn parse_git(object: &Map<String, Value>) -> Parsed<GitBehaviorSettings> {
    Ok(GitBehaviorSettings {
        default_pull_action: enum_field(object, "defaultPullAction", PullAction::Merge, PullAction::parse)?,
        sign_off_commits: bool_field(object, "signOffCommits", false)?,
        prune_on_fetch: bool_field(object, "pruneOnFetch", false)?,
        auto_fetch_interval_minutes: int_field(object, "autoFetchIntervalMinutes", 0, 0, 1440)?,
        extra: unknown_keys(
            object,
            &[
                "defaultPullAction",
                "signOffCommits",
                "pruneOnFetch",
                "autoFetchIntervalMinutes",
            ],
        ),
    })
}

fn parse_confirmations(object: &Map<String, Value>) -> Parsed<Confirmations> {
    Ok(Confirmations {
        reset_hard: bool_field(object, "resetHard", true)?,
        delete_unmerged_branch: bool_field(object, "deleteUnmergedBranch", true)?,
        push: bool_field(object, "push", false)?,
        amend: bool_field(object, "amend", true)?,
        force_push: bool_field(object, "forcePush", true)?,
        clean_untracked: bool_field(object, "cleanUntracked", true)?,
        drop_stash: bool_field(object, "dropStash", true)?,
        extra: unknown_keys(
            object,
            &[
                "resetHard",
                "deleteUnmergedBranch",
                "push",
                "amend",
                "forcePush",
                "cleanUntracked",
                "dropStash",
            ],
        ),
    })
}

/// `z.record(z.string(), z.union([boolean, number, string]))`: every value a bool, number or string.
fn parse_values(object: &Map<String, Value>) -> Parsed<Map<String, Value>> {
    match field(object, "values") {
        None => Ok(Map::new()),
        Some(Value::Object(values)) => {
            if values
                .values()
                .all(|v| matches!(v, Value::Bool(_) | Value::Number(_) | Value::String(_)))
            {
                // Whole numbers are stored as integers (`2.0` is `2` in JS), so a round trip is stable.
                Ok(values.iter().map(|(k, v)| (k.clone(), normalized(v))).collect())
            } else {
                Err(Invalid)
            }
        }
        Some(_) => Err(Invalid),
    }
}

fn parse_app_settings(root: &Value) -> Parsed<AppSettings> {
    // 1. `z.object` accepts a JSON object only (not an array, `null` or a scalar).
    let Value::Object(object) = root else {
        return Err(Invalid);
    };
    Ok(AppSettings {
        appearance: parse_appearance(&section(object, "appearance")?)?,
        diff: parse_diff(&section(object, "diff")?)?,
        git: parse_git(&section(object, "git")?)?,
        confirmations: parse_confirmations(&section(object, "confirmations")?)?,
        recent_repositories_limit: int_field(object, "recentRepositoriesLimit", 20, 1, 100)?,
        values: parse_values(object)?,
        telemetry_enabled: bool_field(object, "telemetryEnabled", false)?,
        extra: unknown_keys(
            object,
            &[
                "appearance",
                "diff",
                "git",
                "confirmations",
                "recentRepositoriesLimit",
                "values",
                "telemetryEnabled",
            ],
        ),
    })
}

/// The settings a fresh install has: every field at its default (the same as decoding `{}`; a test pins that).
pub fn default_app_settings() -> AppSettings {
    AppSettings {
        appearance: AppearanceSettings {
            theme: ThemeName::System,
            locale: Locale::En,
            date_format: DateFormat::Relative,
            font_size_px: 13,
            extra: Map::new(),
        },
        diff: DiffSettings {
            context_lines: 3,
            whitespace_mode: WhitespaceMode::Show,
            word_wrap: false,
            extra: Map::new(),
        },
        git: GitBehaviorSettings {
            default_pull_action: PullAction::Merge,
            sign_off_commits: false,
            prune_on_fetch: false,
            auto_fetch_interval_minutes: 0,
            extra: Map::new(),
        },
        confirmations: Confirmations {
            reset_hard: true,
            delete_unmerged_branch: true,
            push: false,
            amend: true,
            force_push: true,
            clean_untracked: true,
            drop_stash: true,
            extra: Map::new(),
        },
        recent_repositories_limit: 20,
        values: Map::new(),
        telemetry_enabled: false,
        extra: Map::new(),
    }
}

/// Parses a stored JSON blob, falling back to defaults for anything missing or invalid. `None` (no file yet) gives
/// defaults; text that is not JSON is an error (as `JSON.parse` throws in `$SRC`).
pub fn decode_app_settings(json: Option<&str>) -> Result<AppSettings, SettingsError> {
    let Some(text) = json else {
        return Ok(default_app_settings());
    };
    let root: Value = serde_json::from_str(text).map_err(|e| SettingsError::InvalidJson(e.to_string()))?;
    // A schema violation anywhere gives defaults for everything (the `$SRC` test pins this).
    Ok(parse_app_settings(&root).unwrap_or_else(|Invalid| default_app_settings()))
}

/// An integer as JS prints it (`13`, never `13.0`).
fn int_value(n: i64) -> Value {
    Value::Number(Number::from(n))
}

/// A number from the file as JS would print it: integral values without a fraction part.
fn normalized(value: &Value) -> Value {
    if let Value::Number(n) = value {
        if let Some(f) = n.as_f64() {
            if n.as_i64().is_none() && f.fract() == 0.0 && f.abs() < 9.0e15 {
                return int_value(f as i64);
            }
        }
    }
    value.clone()
}

fn with_extra(mut object: Map<String, Value>, extra: &Map<String, Value>) -> Value {
    for (key, value) in extra {
        object.insert(key.clone(), value.clone());
    }
    Value::Object(object)
}

fn to_value(settings: &AppSettings, with_unknown: bool) -> Value {
    let none = Map::new();
    let pick = |extra: &'_ Map<String, Value>| -> Map<String, Value> {
        if with_unknown {
            extra.clone()
        } else {
            none.clone()
        }
    };
    let mut appearance = Map::new();
    appearance.insert("theme".into(), Value::from(settings.appearance.theme.as_str()));
    appearance.insert("locale".into(), Value::from(settings.appearance.locale.as_str()));
    appearance.insert(
        "dateFormat".into(),
        Value::from(settings.appearance.date_format.as_str()),
    );
    appearance.insert("fontSizePx".into(), int_value(settings.appearance.font_size_px));
    let mut diff = Map::new();
    diff.insert("contextLines".into(), int_value(settings.diff.context_lines));
    diff.insert(
        "whitespaceMode".into(),
        Value::from(settings.diff.whitespace_mode.as_str()),
    );
    diff.insert("wordWrap".into(), Value::from(settings.diff.word_wrap));
    let mut git = Map::new();
    git.insert(
        "defaultPullAction".into(),
        Value::from(settings.git.default_pull_action.as_str()),
    );
    git.insert(
        "signOffCommits".into(),
        Value::from(settings.git.sign_off_commits),
    );
    git.insert("pruneOnFetch".into(), Value::from(settings.git.prune_on_fetch));
    git.insert(
        "autoFetchIntervalMinutes".into(),
        int_value(settings.git.auto_fetch_interval_minutes),
    );
    let c = &settings.confirmations;
    let mut confirmations = Map::new();
    confirmations.insert("resetHard".into(), Value::from(c.reset_hard));
    confirmations.insert(
        "deleteUnmergedBranch".into(),
        Value::from(c.delete_unmerged_branch),
    );
    confirmations.insert("push".into(), Value::from(c.push));
    confirmations.insert("amend".into(), Value::from(c.amend));
    confirmations.insert("forcePush".into(), Value::from(c.force_push));
    confirmations.insert("cleanUntracked".into(), Value::from(c.clean_untracked));
    confirmations.insert("dropStash".into(), Value::from(c.drop_stash));
    let values: Map<String, Value> = settings
        .values
        .iter()
        .map(|(k, v)| (k.clone(), normalized(v)))
        .collect();
    let mut root = Map::new();
    root.insert(
        "appearance".into(),
        with_extra(appearance, &pick(&settings.appearance.extra)),
    );
    root.insert("diff".into(), with_extra(diff, &pick(&settings.diff.extra)));
    root.insert("git".into(), with_extra(git, &pick(&settings.git.extra)));
    root.insert("confirmations".into(), with_extra(confirmations, &pick(&c.extra)));
    root.insert(
        "recentRepositoriesLimit".into(),
        int_value(settings.recent_repositories_limit),
    );
    root.insert("values".into(), Value::Object(values));
    root.insert("telemetryEnabled".into(), Value::from(settings.telemetry_enabled));
    with_extra(root, &pick(&settings.extra))
}

/// The JSON text to store, keys this version does not know included.
pub fn encode_app_settings(settings: &AppSettings) -> String {
    to_value(settings, true).to_string()
}

/// What `$SRC`'s `encodeAppSettings` would write: the known keys only. Used to compare with `$SRC` output.
pub fn encode_app_settings_known_only(settings: &AppSettings) -> String {
    to_value(settings, false).to_string()
}

impl AppSettings {
    /// The settings as JSON (unknown keys included), for reading values by dotted path.
    pub(crate) fn to_json_value(&self) -> Value {
        to_value(self, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(json: &str) -> AppSettings {
        decode_app_settings(Some(json)).unwrap_or_else(|_| default_app_settings())
    }

    // Ported: $SRC test/features/settings/schema.test.ts
    #[test]
    fn settings_schema_defaults_are_safe_destructive_confirmations_on_telemetry_off() {
        let defaults = default_app_settings();
        assert!(defaults.confirmations.reset_hard);
        assert!(defaults.confirmations.force_push);
        assert!(!defaults.telemetry_enabled);
        assert_eq!(defaults.appearance.theme, ThemeName::System);
    }

    #[test]
    fn settings_schema_defaults_equal_decoding_an_empty_object() {
        assert_eq!(decode("{}"), default_app_settings());
    }

    #[test]
    fn settings_schema_round_trips_through_encode_and_decode() {
        let mut settings = default_app_settings();
        settings.appearance.theme = ThemeName::Dark;
        settings.git.default_pull_action = PullAction::Rebase;
        let decoded = decode_app_settings(Some(&encode_app_settings(&settings)));
        assert_eq!(decoded, Ok(settings));
    }

    #[test]
    fn settings_schema_falls_back_to_defaults_for_missing_or_invalid_stored_json() {
        assert_eq!(decode_app_settings(None), Ok(default_app_settings()));
        assert_eq!(
            decode(r#"{"appearance":{"theme":"not-a-theme"}}"#),
            default_app_settings()
        );
    }

    #[test]
    fn settings_schema_fills_in_missing_nested_sections_with_their_own_defaults() {
        let decoded = decode(r#"{"diff":{"contextLines":10}}"#);
        assert_eq!(decoded.diff.context_lines, 10);
        assert_eq!(decoded.appearance, default_app_settings().appearance);
    }

    // Edge (P2-03): invalid JSON is an error; wrong shapes and out-of-range numbers give defaults (all of them).
    #[test]
    fn settings_schema_edge_invalid_json_wrong_types_and_ranges() {
        assert!(matches!(
            decode_app_settings(Some("{not json")),
            Err(SettingsError::InvalidJson(_))
        ));
        assert!(matches!(
            decode_app_settings(Some("")),
            Err(SettingsError::InvalidJson(_))
        ));
        for bad in [
            "[]",
            "null",
            "5",
            r#"{"appearance":5}"#,
            r#"{"appearance":{"fontSizePx":9}}"#,
            r#"{"appearance":{"fontSizePx":13.5}}"#,
            r#"{"recentRepositoriesLimit":0}"#,
            r#"{"git":{"autoFetchIntervalMinutes":1441}}"#,
            r#"{"values":{"a":null}}"#,
            r#"{"values":{"a":[1]}}"#,
            r#"{"telemetryEnabled":"yes"}"#,
        ] {
            assert_eq!(decode(bad), default_app_settings(), "{bad}");
        }
        // An integer written `13.0` is still an integer, and is written back as `13`.
        let decoded = decode(r#"{"appearance":{"fontSizePx":14.0},"values":{"n":2.0}}"#);
        assert_eq!(decoded.appearance.font_size_px, 14);
        assert!(encode_app_settings(&decoded).contains(r#""n":2"#));
    }

    // P2-03 done-when: unknown keys survive a round trip (a newer app's file), at every object level.
    #[test]
    fn settings_schema_round_trip_keeps_unknown_keys() {
        let text = r#"{"appearance":{"theme":"dark","future":{"a":[1,2]}},"newSection":{"x":1},"values":{"k":true},"telemetryEnabled":false,"confirmations":{"push":true,"later":"z"}}"#;
        let decoded = decode(text);
        assert_eq!(decoded.appearance.theme, ThemeName::Dark);
        let written: Value = serde_json::from_str(&encode_app_settings(&decoded)).unwrap_or(Value::Null);
        assert_eq!(written["appearance"]["future"], serde_json::json!({"a": [1, 2]}));
        assert_eq!(written["newSection"], serde_json::json!({"x": 1}));
        assert_eq!(written["confirmations"]["later"], "z");
        assert_eq!(written["confirmations"]["push"], true);
        // Decoding the written text again gives the same settings.
        assert_eq!(decode(&encode_app_settings(&decoded)), decoded);
        // `$SRC` shape (known keys only) leaves them out.
        assert!(!encode_app_settings_known_only(&decoded).contains("newSection"));
    }

    /// Spec (`resolveBuiltInTheme`, `theme.ts`): `system` follows the OS; every other theme decides alone, the `+` variants with their family.
    #[test]
    fn settings_schema_a_theme_is_dark_when_it_says_so_or_when_system_follows_a_dark_os() {
        for os_dark in [false, true] {
            assert!(!ThemeName::Light.is_dark(os_dark));
            assert!(!ThemeName::LightPlus.is_dark(os_dark));
            assert!(ThemeName::Dark.is_dark(os_dark));
            assert!(ThemeName::DarkPlus.is_dark(os_dark));
            assert_eq!(ThemeName::System.is_dark(os_dark), os_dark);
        }
    }

    #[test]
    fn settings_schema_theme_appearance_follows_the_theme_family() {
        assert_eq!(theme_appearance_of(ThemeName::System), ThemeAppearance::System);
        assert_eq!(theme_appearance_of(ThemeName::Light), ThemeAppearance::Light);
        assert_eq!(theme_appearance_of(ThemeName::LightPlus), ThemeAppearance::Light);
        assert_eq!(theme_appearance_of(ThemeName::Dark), ThemeAppearance::Dark);
        assert_eq!(theme_appearance_of(ThemeName::DarkPlus), ThemeAppearance::Dark);
    }
}
