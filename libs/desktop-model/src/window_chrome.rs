//! Window options and window-state persistence as pure functions, so the rules (which window style on which platform,
//! where a saved window may reappear) are unit-tested without a window system.

use gx_git_model::PlatformName;
use gx_settings_model::InterfaceStyle;
use serde::Serialize;
use serde_json::Value;

/// How the title bar is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TitleBarStyle {
    Default,
    HiddenInset,
}

/// Position of the macOS traffic lights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct TrafficLightPosition {
    pub x: i32,
    pub y: i32,
}

/// Window options that depend on platform and style.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowChrome {
    pub title_bar_style: TitleBarStyle,
    pub traffic_light_position: Option<TrafficLightPosition>,
    /// `Some("sidebar")` for the vibrant main window.
    pub vibrancy: Option<&'static str>,
    /// `Some("followWindow")` with vibrancy.
    pub visual_effect_state: Option<&'static str>,
    pub background_color: &'static str,
    pub min_width: u32,
    pub min_height: u32,
    /// Show the window only after the first paint (avoids a white flash in dark mode).
    pub show_when_ready: bool,
}

/// Height of the unified toolbar the traffic lights sit in.
pub const MAC_TOOLBAR_HEIGHT: u32 = 52;
/// Traffic lights of the main window.
pub const MAC_TRAFFIC_LIGHT_POSITION: TrafficLightPosition = TrafficLightPosition { x: 16, y: 18 };
/// Traffic lights of a utility window's own slim title bar.
pub const UTILITY_TRAFFIC_LIGHT_POSITION: TrafficLightPosition = TrafficLightPosition { x: 12, y: 10 };

const LIGHT_BACKGROUND: &str = "#ffffff";
const DARK_BACKGROUND: &str = "#1e1e1e";

/// The solid background for the appearance.
fn solid_background(is_dark: bool) -> &'static str {
    if is_dark {
        DARK_BACKGROUND
    } else {
        LIGHT_BACKGROUND
    }
}

/// Chrome of the main window.
pub fn window_chrome(platform: PlatformName, style: InterfaceStyle, is_dark: bool) -> WindowChrome {
    // 1. Only the native style on a Mac gets the inset title bar and vibrancy
    if platform == PlatformName::Mac && style == InterfaceStyle::Native {
        return WindowChrome {
            title_bar_style: TitleBarStyle::HiddenInset,
            traffic_light_position: Some(MAC_TRAFFIC_LIGHT_POSITION),
            vibrancy: Some("sidebar"),
            visual_effect_state: Some("followWindow"),
            // Fully transparent so the sidebar's vibrancy shows through; every other surface paints its own background
            background_color: "#00000000",
            min_width: 900,
            min_height: 560,
            show_when_ready: true,
        };
    }
    // 2. Everything else: the default frame on a solid background
    WindowChrome {
        title_bar_style: TitleBarStyle::Default,
        traffic_light_position: None,
        vibrancy: None,
        visual_effect_state: None,
        background_color: solid_background(is_dark),
        min_width: 640,
        min_height: 400,
        show_when_ready: true,
    }
}

/// Chrome for About / Changelog / Command log: real separate windows with their own traffic-light gutter. Only
/// meaningful on a Mac's native style; other platforms get a plain default-framed window.
pub fn utility_window_chrome(platform: PlatformName, style: InterfaceStyle, is_dark: bool) -> WindowChrome {
    let native_mac = platform == PlatformName::Mac && style == InterfaceStyle::Native;
    WindowChrome {
        title_bar_style: if native_mac {
            TitleBarStyle::HiddenInset
        } else {
            TitleBarStyle::Default
        },
        traffic_light_position: native_mac.then_some(UTILITY_TRAFFIC_LIGHT_POSITION),
        vibrancy: None,
        visual_effect_state: None,
        background_color: solid_background(is_dark),
        min_width: 260,
        min_height: 200,
        show_when_ready: true,
    }
}

/// A window position and size as stored. Numbers are JSON numbers (kept as `f64`, like JavaScript).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedWindowState {
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub width: f64,
    pub height: f64,
    pub is_maximized: bool,
    pub is_full_screen: bool,
}

/// A display's usable area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayArea {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Bounds to open a window with; no position means "let the OS center it".
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct WindowBounds {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    pub width: f64,
    pub height: f64,
}

/// Size of a window with no saved state.
pub const DEFAULT_WINDOW_SIZE: (f64, f64) = (1280.0, 800.0);

/// Reads a stored window state; garbage or a window smaller than 200 x 200 gives `None`.
pub fn decode_window_state(json: Option<&str>) -> Option<SavedWindowState> {
    // 1. Missing or malformed storage
    let value: Value = serde_json::from_str(json?).ok()?;
    let object = value.as_object()?;
    // 2. Width and height must be numbers of at least 200
    let width = object.get("width")?.as_f64()?;
    let height = object.get("height")?.as_f64()?;
    if width < 200.0 || height < 200.0 {
        return None;
    }
    // 3. Position only when numeric; flags only when exactly `true`
    Some(SavedWindowState {
        x: object.get("x").and_then(Value::as_f64),
        y: object.get("y").and_then(Value::as_f64),
        width,
        height,
        is_maximized: object.get("isMaximized") == Some(&Value::Bool(true)),
        is_full_screen: object.get("isFullScreen") == Some(&Value::Bool(true)),
    })
}

/// Area of the overlap of two rectangles (0 when they only touch or miss).
fn intersection_area(a: DisplayArea, b: DisplayArea) -> f64 {
    let width = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
    let height = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
    if width > 0.0 && height > 0.0 {
        width * height
    } else {
        0.0
    }
}

/// The bounds to open the window with. A saved position that is no longer (mostly) on any display (an unplugged
/// monitor, a changed resolution) is dropped so the OS centers the window; the size is clamped to the largest display.
pub fn fit_window_state(saved: Option<SavedWindowState>, displays: &[DisplayArea]) -> WindowBounds {
    // 1. The largest display by area (the first one wins a tie)
    let largest = displays
        .iter()
        .copied()
        .fold(None::<DisplayArea>, |best, display| match best {
            Some(current) if display.width * display.height <= current.width * current.height => {
                Some(current)
            }
            _ => Some(display),
        });
    // 2. Nothing saved: the default size, centered by the OS
    let Some(saved) = saved else {
        return WindowBounds {
            x: None,
            y: None,
            width: DEFAULT_WINDOW_SIZE.0,
            height: DEFAULT_WINDOW_SIZE.1,
        };
    };
    // 3. Clamp the size to the largest display (unchanged when there are no displays)
    let width = largest.map_or(saved.width, |display| saved.width.min(display.width));
    let height = largest.map_or(saved.height, |display| saved.height.min(display.height));
    // 4. Without a full position the OS places the window
    let (Some(x), Some(y)) = (saved.x, saved.y) else {
        return WindowBounds {
            x: None,
            y: None,
            width,
            height,
        };
    };
    // 5. "Visible enough" = at least a third of the window is on some display
    let window = DisplayArea { x, y, width, height };
    let visible = displays
        .iter()
        .any(|display| intersection_area(window, *display) >= (width * height) / 3.0);
    if visible {
        WindowBounds {
            x: Some(x),
            y: Some(y),
            width,
            height,
        }
    } else {
        WindowBounds {
            x: None,
            y: None,
            width,
            height,
        }
    }
}
