//! Scripts that stand in for other programs: hooks, helpers, editors.
use std::path::Path;
use std::process::Command;

/// Writes an executable script.
///
/// Why a shell writes it: a file this process has open for writing is inherited for a moment by every program another test starts, and
/// Linux refuses to run a file that is open for writing ("text file busy").
pub fn write_program(file: &Path, text: impl AsRef<str>) {
    // Windows has no execute bits and `sh` need not be on the PATH; Git for Windows' own `sh` reads the `#!` line.
    if cfg!(windows) {
        let written = std::fs::write(file, text.as_ref());
        assert!(written.is_ok(), "{}: {written:?}", file.display());
        return;
    }
    let written = Command::new("sh")
        .args(["-c", "printf %s \"$1\" > \"$2\" && chmod 755 \"$2\"", "sh"])
        .arg(text.as_ref())
        .arg(file)
        .status();
    assert!(
        written.as_ref().is_ok_and(|status| status.success()),
        "{}: {written:?}",
        file.display()
    );
}
