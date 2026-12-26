//! Test support: real temporary repositories built from recipes, and git runners for tests.
//! Ported: $SRC apps/desktop/e2e/support/harness.ts (`makeRepo`, `commitFile`) and
//! packages/core/src/testing/fakes.ts (`FakeGitRunner`).

mod fake_runner;
mod git_http_server;
mod kernel;
mod process_runner;
mod temp_repo;

pub use fake_runner::{FakeGitRunner, FakeResult};
pub use git_http_server::GitHttpServer;
pub use kernel::{FakeClock, RecordingRunner, TestKernel, TestKernelBuilder};
pub use process_runner::ProcessGitRunner;
pub use temp_repo::{parse_recipe, RecipeError, RecipeStep, TempRepo};

/// Marks a script a test wrote as runnable. Why: Unix needs the execute bits; Windows has none, and Git for Windows runs
/// hooks and helpers through its own `sh`, which reads the `#!` line.
pub fn make_executable(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
    }
    #[cfg(not(unix))]
    {
        std::fs::metadata(path).map(|_| ())
    }
}

/// A symbolic link to a file. Why: each OS has its own call; Windows allows it only in Developer Mode or elevated.
pub fn symlink_file(target: &std::path::Path, link: &std::path::Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target, link)
    }
}

/// Clears a read-only mark, so a test can change the file's time. Why: git writes its commit-graph read-only, which
/// Windows enforces on any open for writing.
pub fn make_writable(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        let mut permissions = std::fs::metadata(path)?.permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        std::fs::set_permissions(path, permissions)
    }
    #[cfg(not(windows))]
    {
        std::fs::metadata(path).map(|_| ())
    }
}

/// Whether some process's command line holds every word of `pattern` (`pgrep -f` where there is one).
pub fn is_process_running(pattern: &str) -> bool {
    #[cfg(unix)]
    let output = std::process::Command::new("pgrep")
        .args(["-f", pattern])
        .output()
        .map(|o| !o.stdout.is_empty());
    #[cfg(windows)]
    let output = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "$w = $env:GITEXT_PATTERN -split ' '; @(Get-CimInstance Win32_Process | Where-Object { $c = $_.CommandLine; \
             $c -and $_.ProcessId -ne $PID -and -not ($w | Where-Object { -not $c.Contains($_) }) }).Count",
        ])
        .env("GITEXT_PATTERN", pattern)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() != "0");
    // A search that cannot run must fail the test, not pass it as "nothing found".
    #[allow(clippy::expect_used)]
    output.expect("process search")
}

/// The real path of an existing folder in the spelling git takes. Windows' `canonicalize` answers `\\?\C:\...`, which git refuses.
pub fn real_path(path: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    let real = path.canonicalize()?;
    #[cfg(windows)]
    if let Some(rest) = real.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        return Ok(rest.into());
    }
    Ok(real)
}

/// `path` as git prints it: with `/` also on Windows, where `join` adds a `\`.
pub fn git_spelling(path: std::path::PathBuf) -> std::path::PathBuf {
    #[cfg(windows)]
    let path = std::path::PathBuf::from(path.to_string_lossy().replace('\\', "/"));
    path
}
