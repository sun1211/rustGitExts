//! `Paths` (ARCHITECTURE 7.4 and section 13): where the app keeps its files.
//!
//! The data folder is `dirs::config_dir()/GitExt`, the same place Electron's `userData` is for `productName: GitExt`
//! (`~/Library/Application Support/GitExt`, `%APPDATA%\GitExt`, `~/.config/GitExt`), so v1.2 files are found as they are.

use std::path::{Path, PathBuf};

/// The product folder name, fixed by the v1.2 contract.
pub const APP_FOLDER: &str = "GitExt";

/// File names inside the data folder (v1.2 contract, ARCHITECTURE section 13).
pub const SETTINGS_FILE: &str = "settings.json";
/// Recent / favourite repositories and categories.
pub const REPOSITORIES_FILE: &str = "repositories.json";
/// User scripts.
pub const SCRIPTS_FILE: &str = "scripts.json";
/// Hotkey overrides.
pub const HOTKEYS_FILE: &str = "hotkeys.json";
/// What the screens remember between runs (ticked options, histories): new in the native app, the original keeps it in `localStorage`.
pub const UI_FILE: &str = "ui.json";
/// Window bounds.
pub const WINDOW_STATE_FILE: &str = "window-state.json";
/// The JSON-lines application log.
pub const LOG_FILE: &str = "gitext.log";

/// True inside the Windows Subsystem for Linux, where file notifications are unreliable: its kernel release names Microsoft.
pub fn is_wsl() -> bool {
    std::fs::read_to_string("/proc/sys/kernel/osrelease").is_ok_and(|release| is_wsl_release(&release))
}

/// `5.15.90.1-microsoft-standard-WSL2` (version 2) or `4.4.0-19041-Microsoft` (version 1).
fn is_wsl_release(release: &str) -> bool {
    release.to_ascii_lowercase().contains("microsoft")
}

/// Resolved locations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    data_dir: PathBuf,
}

impl Paths {
    /// Paths under an explicit config folder (tests and `--user-data-dir` style overrides).
    pub fn under(config_dir: &Path) -> Self {
        Self {
            data_dir: config_dir.join(APP_FOLDER),
        }
    }

    /// The OS config folder, or `None` when the platform reports none (no home directory).
    pub fn system() -> Option<Self> {
        dirs::config_dir().map(|dir| Self::under(&dir))
    }

    /// The data folder.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// `settings.json`.
    pub fn settings_file(&self) -> PathBuf {
        self.data_dir.join(SETTINGS_FILE)
    }

    /// `repositories.json`.
    pub fn repositories_file(&self) -> PathBuf {
        self.data_dir.join(REPOSITORIES_FILE)
    }

    /// `scripts.json`.
    pub fn scripts_file(&self) -> PathBuf {
        self.data_dir.join(SCRIPTS_FILE)
    }

    /// `hotkeys.json`.
    pub fn hotkeys_file(&self) -> PathBuf {
        self.data_dir.join(HOTKEYS_FILE)
    }

    /// `ui.json`.
    pub fn ui_file(&self) -> PathBuf {
        self.data_dir.join(UI_FILE)
    }

    /// `window-state.json`.
    pub fn window_state_file(&self) -> PathBuf {
        self.data_dir.join(WINDOW_STATE_FILE)
    }

    /// The log file.
    pub fn log_file(&self) -> PathBuf {
        self.data_dir.join(LOG_FILE)
    }

    /// The OS temporary folder.
    pub fn temp_dir() -> PathBuf {
        std::env::temp_dir()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The release strings Microsoft's kernels report, and those of ordinary ones.
    #[test]
    fn only_microsofts_kernels_are_wsl() {
        for wsl in ["5.15.90.1-microsoft-standard-WSL2\n", "4.4.0-19041-Microsoft"] {
            assert!(is_wsl_release(wsl), "{wsl}");
        }
        for other in ["", "6.8.0-45-generic", "6.10.4-arch1-1"] {
            assert!(!is_wsl_release(other), "{other}");
        }
    }
}
