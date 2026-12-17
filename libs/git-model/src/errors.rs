//! Typed errors. Ported: $SRC packages/core/src/errors/index.ts (convention §10).
//! Raw stderr is never surfaced through `describe_error`; it belongs only in the operation output panel.

/// Typed core errors. Cancellation is a variant but the UI treats it as "no error".
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GitExtError {
    /// A git process exited non-zero and the catalogue did not mark that exit code as valid.
    #[error("{message}")]
    Git {
        message: String,
        exit_code: i32,
        redacted_argv: Vec<String>,
        stderr: String,
    },
    #[error("{0}")]
    NotARepo(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    Auth(String),
    #[error("{0}")]
    Remote(String),
    #[error("{0}")]
    IndexLocked(String),
    #[error("git {found_version} is older than the minimum supported version {minimum_version}.")]
    UnsupportedGitVersion {
        found_version: String,
        minimum_version: String,
    },
    #[error("\"{feature}\" is not supported by the {engine} engine.")]
    UnsupportedByEngine { feature: String, engine: String },
    #[error("{0}")]
    Validation(String),
    #[error("{0}")]
    Storage(String),
    #[error("{0}")]
    Network(String),
    #[error("{0}")]
    Offline(String),
    #[error("{message}")]
    Http { message: String, status: u16 },
    #[error("{0}")]
    Cancelled(String),
    #[error("{message}")]
    Plugin { message: String, plugin_id: String },
}

impl GitExtError {
    /// Machine-readable kind used to build the translation key.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Git { .. } => "git-error",
            Self::NotARepo(_) => "not-a-repo",
            Self::Conflict(_) => "conflict",
            Self::Auth(_) => "auth",
            Self::Remote(_) => "remote",
            Self::IndexLocked(_) => "index-locked",
            Self::UnsupportedGitVersion { .. } => "unsupported-git-version",
            Self::UnsupportedByEngine { .. } => "unsupported-by-engine",
            Self::Validation(_) => "validation",
            Self::Storage(_) => "storage",
            Self::Network(_) => "network",
            Self::Offline(_) => "offline",
            Self::Http { .. } => "http",
            Self::Cancelled(_) => "cancelled",
            Self::Plugin { .. } => "plugin",
        }
    }
}

/// A user-facing description of an error: a translation key plus interpolation params.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorDescription {
    pub key: String,
    pub params: Vec<(String, String)>,
}

/// Maps a typed error to a translatable description (`error.<kind>`).
pub fn describe_error(err: &GitExtError) -> ErrorDescription {
    ErrorDescription {
        key: format!("error.{}", err.kind()),
        params: Vec::new(),
    }
}

/// Description for anything that is not a typed error (`error.unknown`).
pub fn describe_unknown_error() -> ErrorDescription {
    ErrorDescription {
        key: "error.unknown".to_string(),
        params: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_maps_to_error_key() {
        let cases = [
            (GitExtError::NotARepo("x".into()), "error.not-a-repo"),
            (GitExtError::Cancelled("x".into()), "error.cancelled"),
            (
                GitExtError::Http {
                    message: "m".into(),
                    status: 404,
                },
                "error.http",
            ),
            (
                GitExtError::UnsupportedGitVersion {
                    found_version: "2.1".into(),
                    minimum_version: "2.43.0".into(),
                },
                "error.unsupported-git-version",
            ),
        ];
        for (err, key) in cases {
            assert_eq!(describe_error(&err).key, key);
        }
    }

    // Edge: the description never carries stderr, even for a git error holding secrets.
    #[test]
    fn description_never_contains_stderr() {
        let err = GitExtError::Git {
            message: "failed".into(),
            exit_code: 128,
            redacted_argv: vec![],
            stderr: "token=SECRET".into(),
        };
        let d = describe_error(&err);
        assert_eq!(d.key, "error.git-error");
        assert!(d.params.is_empty());
        assert!(!format!("{d:?}").contains("SECRET"));
    }

    #[test]
    fn unsupported_version_message() {
        let e = GitExtError::UnsupportedGitVersion {
            found_version: "2.30.0".into(),
            minimum_version: "2.43.0".into(),
        };
        assert_eq!(
            e.to_string(),
            "git 2.30.0 is older than the minimum supported version 2.43.0."
        );
    }

    #[test]
    fn unknown_error_key() {
        assert_eq!(describe_unknown_error().key, "error.unknown");
    }
}
