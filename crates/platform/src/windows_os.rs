//! Windows's `OsIntegration` (P9-01): Explorer, a terminal and the default browser, each started with an argument list and
//! never through `cmd /c`. Ported: `os-integration.ts` (Windows branches). The taskbar has no badge here and the jump list
//! is not built, so those answer [`Unsupported`].

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::native::{OsIntegration, Unsupported};

/// `CREATE_NEW_CONSOLE`: the terminal gets a window of its own although this app has none.
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

/// The OS surfaces of Windows.
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsOsIntegration;

/// `/select,"<path>"`, the raw text Explorer parses itself. `None` for a path that is not absolute or holds a quote.
fn select_argument(path: &Path) -> Option<String> {
    let text = path.to_str()?.replace('/', "\\");
    (path.is_absolute() && !text.contains('"')).then(|| format!("/select,\"{text}\""))
}

/// The programs to try for the terminal named `app`, in order. `None` refuses the name.
fn terminal_candidates(app: &str) -> Option<Vec<(&str, &'static [&'static str])>> {
    let app = app.trim();
    // A relative path would be looked up from wherever the app happens to run; a bare name is searched on PATH.
    let relative_path = app.contains(['/', '\\']) && !Path::new(app).is_absolute();
    if app.is_empty() || app.starts_with('-') || app.chars().any(char::is_control) || relative_path {
        return None;
    }
    // "Terminal" is the setting's default: Windows Terminal, else the command prompt. `-d .` takes the folder from the
    // working directory, because `wt` reads a `;` inside an argument as the start of another command.
    Some(if app == "Terminal" {
        vec![("wt.exe", &["-d", "."]), ("cmd.exe", &[])]
    } else {
        vec![(app, &[])]
    })
}

fn spawn_detached(command: &mut Command) -> bool {
    match command.spawn() {
        Ok(mut child) => {
            // Reaps it when it ends. No thread to do that with: the handle is dropped, which Windows allows.
            let _ = std::thread::Builder::new()
                .name("reap-launched".to_owned())
                .spawn(move || {
                    let _ = child.wait();
                });
            true
        }
        Err(_) => false,
    }
}

impl OsIntegration for WindowsOsIntegration {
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
        let Some(candidates) = terminal_candidates(app_name).filter(|_| directory.is_absolute()) else {
            return Ok(false);
        };
        Ok(candidates.into_iter().any(|(program, args)| {
            let mut command = Command::new(program);
            command
                .args(args)
                .current_dir(directory)
                .creation_flags(CREATE_NEW_CONSOLE);
            spawn_detached(&mut command)
        }))
    }
    fn reveal_in_file_manager(&self, path: &Path) -> Result<(), Unsupported> {
        let argument = select_argument(path).ok_or(Unsupported)?;
        // Explorer exits with 1 even when it worked, so only the start is checked.
        let mut command = Command::new("explorer.exe");
        command.raw_arg(argument);
        spawn_detached(&mut command).then_some(()).ok_or(Unsupported)
    }
    fn open_external(&self, target: &str) -> Result<(), Unsupported> {
        let lower = target.to_ascii_lowercase();
        let is_link = ["http://", "https://", "mailto:"]
            .iter()
            .any(|scheme| lower.starts_with(scheme));
        // A link goes to its protocol handler (Explorer misreads `?` and `=`); a file of the repository to Explorer.
        let mut command = if is_link {
            let mut command = Command::new("rundll32.exe");
            command.args(["url.dll,FileProtocolHandler", target]);
            command
        } else {
            let path = Path::new(target);
            if !path.is_absolute() || target.contains('"') {
                return Err(Unsupported);
            }
            let mut command = Command::new("explorer.exe");
            command.raw_arg(format!("\"{}\"", target.replace('/', "\\")));
            command
        };
        command.stdin(Stdio::null());
        spawn_detached(&mut command).then_some(()).ok_or(Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Spec: Explorer selects the item; it needs backslashes and the quotes around the path only.
    #[test]
    fn explorer_is_asked_to_select_an_absolute_path() {
        assert_eq!(
            select_argument(Path::new("C:/my repo/a,b.txt")).as_deref(),
            Some("/select,\"C:\\my repo\\a,b.txt\"")
        );
        for refused in ["a.txt", "\\rooted\\only", "C:drive-relative", "C:\\a\"b"] {
            assert_eq!(select_argument(Path::new(refused)), None, "{refused}");
        }
    }

    // Spec `terminal.app`: the default finds Windows' own terminals; a name that could be read as an option is refused.
    #[test]
    fn the_default_terminal_falls_back_to_the_command_prompt() {
        let names = |app| {
            terminal_candidates(app).map(|list| list.iter().map(|(p, _)| p.to_string()).collect::<Vec<_>>())
        };
        assert_eq!(names("Terminal").unwrap_or_default(), ["wt.exe", "cmd.exe"]);
        assert_eq!(names(" pwsh.exe ").unwrap_or_default(), ["pwsh.exe"]);
        assert_eq!(
            names("C:\\Tools\\term.exe").unwrap_or_default(),
            ["C:\\Tools\\term.exe"]
        );
        for refused in ["", "  ", "-d", ".\\term.exe", "bin/term", "a\nb"] {
            assert_eq!(names(refused), None, "{refused:?}");
        }
    }
}
