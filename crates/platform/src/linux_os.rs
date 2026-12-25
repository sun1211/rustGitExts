//! Linux's `OsIntegration` (P9-02): the file manager, the terminal and the default applications, each started with an argument list,
//! never a shell string. Ported: `$SRC` `apps/desktop/src/main/service-map.ts` `openTerminalAt` (Linux branch), `showItemInFolder`,
//! `openPath` and `openExternal`. The Dock and the system's recent documents exist on macOS only (`os-integration.ts`): [`Unsupported`].

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::launcher::start_detached;
use crate::native::{OsIntegration, Unsupported};

/// The value of the "Terminal application" setting that means "the system's own" (its default, a macOS name).
const DEFAULT_TERMINAL_SETTING: &str = "Terminal";

/// The OS surfaces of a Linux desktop: the programs it asks (a test gives scripts that record their arguments).
#[derive(Debug, Clone)]
pub struct LinuxOsIntegration {
    /// Opens a file, a folder or a link in its default application.
    opener: PathBuf,
    /// The distribution's default terminal.
    terminal: PathBuf,
    /// Sends one D-Bus call.
    bus: PathBuf,
}

impl Default for LinuxOsIntegration {
    fn default() -> Self {
        Self::with_programs("xdg-open", "x-terminal-emulator", "dbus-send")
    }
}

impl LinuxOsIntegration {
    pub fn with_programs(
        opener: impl Into<PathBuf>,
        terminal: impl Into<PathBuf>,
        bus: impl Into<PathBuf>,
    ) -> Self {
        Self {
            opener: opener.into(),
            terminal: terminal.into(),
            bus: bus.into(),
        }
    }

    /// True when the opener started. It is not waited for: `xdg-open` may stay as long as the application it became.
    fn open(&self, target: &std::ffi::OsStr) -> bool {
        let mut command = quiet(&self.opener);
        command.arg(target);
        start_detached(command)
    }
}

/// `program` without the app's own standard streams.
fn quiet(program: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// The terminal to start: the system's for the setting's default, else the named program. `None` refuses the name.
fn terminal_program(system: &Path, setting: &str) -> Option<PathBuf> {
    let name = setting.trim();
    if name == DEFAULT_TERMINAL_SETTING {
        return Some(system.to_owned());
    }
    // A name on PATH or an absolute path; a relative path would run a program of the open repository.
    let refused = name.is_empty()
        || name.starts_with('-')
        || name.chars().any(char::is_control)
        || (name.contains('/') && !name.starts_with('/'));
    (!refused).then(|| PathBuf::from(name))
}

/// `path` as a `file://` address. Everything but unreserved characters and `/` is escaped: `dbus-send` splits its lists at commas.
fn file_uri(path: &Path) -> String {
    use std::fmt::Write;
    let mut uri = String::from("file://");
    for byte in path.as_os_str().as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(byte) {
            uri.push(char::from(*byte));
        } else {
            // Writing to a String cannot fail.
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

/// The `dbus-send` arguments that ask the desktop's file manager to select `path` (freedesktop `FileManager1.ShowItems`).
fn show_items_args(path: &Path) -> Vec<OsString> {
    vec![
        "--session".into(),
        // Waits for the answer, so a desktop without this service is noticed.
        "--print-reply".into(),
        "--dest=org.freedesktop.FileManager1".into(),
        "/org/freedesktop/FileManager1".into(),
        "org.freedesktop.FileManager1.ShowItems".into(),
        format!("array:string:{}", file_uri(path)).into(),
        // The start-up id: none.
        "string:".into(),
    ]
}

impl OsIntegration for LinuxOsIntegration {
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
    fn open_in_terminal(&self, app_name: &str, directory: &Path) -> Result<bool, Unsupported> {
        // The folder is the terminal's working directory; no argument, as terminals do not agree on one.
        if !directory.is_absolute() {
            return Ok(false);
        }
        Ok(terminal_program(&self.terminal, app_name).is_some_and(|program| {
            let mut command = quiet(&program);
            command.current_dir(directory);
            start_detached(command)
        }))
    }
    fn reveal_in_file_manager(&self, path: &Path) -> Result<(), Unsupported> {
        if !path.is_absolute() {
            return Err(Unsupported);
        }
        // 1. The file manager selects the item.
        let shown = quiet(&self.bus)
            .args(show_items_args(path))
            .status()
            .is_ok_and(|status| status.success());
        // 2. A desktop without that service opens the folder that holds the item (Electron's own fallback).
        let folder = path.parent().unwrap_or(path);
        if shown || self.open(folder.as_os_str()) {
            Ok(())
        } else {
            Err(Unsupported)
        }
    }
    fn open_external(&self, url: &str) -> Result<(), Unsupported> {
        // The command already allows only web and mail links and files; an option-like value is refused here too.
        if !url.is_empty() && !url.starts_with('-') && self.open(url.as_ref()) {
            Ok(())
        } else {
            Err(Unsupported)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Spec P9-02 "terminal from settings"; the setting's default is a macOS application name.
    #[test]
    fn the_default_setting_is_the_systems_terminal_and_a_name_is_that_program() {
        let system = Path::new("x-terminal-emulator");
        let program = |setting: &str| terminal_program(system, setting);
        assert_eq!(program("Terminal"), Some("x-terminal-emulator".into()));
        assert_eq!(program(" konsole "), Some("konsole".into()));
        assert_eq!(program("/usr/bin/xterm"), Some("/usr/bin/xterm".into()));
        for refused in ["", "-e", "bin/evil", "./evil", "a\nb"] {
            assert_eq!(program(refused), None, "{refused:?}");
        }
    }

    // RFC 8089 / 3986; a comma would end the item in `dbus-send`'s list syntax.
    #[test]
    fn a_path_becomes_an_escaped_file_address() {
        assert_eq!(file_uri(Path::new("/a/b-1.txt")), "file:///a/b-1.txt");
        assert_eq!(
            file_uri(Path::new("/a b,c/%é#")),
            "file:///a%20b%2Cc/%25%C3%A9%23"
        );
    }
}
