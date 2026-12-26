//! The connected displays, so a window is not opened where no display is (macOS does this itself; Windows does not).

#![allow(unsafe_code)]

use windows_sys::Win32::Foundation::{LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO};

/// The usable area of every display as `[x, y, width, height]`, empty when the system does not say.
///
/// Call it before the window system is set up: a process that has not declared itself DPI aware yet gets the numbers in scaled
/// units, which are the points a window's saved place is in.
pub fn display_areas() -> Vec<[f64; 4]> {
    unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> i32 {
        // SAFETY: all-zero is a valid MONITORINFO; `cbSize` is set before the call.
        let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        // SAFETY: `monitor` is the handle the system passed in, `info` is writable and carries its size.
        if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
            let r = info.rcWork;
            // SAFETY: `list` is the address of the vector below, which outlives the enumeration and is not used meanwhile.
            let areas = unsafe { &mut *(list as *mut Vec<[f64; 4]>) };
            areas.push([r.left, r.top, r.right - r.left, r.bottom - r.top].map(f64::from));
        }
        // Keep enumerating.
        1
    }
    let mut areas: Vec<[f64; 4]> = Vec::new();
    // SAFETY: no clipping (null device context and rectangle); the callback only uses the vector whose address it is given.
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(add),
            std::ptr::addr_of_mut!(areas) as LPARAM,
        );
    }
    areas
}
