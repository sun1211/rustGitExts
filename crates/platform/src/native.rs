//! The OS-native surfaces: dialogs, OS integration (dock, recent documents, terminals), the native menu and the system
//! colors. ARCHITECTURE 7.4 and P2-10: the real implementations are macOS (`muda`, `rfd`, `objc2`) and arrive with the
//! macOS stages; Windows and Linux return [`Unsupported`] until P9, and callers must treat that as "this OS has no such
//! feature" (hide the entry), never as a failure.
//!
//! Ported (interfaces only): `$SRC` `apps/desktop/src/main/{platform-service,os-integration,native-menu,system-colors}.ts`.

// Why: the tracer reads the call stack with functions of the Mac's own libraries.
#[cfg(all(feature = "alloc-trace", target_os = "macos"))]
pub mod alloc_trace;

/// Ending a git call together with everything it started.
#[cfg(windows)]
pub(crate) mod windows_job;

/// The connected displays.
#[cfg(windows)]
pub mod windows_displays;

/// The bytes in use, for tests that hold a memory budget.
#[cfg(feature = "alloc-trace")]
pub mod alloc_count;

/// The Dock icon, the window's document state and Quick Look of a Mac.
#[cfg(target_os = "macos")]
pub mod mac_app;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The OS has no implementation of this feature (yet).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not supported on this platform")]
pub struct Unsupported;

/// Native file and message dialogs.
pub trait Dialogs: Send + Sync {
    /// Asks for a folder; `Ok(None)` when the user cancelled.
    fn pick_folder(&self, title: &str) -> Result<Option<PathBuf>, Unsupported>;
    /// Asks for an existing file; `Ok(None)` when the user cancelled.
    fn pick_file(&self, title: &str) -> Result<Option<PathBuf>, Unsupported>;
    /// Asks where to save; `Ok(None)` when the user cancelled.
    fn save_file(&self, title: &str, suggested_name: &str) -> Result<Option<PathBuf>, Unsupported>;
    /// Asks a yes/no question; `Ok(true)` for yes.
    fn confirm(&self, title: &str, message: &str) -> Result<bool, Unsupported>;
}

/// Dock, recent documents, terminals and the file manager.
pub trait OsIntegration: Send + Sync {
    /// Adds a repository to the OS "recent documents" list.
    fn add_recent_document(&self, path: &Path) -> Result<(), Unsupported>;
    /// Clears that list.
    fn clear_recent_documents(&self) -> Result<(), Unsupported>;
    /// Sets the dock badge text (empty clears it).
    fn set_dock_badge(&self, text: &str) -> Result<(), Unsupported>;
    /// Bounces the dock icon once.
    fn bounce_dock(&self) -> Result<(), Unsupported>;
    /// Opens the folder in the named terminal application; `Ok(false)` when it could not be opened.
    fn open_in_terminal(&self, app_name: &str, directory: &Path) -> Result<bool, Unsupported>;
    /// Shows the path in the file manager (Finder, Explorer).
    fn reveal_in_file_manager(&self, path: &Path) -> Result<(), Unsupported>;
    /// Opens a URL in the default browser.
    fn open_external(&self, url: &str) -> Result<(), Unsupported>;
}

/// One entry of the native menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeMenuItem {
    /// A command; `id` comes back through the menu callback.
    Command {
        /// Command id.
        id: String,
        /// Label shown.
        label: String,
        /// Accelerator such as `CmdOrCtrl+O`, if any.
        accelerator: Option<String>,
        /// Greyed out when false.
        enabled: bool,
    },
    /// A submenu.
    Submenu {
        /// Label shown.
        label: String,
        /// Entries.
        items: Vec<NativeMenuItem>,
    },
    /// A divider line.
    Separator,
}

/// Called with the id of the chosen command.
pub type OnMenuCommand = std::sync::Arc<dyn Fn(&str) + Send + Sync>;

/// The application menu bar (macOS) built from the menu model.
pub trait NativeMenu: Send + Sync {
    /// Replaces the menu bar; chosen commands are reported through `on_command`.
    fn install(&self, menus: &[NativeMenuItem], on_command: OnMenuCommand) -> Result<(), Unsupported>;
}

/// The macOS semantic colors the design system has no value for, as CSS custom properties.
pub trait SystemColors: Send + Sync {
    /// `include_semantic` is false when the app forces light or dark against the system setting. An OS without the
    /// colors answers an empty map, and the UI falls back to its static tokens (this is not an error).
    fn read(&self, include_semantic: bool) -> BTreeMap<String, String>;
}

/// The implementation for an OS that has none of these (Windows and Linux until P9).
#[derive(Debug, Default, Clone, Copy)]
pub struct UnsupportedPlatform;

impl Dialogs for UnsupportedPlatform {
    fn pick_folder(&self, _title: &str) -> Result<Option<PathBuf>, Unsupported> {
        Err(Unsupported)
    }
    fn pick_file(&self, _title: &str) -> Result<Option<PathBuf>, Unsupported> {
        Err(Unsupported)
    }
    fn save_file(&self, _title: &str, _suggested_name: &str) -> Result<Option<PathBuf>, Unsupported> {
        Err(Unsupported)
    }
    fn confirm(&self, _title: &str, _message: &str) -> Result<bool, Unsupported> {
        Err(Unsupported)
    }
}

impl OsIntegration for UnsupportedPlatform {
    fn add_recent_document(&self, _path: &Path) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
    fn clear_recent_documents(&self) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
    fn set_dock_badge(&self, _text: &str) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
    fn bounce_dock(&self) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
    fn open_in_terminal(&self, _app_name: &str, _directory: &Path) -> Result<bool, Unsupported> {
        Err(Unsupported)
    }
    fn reveal_in_file_manager(&self, _path: &Path) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
    fn open_external(&self, _url: &str) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
}

impl NativeMenu for UnsupportedPlatform {
    fn install(&self, _menus: &[NativeMenuItem], _on_command: OnMenuCommand) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
}

impl SystemColors for UnsupportedPlatform {
    fn read(&self, _include_semantic: bool) -> BTreeMap<String, String> {
        BTreeMap::new()
    }
}
