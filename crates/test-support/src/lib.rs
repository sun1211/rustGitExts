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
