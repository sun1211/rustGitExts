//! L1 library settings-model: the app settings schema, the registry of the 14 settings pages, and the import of the
//! original's `GitExtensions.settings` (architect §4.3 `features/settings`). Ported: $SRC
//! packages/core/src/features/settings/{schema,registry}.ts; the importer is new, derived from `$ORIG`
//! (`AppSettings.cs`, `GitExtSettingsCache.cs`). Pure: reading and writing the file is the platform's job.

mod original_import;
mod registry;
mod schema;

pub use original_import::{
    import_original_settings, parse_original_settings, ImportError, ImportReport, MAX_ORIGINAL_SETTINGS_BYTES,
};
pub use registry::{
    build_setting_patch, colors_theme_settings, dock_badge_mode_of, get_all_setting_defs, interface_style_of,
    links_definitions_setting, non_relative_dimming_of, notification_mode_of, read_setting, settings_pages,
    terminal_app_of, DockBadgeMode, InterfaceStyle, NonRelativeDimming, NotificationMode, SettingChoice,
    SettingDef, SettingKind, SettingTool, SettingValue, SettingsGroupDef, SettingsPageDef, SettingsPageKind,
};
pub use schema::{
    decode_app_settings, default_app_settings, encode_app_settings, encode_app_settings_known_only,
    theme_appearance_of, AppSettings, AppearanceSettings, Confirmations, DateFormat, DiffSettings,
    GitBehaviorSettings, Locale, PullAction, SettingsError, ThemeAppearance, ThemeName, WhitespaceMode,
};
