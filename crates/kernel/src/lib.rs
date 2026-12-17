//! L2 kernel: dispatcher, store, jobs, inbox, events, effects, scheduler, contributions and message lookup
//! (ARCHITECTURE sections 6, 7.2, 8, 10, 20). No UI, no async runtime.

mod command;
mod error;
mod feature;
mod i18n;
mod jobs;
mod kernel;
mod scheduler;
mod services;
mod store;

pub use command::{Command, CommandMeta, CommandRequest, Ctx, Effect, EffectFn, Event};
pub use error::{CommandError, InstallError};
pub use feature::{EventHandler, Feature, FeatureKind, Installer};
pub use i18n::I18n;
pub use jobs::{JobEnv, JobFn, JobKey, JobSpec, JobStats, Pool, ProgressCell};
pub use kernel::{InboxHandle, Kernel, KernelConfig};
pub use scheduler::TimerId;
pub use services::Services;
pub use store::{ReadView, SessionId, Slice};
