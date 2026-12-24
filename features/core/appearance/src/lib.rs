//! L3 core feature `appearance`: the theme, the interface style and the skin in effect.
//! Ported: `$SRC` `apps/desktop/src/main/index.ts` `effectiveInterfaceStyle` (the `GITEXT_INTERFACE_STYLE` override),
//! `packages/core/src/domain/platform.ts` `toPlatformInfo` (`skin`) and `settings/registry.ts` `interfaceStyleOf`,
//! `themeAppearanceOf`.
//!
//! The feature does not read the settings feature (features never reference each other): it decodes the same
//! `gitext.settings` blob once at install and then follows the `Settings.Saved` event, whose payload is the saved
//! settings. The environment override is read by the composition root and passed in.

use std::sync::Arc;

use gx_contracts::Origin;
use gx_kernel::{
    Command, CommandError, CommandMeta, Ctx, Feature, FeatureKind, InstallError, Installer, Slice,
};
use gx_platform::KeyValueStore;
pub use gx_settings_model::InterfaceStyle;
use gx_settings_model::{
    decode_app_settings, default_app_settings, interface_style_of, theme_appearance_of, AppSettings,
    ThemeAppearance, ThemeName,
};
use serde_json::Value;

/// The settings blob key and the event of the settings feature (names are the contract between the two features).
const SETTINGS_KEY: &str = "gitext.settings";
const SETTINGS_SAVED_EVENT: &str = "Settings.Saved";

/// The OS the app runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformName {
    /// macOS.
    Mac,
    /// Windows.
    Windows,
    /// Linux and other Unix.
    Linux,
}

/// The look: the macOS-native skin or the classic (Windows-style) layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skin {
    /// Native macOS look and menu bar.
    Mac,
    /// Classic layout (every other platform, and macOS when the user asks for it).
    Classic,
}

/// Reads the `GITEXT_INTERFACE_STYLE` value: exactly `native` or `classic`, anything else is no override.
pub fn parse_interface_style_override(value: Option<&str>) -> Option<InterfaceStyle> {
    match value {
        Some("native") => Some(InterfaceStyle::Native),
        Some("classic") => Some(InterfaceStyle::Classic),
        _ => None,
    }
}

/// The feature.
pub struct AppearanceFeature {
    store: Arc<dyn KeyValueStore>,
    platform: PlatformName,
    style_override: Option<InterfaceStyle>,
}

impl AppearanceFeature {
    /// `store` is the settings store; `style_override` is `parse_interface_style_override(env GITEXT_INTERFACE_STYLE)`.
    pub fn new(
        store: Arc<dyn KeyValueStore>,
        platform: PlatformName,
        style_override: Option<InterfaceStyle>,
    ) -> Self {
        Self {
            store,
            platform,
            style_override,
        }
    }
}

/// What the look depends on.
#[derive(Clone)]
pub struct AppearanceState {
    theme: ThemeName,
    style_setting: InterfaceStyle,
    style_override: Option<InterfaceStyle>,
    platform: PlatformName,
    system_dark: bool,
}

impl Slice for AppearanceState {}

impl AppearanceState {
    fn from_settings(
        settings: &AppSettings,
        platform: PlatformName,
        style_override: Option<InterfaceStyle>,
        system_dark: bool,
    ) -> Self {
        Self {
            theme: settings.appearance.theme,
            style_setting: interface_style_of(settings),
            style_override,
            platform,
            system_dark,
        }
    }

    /// The theme the user chose.
    pub fn theme(&self) -> ThemeName {
        self.theme
    }

    /// Whether the chosen theme is light, dark, or follows the OS.
    pub fn theme_appearance(&self) -> ThemeAppearance {
        theme_appearance_of(self.theme)
    }

    /// True when the dark colours are in effect (a dark theme, or `system` with the OS in dark mode).
    pub fn is_dark(&self) -> bool {
        match self.theme_appearance() {
            ThemeAppearance::Dark => true,
            ThemeAppearance::Light => false,
            ThemeAppearance::System => self.system_dark,
        }
    }

    /// The interface style in effect: the environment override, else the setting.
    pub fn interface_style(&self) -> InterfaceStyle {
        self.style_override.unwrap_or(self.style_setting)
    }

    /// The skin: native only on macOS with the native style.
    pub fn skin(&self) -> Skin {
        if self.platform == PlatformName::Mac && self.interface_style() == InterfaceStyle::Native {
            Skin::Mac
        } else {
            Skin::Classic
        }
    }
}

impl Feature for AppearanceFeature {
    fn id(&self) -> &'static str {
        "appearance"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Core
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        // 1. Initial settings from the stored blob; unreadable or missing means defaults (the settings feature reports it).
        let settings = decode_app_settings(self.store.get(SETTINGS_KEY).as_deref())
            .unwrap_or_else(|_| default_app_settings());
        installer.slice(AppearanceState::from_settings(
            &settings,
            self.platform,
            self.style_override,
            false,
        ))?;
        installer.command::<SettingsChanged>()?;
        installer.command::<SetSystemDark>()?;
        // 2. Follow every save: the handler turns the event into a command (the one write path).
        installer.subscribe(
            SETTINGS_SAVED_EVENT,
            Arc::new(|_view, event| {
                vec![gx_kernel::CommandRequest::new(SettingsChanged::ID, Origin::Event)
                    .with_params(event.payload.clone())]
            }),
        );
        Ok(())
    }
}

/// `appearance.settingsChanged`: the saved settings arrived (only the event handler sends it).
struct SettingsChanged;

impl Command for SettingsChanged {
    const ID: &'static str = "appearance.settingsChanged";
    type Params = Value;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Event],
            ..CommandMeta::basic("appearance.settingsChanged")
        }
    }
    fn run(ctx: &mut Ctx<'_>, payload: Value) -> Result<(), CommandError> {
        let settings = decode_app_settings(Some(&payload.to_string()))
            .map_err(|e| CommandError::InvalidParams(e.to_string()))?;
        let state = ctx.slice_mut::<AppearanceState>()?;
        *state = AppearanceState::from_settings(
            &settings,
            state.platform,
            state.style_override,
            state.system_dark,
        );
        Ok(())
    }
}

/// `appearance.setSystemDark`: the OS switched between light and dark.
struct SetSystemDark;

impl Command for SetSystemDark {
    const ID: &'static str = "appearance.setSystemDark";
    type Params = bool;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("appearance.setSystemDark")
    }
    fn run(ctx: &mut Ctx<'_>, dark: bool) -> Result<(), CommandError> {
        ctx.slice_mut::<AppearanceState>()?.system_dark = dark;
        Ok(())
    }
}
