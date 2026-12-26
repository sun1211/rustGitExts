//! Saving a file must not change who may read or run it.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::os::unix::fs::PermissionsExt;

/// Bug: the new content went into a fresh file that replaced the old one, so saving a script in the app removed its executable bit (and a
/// private file became readable by others).
#[test]
fn an_atomic_write_keeps_the_mode_of_the_file_it_replaces() {
    let dir = std::env::temp_dir().join(format!("gx-mode-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("file");
    for mode in [0o755, 0o600, 0o444] {
        let _ = std::fs::remove_file(&file);
        std::fs::write(&file, "old").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
        gx_platform::write_atomic(&file, b"new").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o7777,
            mode
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
