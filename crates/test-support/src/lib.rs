//! Test support: real temporary repositories built from recipes, and git runners for tests.
//! Ported: $SRC apps/desktop/e2e/support/harness.ts (`makeRepo`, `commitFile`) and
//! packages/core/src/testing/fakes.ts (`FakeGitRunner`).

mod fake_runner;
mod git_http_server;
mod kernel;
mod process_runner;
mod program;
mod temp_repo;

pub use fake_runner::{FakeGitRunner, FakeResult};
pub use git_http_server::GitHttpServer;
pub use kernel::{FakeClock, RecordingRunner, TestKernel, TestKernelBuilder};
pub use process_runner::ProcessGitRunner;
pub use program::write_program;
pub use temp_repo::{parse_recipe, RecipeError, RecipeStep, TempRepo};
