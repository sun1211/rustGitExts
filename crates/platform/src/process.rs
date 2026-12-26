//! What every process this crate starts needs.

use std::process::Command;

/// Keeps a console program from opening a window of its own. Why: the released app has no console on Windows, so each
/// `git.exe` would flash one. Does nothing elsewhere.
pub(crate) fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// `CREATE_NO_WINDOW` of the Win32 process creation flags.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}
