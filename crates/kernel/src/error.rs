//! The error model of commands (ARCHITECTURE section 11).

use gx_contracts::Message;

/// Why a command did not run or did not finish. Library errors are mapped to `Failed` by each feature.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum CommandError {
    /// No command has this id.
    #[error("unknown command: {0}")]
    Unknown(String),
    /// The parameters do not decode into the command's parameter type.
    #[error("invalid parameters: {0}")]
    InvalidParams(String),
    /// The origin may not run this command.
    #[error("forbidden")]
    Forbidden,
    /// The command needs the user's confirmation first.
    #[error("needs confirmation")]
    NeedsConfirm(Message),
    /// The command cannot run now (for example a rebase is in progress); the message says why.
    #[error("disabled")]
    Disabled(Message),
    /// The work failed; `key` is the message-catalogue key, `detail` is already redacted.
    #[error("failed: {key}: {detail}")]
    Failed {
        /// Catalogue key of the user-facing message.
        key: String,
        /// Redacted detail (for example the stderr tail).
        detail: String,
    },
    /// A bug in the kernel or a feature (a missing slice, a loop of follow-ups).
    #[error("internal error: {0}")]
    Internal(String),
}

/// A feature or slice could not be installed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InstallError {
    /// Two commands share an id.
    #[error("duplicate command id: {0}")]
    DuplicateCommand(String),
    /// Two features declare the same slice type.
    #[error("duplicate slice: {0}")]
    DuplicateSlice(&'static str),
    /// Two features share an id.
    #[error("duplicate feature: {0}")]
    DuplicateFeature(String),
}
