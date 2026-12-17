//! What the shell tells the UI about the machine. Ported: $SRC packages/core/src/domain/platform.ts.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlatformName {
    Mac,
    Windows,
    Linux,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WindowStateName {
    Active,
    Inactive,
    FullScreen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppearanceName {
    Light,
    Dark,
}

/// Which UI the window shows: the Mac-style skin, or the classic (Windows-style) layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkinName {
    Mac,
    Classic,
}

/// The user's Interface style setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InterfaceStyle {
    Native,
    Classic,
}

/// System colours read from the OS (macOS `NSColor`s), as colour strings keyed by token name.
pub type SystemColors = BTreeMap<String, String>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInfo {
    pub platform: PlatformName,
    /// `Mac` only on macOS with the Native interface style; everything else uses `Classic`.
    pub skin: SkinName,
    pub os_version: String,
    pub appearance: AppearanceName,
    /// The user's accent colour as `#rrggbb` (macOS only).
    pub accent_color: Option<String>,
    pub reduced_motion: bool,
    pub reduced_transparency: bool,
    pub high_contrast: bool,
    pub window_state: WindowStateName,
    pub system_colors: Option<SystemColors>,
}

/// Raw facts as an OS shell reports them; [`to_platform_info`] normalizes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawPlatformFacts {
    /// Node-style platform name (`darwin`, `win32`, `linux`); the Rust shell maps `std::env::consts::OS` to it.
    pub node_platform: String,
    pub os_version: String,
    pub is_dark: bool,
    pub accent_color_rgba: Option<String>,
    pub reduced_motion: bool,
    pub reduced_transparency: bool,
    pub high_contrast: bool,
    pub is_full_screen: bool,
    pub is_focused: bool,
    pub system_colors: Option<SystemColors>,
    pub interface_style: InterfaceStyle,
}

/// Maps a platform name to [`PlatformName`]; unknown systems count as Linux.
pub fn to_platform_name(node_platform: &str) -> PlatformName {
    match node_platform {
        "darwin" => PlatformName::Mac,
        "win32" => PlatformName::Windows,
        _ => PlatformName::Linux,
    }
}

/// True when `s` is 6 or 8 hex digits.
fn is_rgb_or_rgba_hex(s: &str) -> bool {
    (s.len() == 6 || s.len() == 8) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The OS reports the accent as `RRGGBBAA`; the UI wants `#rrggbb`.
pub fn accent_to_hex(rgba: Option<&str>) -> Option<String> {
    let value = rgba?;
    // 1. Malformed values are rejected.
    if !is_rgb_or_rgba_hex(value) {
        return None;
    }
    // 2. Drop the alpha and lowercase.
    Some(format!("#{}", value[..6].to_lowercase()))
}

/// Normalizes raw OS facts into [`PlatformInfo`].
pub fn to_platform_info(raw: &RawPlatformFacts) -> PlatformInfo {
    let platform = to_platform_name(&raw.node_platform);
    // 1. Full screen wins over focus: traffic-light insets and menu-bar behaviour key off it.
    let window_state = if raw.is_full_screen {
        WindowStateName::FullScreen
    } else if raw.is_focused {
        WindowStateName::Active
    } else {
        WindowStateName::Inactive
    };
    let is_mac = platform == PlatformName::Mac;
    PlatformInfo {
        platform,
        skin: if is_mac && raw.interface_style == InterfaceStyle::Native {
            SkinName::Mac
        } else {
            SkinName::Classic
        },
        os_version: raw.os_version.clone(),
        appearance: if raw.is_dark {
            AppearanceName::Dark
        } else {
            AppearanceName::Light
        },
        // 2. Accent and system colours only exist on macOS; other platforms keep the static tokens.
        accent_color: if is_mac {
            accent_to_hex(raw.accent_color_rgba.as_deref())
        } else {
            None
        },
        reduced_motion: raw.reduced_motion,
        reduced_transparency: raw.reduced_transparency,
        high_contrast: raw.high_contrast,
        window_state,
        system_colors: if is_mac { raw.system_colors.clone() } else { None },
    }
}

/// `#rrggbb` / `#rrggbbaa` → a CSS-style colour string. Alpha stays a real `rgba()` so translucent colours stay translucent.
pub fn hex_to_css_color(hex: &str) -> Option<String> {
    // 1. Optional leading '#', then exactly 6 or 8 hex digits.
    let digits = hex.strip_prefix('#').unwrap_or(hex);
    if !is_rgb_or_rgba_hex(digits) {
        return None;
    }
    let channel = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).ok();
    let (r, g, b) = (channel(0)?, channel(2)?, channel(4)?);
    // 2. No alpha digits: opaque colour.
    if digits.len() == 6 {
        return Some(format!("rgb({r}, {g}, {b})"));
    }
    // 3. Alpha rounded to two decimals; fully opaque collapses to rgb().
    let alpha = (f64::from(channel(6)?) / 255.0 * 100.0).round() / 100.0;
    if alpha >= 1.0 {
        Some(format!("rgb({r}, {g}, {b})"))
    } else {
        Some(format!("rgba({r}, {g}, {b}, {alpha})"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw() -> RawPlatformFacts {
        RawPlatformFacts {
            node_platform: "darwin".into(),
            os_version: "14.5".into(),
            is_dark: true,
            accent_color_rgba: Some("007AFFFF".into()),
            reduced_motion: false,
            reduced_transparency: false,
            high_contrast: false,
            is_full_screen: false,
            is_focused: true,
            system_colors: Some(BTreeMap::from([(
                "--c-label".to_string(),
                "rgba(0,0,0,.85)".to_string(),
            )])),
            interface_style: InterfaceStyle::Native,
        }
    }

    // Ported: $SRC test/domain/platform.test.ts
    #[test]
    fn maps_node_platforms() {
        assert_eq!(to_platform_name("darwin"), PlatformName::Mac);
        assert_eq!(to_platform_name("win32"), PlatformName::Windows);
        assert_eq!(to_platform_name("linux"), PlatformName::Linux);
        assert_eq!(to_platform_name("freebsd"), PlatformName::Linux);
    }

    #[test]
    fn accent_drops_alpha_and_lowercases() {
        assert_eq!(accent_to_hex(Some("007AFFFF")).as_deref(), Some("#007aff"));
        assert_eq!(accent_to_hex(Some("FF9500")).as_deref(), Some("#ff9500"));
    }

    #[test]
    fn accent_rejects_malformed() {
        assert_eq!(accent_to_hex(None), None);
        assert_eq!(accent_to_hex(Some("blue")), None);
    }

    #[test]
    fn reports_macos_appearance_accent_and_colors() {
        let info = to_platform_info(&raw());
        assert_eq!(info.platform, PlatformName::Mac);
        assert_eq!(info.appearance, AppearanceName::Dark);
        assert_eq!(info.accent_color.as_deref(), Some("#007aff"));
        assert_eq!(info.window_state, WindowStateName::Active);
        assert_eq!(
            info.system_colors
                .and_then(|c| c.get("--c-label").cloned())
                .as_deref(),
            Some("rgba(0,0,0,.85)")
        );
    }

    #[test]
    fn full_screen_beats_focus_and_unfocused_is_inactive() {
        let full = RawPlatformFacts {
            is_full_screen: true,
            ..raw()
        };
        assert_eq!(to_platform_info(&full).window_state, WindowStateName::FullScreen);
        let full_unfocused = RawPlatformFacts {
            is_full_screen: true,
            is_focused: false,
            ..raw()
        };
        assert_eq!(
            to_platform_info(&full_unfocused).window_state,
            WindowStateName::FullScreen
        );
        let unfocused = RawPlatformFacts {
            is_focused: false,
            ..raw()
        };
        assert_eq!(
            to_platform_info(&unfocused).window_state,
            WindowStateName::Inactive
        );
    }

    #[test]
    fn mac_skin_only_on_macos_with_native_style() {
        assert_eq!(to_platform_info(&raw()).skin, SkinName::Mac);
        assert_eq!(
            to_platform_info(&RawPlatformFacts {
                interface_style: InterfaceStyle::Classic,
                ..raw()
            })
            .skin,
            SkinName::Classic
        );
        assert_eq!(
            to_platform_info(&RawPlatformFacts {
                node_platform: "win32".into(),
                ..raw()
            })
            .skin,
            SkinName::Classic
        );
    }

    #[test]
    fn mac_only_fields_omitted_elsewhere() {
        let info = to_platform_info(&RawPlatformFacts {
            node_platform: "win32".into(),
            ..raw()
        });
        assert_eq!(info.platform, PlatformName::Windows);
        assert_eq!(info.accent_color, None);
        assert_eq!(info.system_colors, None);
    }

    #[test]
    fn hex_to_css_converts_opaque_and_translucent() {
        assert_eq!(hex_to_css_color("#007aff").as_deref(), Some("rgb(0, 122, 255)"));
        assert_eq!(
            hex_to_css_color("#007aff80").as_deref(),
            Some("rgba(0, 122, 255, 0.5)")
        );
        assert_eq!(hex_to_css_color("#000000ff").as_deref(), Some("rgb(0, 0, 0)"));
    }

    #[test]
    fn hex_to_css_rejects_garbage() {
        assert_eq!(hex_to_css_color("red"), None);
        assert_eq!(hex_to_css_color("#12345"), None);
    }
}
