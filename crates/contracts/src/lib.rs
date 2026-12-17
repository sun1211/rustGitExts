//! L0 contracts: ids, `Origin`, `CancelToken`, `Message`, the `GitRunner` trait and the app command ids.
//! Shape fixed by ARCHITECTURE §7.1. Contains no logic beyond tiny helpers.

pub mod app_command;
pub mod git_runner;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub use app_command::{is_app_command_id, to_app_command, AppCommand, AppCommandArg, APP_COMMAND_IDS};
pub use git_runner::{
    ExitStatus, GitChunk, GitOutput, GitRequest, GitRunError, GitRunner, GitRunnerInfo, GitStream,
};

/// A cloneable cancellation flag shared between the caller and a running job (Rust `AbortSignal`).
#[derive(Clone, Debug, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    /// A fresh token that is not cancelled.
    pub fn new() -> Self {
        Self::default()
    }

    /// Marks the token cancelled; every clone sees it.
    pub fn cancel(&self) {
        // Why: Release/Acquire so work done before cancel() is visible to the reader.
        self.0.store(true, Ordering::Release);
    }

    /// True once any clone called [`CancelToken::cancel`].
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// Where a command came from (ARCHITECTURE §7.1); decides which origins a command accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Origin {
    Ui,
    Shortcut,
    Menu,
    Launch,
    Watch,
    Timer,
    Askpass,
    Control,
    Job,
    Event,
}

/// What every feature may know about an open repository session: where it lives. A shared slice (ARCHITECTURE I4):
/// the `workspace` feature writes it when it opens the session; every other feature only reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoSessionInfo {
    /// The working folder git runs in (the path the user opened).
    pub working_dir: String,
}

/// A value substituted into a translated message.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum MessageArg {
    Text(String),
    Number(i64),
}

/// A translatable message: a catalogue key plus arguments. The UI translates it; core never joins text.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Message {
    pub key: String,
    #[serde(default)]
    pub args: Vec<(String, MessageArg)>,
}

impl Message {
    /// A message without arguments.
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            args: Vec::new(),
        }
    }
}

macro_rules! string_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub String);

        impl $name {
            /// Wraps the raw id text.
            pub fn new(value: impl Into<String>) -> Self {
                Self(value.into())
            }
            /// The raw id text.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    };
}

string_id!(
    /// Identity of an opened repository (`$SRC` `repo-id.ts`).
    RepoId
);
string_id!(
    /// Identity of one request, so a stale answer can be discarded.
    RequestId
);
string_id!(
    /// Identity of one running operation (`$SRC` operation service).
    OperationId
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_is_shared_between_clones() {
        let token = CancelToken::new();
        let clone = token.clone();
        assert!(!clone.is_cancelled());
        token.cancel();
        assert!(clone.is_cancelled());
    }

    #[test]
    fn ids_round_trip_as_plain_strings() {
        let id = RepoId::new("abc");
        assert_eq!(serde_json::to_string(&id).unwrap_or_default(), "\"abc\"");
        assert_eq!(id.as_str(), "abc");
    }

    #[test]
    fn message_without_args_is_empty() {
        assert!(Message::new("error.unknown").args.is_empty());
    }
}
