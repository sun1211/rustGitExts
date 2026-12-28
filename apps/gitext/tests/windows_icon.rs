//! Regression: Task Manager and the taskbar showed Windows' blank program icon, because `gitext.exe` had no icon of its own.
#![cfg(all(target_os = "windows", target_env = "msvc"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

/// `RT_GROUP_ICON` data made from the `.ico`: its header, then each entry with the picture's number in place of its file offset.
fn icon_group(ico: &[u8]) -> Vec<u8> {
    let mut group = ico[..6].to_vec();
    for (index, entry) in ico[6..].chunks(16).take(usize::from(ico[4])).enumerate() {
        group.extend_from_slice(&entry[..12]);
        group.extend_from_slice(&(index as u16 + 1).to_le_bytes());
    }
    group
}

#[test]
fn the_program_file_holds_the_app_icon() {
    // 1. The list of the icon's pictures is in no other place than the resources: the app itself reads the PNG.
    let group = icon_group(include_bytes!("../assets/app-icon.ico"));
    let exe = std::fs::read(env!("CARGO_BIN_EXE_gitext")).unwrap();
    // 2. Without it Windows shows its blank program icon.
    assert!(
        exe.windows(group.len()).any(|bytes| bytes == group),
        "gitext.exe holds no icon group"
    );
}
