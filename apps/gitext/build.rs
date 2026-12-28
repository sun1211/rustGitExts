//! Puts the app's icon into `gitext.exe` on Windows; does nothing for the other systems.
//!
//! Why: the icon given to the window at run time belongs to that window only. Task Manager, Explorer and a pinned taskbar button read
//!      the icon from the program file. The resource file is written here because MSVC's linker takes it as it is: no resource
//!      compiler and no extra crate is needed.

use std::error::Error;
use std::path::PathBuf;

/// The icon in the sizes Windows asks for, made from `app-icon.png`: make it again when that picture changes.
const ICON: &str = "assets/app-icon.ico";
/// Resource types of the Windows API: one picture (`RT_ICON`), and the list of an icon's pictures (`RT_GROUP_ICON`).
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
/// Sizes in an `.ico` file: its header, and one entry of its list of pictures.
const HEADER: usize = 6;
const ENTRY: usize = 16;

fn main() -> Result<(), Box<dyn Error>> {
    // 1. Run again only when the icon or this script changes.
    println!("cargo:rerun-if-changed={ICON}");
    println!("cargo:rerun-if-changed=build.rs");
    // 2. The target decides, not the machine that builds. Only MSVC's linker takes a `.res` file.
    if std::env::var("CARGO_CFG_TARGET_OS")? != "windows" || std::env::var("CARGO_CFG_TARGET_ENV")? != "msvc"
    {
        return Ok(());
    }
    // 3. Write the resource file and hand it to the linker, for the program only (not for the tests).
    let out = PathBuf::from(std::env::var("OUT_DIR")?).join("app-icon.res");
    std::fs::write(
        &out,
        icon_resources(&std::fs::read(ICON)?).ok_or("app-icon.ico is damaged")?,
    )?;
    println!("cargo:rustc-link-arg-bins={}", out.display());
    Ok(())
}

/// The `.res` file for an `.ico` file; `None` when the `.ico` is cut short.
fn icon_resources(ico: &[u8]) -> Option<Vec<u8>> {
    // 1. A 32-bit resource file starts with one empty resource.
    let mut res = Vec::new();
    push_resource(&mut res, 0, 0, &[])?;
    // 2. Each picture is a resource of its own, numbered from 1. The list keeps an entry's first 12 bytes (size, colours, length);
    //    the place in the file, which comes after them, becomes the picture's number.
    let mut group = ico.get(..HEADER)?.to_vec();
    let count = u16::from_le_bytes(ico.get(4..6)?.try_into().ok()?);
    for index in 0..count {
        let start = HEADER + usize::from(index) * ENTRY;
        let entry = ico.get(start..start + ENTRY)?;
        let length = u32::from_le_bytes(entry.get(8..12)?.try_into().ok()?) as usize;
        let offset = u32::from_le_bytes(entry.get(12..16)?.try_into().ok()?) as usize;
        push_resource(
            &mut res,
            RT_ICON,
            index + 1,
            ico.get(offset..offset.checked_add(length)?)?,
        )?;
        group.extend_from_slice(entry.get(..12)?);
        group.extend_from_slice(&(index + 1).to_le_bytes());
    }
    // 3. The list. Windows shows the program's first icon group, and this is the only one.
    push_resource(&mut res, RT_GROUP_ICON, 1, &group)?;
    Some(res)
}

/// Adds one resource (`RESOURCEHEADER`, then the data).
fn push_resource(res: &mut Vec<u8>, kind: u16, name: u16, data: &[u8]) -> Option<()> {
    // 1. The length of the data and of this header.
    res.extend_from_slice(&u32::try_from(data.len()).ok()?.to_le_bytes());
    res.extend_from_slice(&32u32.to_le_bytes());
    // 2. Type and name; 0xFFFF says that a number follows, not a text.
    for id in [kind, name] {
        res.extend_from_slice(&0xFFFFu16.to_le_bytes());
        res.extend_from_slice(&id.to_le_bytes());
    }
    // 3. Data version, memory flags, language (neutral), version and characteristics: none is used.
    res.extend_from_slice(&[0; 16]);
    // 4. The data, filled up to a multiple of 4 bytes, where the next resource must start.
    res.extend_from_slice(data);
    res.resize(res.len().next_multiple_of(4), 0);
    Some(())
}
