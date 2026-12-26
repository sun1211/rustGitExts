//! `Launcher` (`$SRC` `ProcessLauncher`): starts the external tools the user configured: difftool, mergetool, editor,
//! gitk, git-gui, terminal and user scripts. Always a plain command with argv, never a shell.
//!
//! Ported: `$SRC` `packages/node/src/node-process-launcher.ts`. A script is run attached, because `Before*` events
//! cancel on a non-zero exit and it finishes on its own; every other tool is long-lived (an editor, a terminal), so it is
//! started detached and the app does not wait for it. The `file-manager` and `browser` kinds belong to
//! `OsIntegration` (the OS opens them), not to this launcher.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;

/// What is being launched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LaunchKind {
    /// External diff tool.
    Difftool,
    /// External merge tool.
    Mergetool,
    /// Text editor.
    Editor,
    /// `gitk`.
    Gitk,
    /// `git gui`.
    GitGui,
    /// A terminal window.
    Terminal,
    /// A user script; run attached and its exit code returned.
    Script,
}

/// Every kind this launcher handles.
pub const SUPPORTED_KINDS: [LaunchKind; 7] = [
    LaunchKind::Difftool,
    LaunchKind::Mergetool,
    LaunchKind::Editor,
    LaunchKind::Gitk,
    LaunchKind::GitGui,
    LaunchKind::Terminal,
    LaunchKind::Script,
];

/// One launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchRequest {
    /// What it is.
    pub kind: LaunchKind,
    /// Program to run.
    pub command: String,
    /// Arguments, passed as argv (no shell).
    pub args: Vec<String>,
    /// Working directory.
    pub cwd: Option<PathBuf>,
}

/// What a launch tells the caller: the exit code of a script, `None` for a detached tool or when the program could not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaunchResult {
    /// The exit code, when there is one (a signal-killed script has none).
    pub exit_code: Option<i32>,
}

/// Starts external programs.
pub trait Launcher: Send + Sync {
    /// The kinds it can start.
    fn supports(&self, kind: LaunchKind) -> bool;
    /// Starts the program; never fails (a program that cannot start gives `exit_code: None`).
    fn launch(&self, request: &LaunchRequest) -> LaunchResult;
}

/// The production launcher over `std::process`.
#[derive(Debug, Default, Clone, Copy)]
pub struct StdLauncher;

fn command_for(request: &LaunchRequest) -> Command {
    let mut command = Command::new(&request.command);
    command
        .args(&request.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(cwd) = &request.cwd {
        command.current_dir(cwd);
    }
    command
}

impl Launcher for StdLauncher {
    fn supports(&self, kind: LaunchKind) -> bool {
        SUPPORTED_KINDS.contains(&kind)
    }

    fn launch(&self, request: &LaunchRequest) -> LaunchResult {
        let mut command = command_for(request);
        // A terminal is the one thing whose window is the point.
        if request.kind != LaunchKind::Terminal {
            crate::process::hide_console(&mut command);
        }
        // 1. Scripts: attached, and the exit code is the result.
        if request.kind == LaunchKind::Script {
            return LaunchResult {
                exit_code: command.status().ok().and_then(|s| s.code()),
            };
        }
        // 2. Tools: start and let go; a program that cannot start looks the same to the caller.
        start_detached(command);
        LaunchResult { exit_code: None }
    }
}

/// Starts `command` and lets it go; false when it cannot start. A new process group keeps Ctrl+C in a terminal that started the app from
/// killing it.
pub(crate) fn start_detached(mut command: Command) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    match command.spawn() {
        Ok(child) => {
            reap_in_background(child);
            true
        }
        Err(_) => false,
    }
}

/// A finished child stays a zombie until waited for; a thread waits so a long-running app does not collect them.
fn reap_in_background(mut child: Child) {
    thread::spawn(move || {
        let _ = child.wait();
    });
}
