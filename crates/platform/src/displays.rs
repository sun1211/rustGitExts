//! The displays that are there, asked before the window exists (`window-state.ts` `screen.getAllDisplays()`).

/// Each display as `[x, y, width, height]` in the window's own units. Empty on macOS, where the window system brings a window back by
/// itself.
#[cfg(not(any(target_os = "linux", windows)))]
pub fn displays() -> Vec<[f64; 4]> {
    Vec::new()
}

/// Each display as `[x, y, width, height]`. Why: Windows opens a window where it is told, also on a display that is gone.
#[cfg(windows)]
pub fn displays() -> Vec<[f64; 4]> {
    crate::native::windows_displays::display_areas()
}

/// Each display as `[x, y, width, height]` in the window's own units. Empty where they are not known: a Wayland session, which lets no
/// program place its window, or an X server without RandR.
#[cfg(target_os = "linux")]
pub fn displays() -> Vec<[f64; 4]> {
    // Why: under Wayland an X server may be there as well, for older programs; its displays are not the ones the window opens on.
    if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty()) {
        return Vec::new();
    }
    x11_displays().unwrap_or_default()
}

/// The active RandR monitors; any failure is "not known" to the caller, the window still opens.
#[cfg(target_os = "linux")]
fn x11_displays() -> Result<Vec<[f64; 4]>, Box<dyn std::error::Error>> {
    use x11rb::connection::Connection as _;
    use x11rb::protocol::randr::ConnectionExt as _;
    // 1. The monitors of the screen in `$DISPLAY`.
    let (connection, screen) = x11rb::connect(None)?;
    let root = connection.setup().roots.get(screen).ok_or("no such screen")?.root;
    let monitors = connection.randr_get_monitors(root, true)?.reply()?.monitors;
    // 2. X11 counts pixels, the window's place is stored in points: the desktop's own scale is `Xft.dpi` (96 = 100 %).
    let dpi = x11rb::resource_manager::new_from_default(&connection)?
        .get_value::<f64>("Xft.dpi", "")
        .ok()
        .flatten()
        .filter(|dpi| *dpi > 0.0);
    let scale = dpi.unwrap_or(96.0) / 96.0;
    Ok(monitors
        .iter()
        .map(|m| {
            [
                f64::from(m.x) / scale,
                f64::from(m.y) / scale,
                f64::from(m.width) / scale,
                f64::from(m.height) / scale,
            ]
        })
        .collect())
}
