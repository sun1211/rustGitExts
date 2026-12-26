//! macOS's `OsIntegration` (P7-14): Finder, the terminal application and the default browser, all through `/usr/bin/open` with an
//! argument list, never a shell string. Ported: `buildOpenInTerminalArgs` and `os-integration.ts`. The Dock badge
//! belongs to the main thread and is set by `native::mac_app`; here it, the bounce and the system's recent documents answer [`Unsupported`].

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::native::{OsIntegration, Unsupported};

/// The OS surfaces of a Mac.
#[derive(Debug, Clone)]
pub struct MacOsIntegration {
    /// The program that opens things (`/usr/bin/open`; a test gives a script that records its arguments).
    opener: PathBuf,
}

impl Default for MacOsIntegration {
    fn default() -> Self {
        Self::with_opener("/usr/bin/open")
    }
}

impl MacOsIntegration {
    pub fn with_opener(opener: impl Into<PathBuf>) -> Self {
        Self {
            opener: opener.into(),
        }
    }

    /// True when the opener ran and said it opened it.
    fn open(&self, args: &[OsString]) -> bool {
        Command::new(&self.opener)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }
}

/// `open -a <App> <dir>`; `app_name` is an application name (`iTerm`) or an absolute `.app` path. `None` refuses the request.
pub fn terminal_args(app_name: &str, directory: &Path) -> Option<Vec<OsString>> {
    let app = app_name.trim();
    // Option-like and control characters would change what `open` does; a path must name an application, not any program.
    let refused = app.is_empty()
        || app.starts_with('-')
        || app.chars().any(char::is_control)
        || (app.starts_with('/') && !app.ends_with(".app"))
        || !directory.is_absolute();
    (!refused).then(|| vec!["-a".into(), app.into(), directory.as_os_str().to_owned()])
}

impl OsIntegration for MacOsIntegration {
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
        Ok(terminal_args(app_name, directory).is_some_and(|args| self.open(&args)))
    }
    fn reveal_in_file_manager(&self, path: &Path) -> Result<(), Unsupported> {
        // `-R` selects the item in Finder instead of opening it.
        if path.is_absolute() && self.open(&["-R".into(), path.as_os_str().to_owned()]) {
            Ok(())
        } else {
            Err(Unsupported)
        }
    }
    fn open_external(&self, url: &str) -> Result<(), Unsupported> {
        // The command already allows only web and mail links; an option-like value is refused here too.
        if !url.starts_with('-') && self.open(&[url.into()]) {
            Ok(())
        } else {
            Err(Unsupported)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Spec `buildOpenInTerminalArgs` (os-integration.test.ts).
    #[cfg(unix)] // a Mac path is not absolute on Windows
    #[test]
    fn the_terminal_arguments_refuse_what_is_not_an_application() {
        let args = |app: &str, dir: &str| terminal_args(app, Path::new(dir));
        assert_eq!(
            args("iTerm", "/Users/me/my repo"),
            Some(vec!["-a".into(), "iTerm".into(), "/Users/me/my repo".into()])
        );
        assert!(args("/Applications/Warp.app", "/tmp/x").is_some());
        for (app, dir) in [
            ("-n", "/tmp/x"),
            ("/bin/sh", "/tmp/x"),
            ("", "/tmp/x"),
            ("iTerm", "x"),
        ] {
            assert_eq!(args(app, dir), None, "{app} {dir}");
        }
    }
}
