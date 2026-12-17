//! Test support: real temporary repositories built from recipes, and git runners for tests.
//! Ported: $SRC apps/desktop/e2e/support/harness.ts (`makeRepo`, `commitFile`) and
//! packages/core/src/testing/fakes.ts (`FakeGitRunner`).

mod fake_runner;
mod kernel;
mod process_runner;
mod temp_repo;

pub use fake_runner::{FakeGitRunner, FakeResult};
pub use kernel::{FakeClock, RecordingRunner, TestKernel, TestKernelBuilder};
pub use process_runner::ProcessGitRunner;
pub use temp_repo::{parse_recipe, RecipeError, RecipeStep, TempRepo};
