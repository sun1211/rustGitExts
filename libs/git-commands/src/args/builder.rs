//! Builds a git argv list (Original: `ArgumentBuilder` / `GitArgumentBuilder`).
//!
//! Deviation from the original: the original joins tokens into one shell command-line string. GitExt never does
//! that: `GitRunner` always receives an argv LIST and spawns without a shell (convention §11.1), which removes a
//! whole class of quoting and injection bugs. Ported: $SRC packages/core/src/git/args/argument-builder.ts.

/// Reasons a builder refuses its input (the TS version threw `Error`).
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ArgError {
    #[error("Git command \"{0}\" contains invalid characters.")]
    InvalidCommand(String),
    #[error("Git config key \"{0}\" is not of the form \"section.name\".")]
    InvalidConfigKey(String),
    /// `rebase` needs `from` and `onto` together or not at all (the TS version threw `Error`).
    #[error("\"from\" and \"onto\" must either both be set or both be omitted.")]
    FromOntoMismatch,
    /// A remote name / URL / clone path that starts with `-` would be read by git as an option
    /// (`--upload-pack=…` runs a program). The value is NOT part of the message: a URL may hold credentials.
    #[error("The {0} must not start with \"-\" (git would treat it as an option).")]
    OptionLikeValue(&'static str),
}

/// JS `String.prototype.trim` whitespace: Unicode White_Space plus the byte-order mark.
fn is_blank(token: &str) -> bool {
    token.chars().all(|c| c.is_whitespace() || c == '\u{feff}')
}

/// JS `String.prototype.trim`: strips leading/trailing Unicode white space and the byte-order mark.
pub(crate) fn js_trim(text: &str) -> &str {
    text.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}

/// Collects argv tokens in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArgBuilder {
    tokens: Vec<String>,
}

impl ArgBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// True while no token was added.
    pub fn is_empty(&self) -> bool {
        self.tokens.is_empty()
    }

    /// Adds one token. Blank tokens are silently skipped (Original: Add, "null or whitespace has no effect").
    pub fn add(&mut self, token: impl AsRef<str>) -> &mut Self {
        let token = token.as_ref();
        if !is_blank(token) {
            self.tokens.push(token.to_string());
        }
        self
    }

    /// Adds the token when present (the TS `undefined` case).
    pub fn add_opt(&mut self, token: Option<&str>) -> &mut Self {
        if let Some(t) = token {
            self.add(t);
        }
        self
    }

    /// Adds `token` only when `condition` is true.
    pub fn add_when(&mut self, condition: bool, token: impl AsRef<str>) -> &mut Self {
        if condition {
            self.add(token);
        }
        self
    }

    /// Adds `when_true` or `when_false` depending on `condition` (Original: the `{ isUp, "--up", "--down" }` form).
    pub fn add_one_of(&mut self, condition: bool, when_true: &str, when_false: &str) -> &mut Self {
        self.add(if condition { when_true } else { when_false })
    }

    /// Adds every item in order, skipping blanks (Original: AddRange).
    pub fn add_range<I, S>(&mut self, tokens: I) -> &mut Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        for t in tokens {
            self.add(t);
        }
        self
    }

    /// Adds `--` followed by each path, unless `paths` is empty. Callers put this before any path list so git
    /// never mistakes a path for a revision or option (convention §11.1).
    pub fn add_paths<S: AsRef<str>>(&mut self, paths: &[S]) -> &mut Self {
        if paths.is_empty() {
            return self;
        }
        self.add("--");
        self.add_range(paths)
    }

    /// The collected tokens.
    pub fn to_argv(&self) -> Vec<String> {
        self.tokens.clone()
    }
}

/// Matches `^[a-zA-Z][a-zA-Z0-9-]*\.[a-zA-Z0-9.-]+$`: `section.name`, with optional dots in the name part.
fn is_config_key(key: &str) -> bool {
    // 1. The section is letters, digits and '-', starting with a letter, ended by the FIRST '.'.
    let Some((section, name)) = key.split_once('.') else {
        return false;
    };
    let mut section_chars = section.chars();
    let section_ok = section_chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && section_chars.all(|c| c.is_ascii_alphanumeric() || c == '-');
    // 2. The name part may contain further dots; it must not be empty.
    section_ok
        && !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

/// One `-c key=value` override (Original: `GitConfigItem`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitConfigItem {
    pub key: String,
    pub value: String,
}

/// Builder for one command: global git options, then `-c key=value` per item, then the command name, then its
/// own arguments (Original: `GitArgumentBuilder`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitArgBuilder {
    args: ArgBuilder,
    command: String,
    git_options: Vec<String>,
    config_items: Vec<GitConfigItem>,
}

impl GitArgBuilder {
    /// A builder for `command` (`[a-z0-9_.-]+`) with optional global options and config items.
    pub fn new(command: &str) -> Result<Self, ArgError> {
        Self::with_options(command, &[], &[])
    }

    /// Like [`GitArgBuilder::new`] with global options (e.g. `--no-optional-locks`) and config items.
    pub fn with_options(
        command: &str,
        git_options: &[&str],
        config_items: &[GitConfigItem],
    ) -> Result<Self, ArgError> {
        // 1. Command names are a closed alphabet: no spaces, no uppercase, no shell characters.
        let valid = !command.is_empty()
            && command
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.' | b'-'));
        if !valid {
            return Err(ArgError::InvalidCommand(command.to_string()));
        }
        Ok(Self {
            args: ArgBuilder::new(),
            command: command.to_string(),
            git_options: git_options.iter().map(|s| (*s).to_string()).collect(),
            config_items: config_items.to_vec(),
        })
    }

    /// A builder for a command name that is a compile-time literal of this crate. Skips the alphabet check (the
    /// argv-table test proves every literal); user-supplied names must use [`GitArgBuilder::new`].
    pub(crate) fn literal(command: &'static str, git_options: &[&str]) -> Self {
        Self {
            args: ArgBuilder::new(),
            command: command.to_string(),
            git_options: git_options.iter().map(|s| (*s).to_string()).collect(),
            config_items: Vec::new(),
        }
    }

    /// The command's own arguments (after the command name).
    pub fn args(&mut self) -> &mut ArgBuilder {
        &mut self.args
    }

    /// Adds (or replaces, by case-insensitive key) one `-c key=value` override.
    pub fn add_config(&mut self, item: GitConfigItem) -> Result<&mut Self, ArgError> {
        if !is_config_key(&item.key) {
            return Err(ArgError::InvalidConfigKey(item.key));
        }
        let existing = self
            .config_items
            .iter()
            .position(|e| e.key.to_lowercase() == item.key.to_lowercase());
        match existing {
            Some(i) => self.config_items[i] = item,
            None => self.config_items.push(item),
        }
        Ok(self)
    }

    /// `[git options] [-c k=v]… <command> <args>`.
    pub fn to_argv(&self) -> Vec<String> {
        let mut argv = self.git_options.clone();
        for item in &self.config_items {
            argv.push("-c".to_string());
            argv.push(format!("{}={}", item.key, item.value));
        }
        argv.push(self.command.clone());
        argv.extend(self.args.to_argv());
        argv
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ported: $SRC test/git/args/argument-builder.test.ts
    #[test]
    fn skips_blank_tokens() {
        let mut b = ArgBuilder::new();
        b.add_opt(None).add("").add("   ").add("--amend");
        assert_eq!(b.to_argv(), ["--amend"]);
        assert!(!b.is_empty());
    }

    #[test]
    fn empty_without_tokens() {
        assert!(ArgBuilder::new().is_empty());
    }

    #[test]
    fn add_when_adds_only_when_true() {
        let mut b = ArgBuilder::new();
        b.add_when(false, "--force").add_when(true, "--amend");
        assert_eq!(b.to_argv(), ["--amend"]);
    }

    #[test]
    fn add_one_of_selects() {
        assert_eq!(
            ArgBuilder::new().add_one_of(true, "--up", "--down").to_argv(),
            ["--up"]
        );
        assert_eq!(
            ArgBuilder::new().add_one_of(false, "--up", "--down").to_argv(),
            ["--down"]
        );
    }

    #[test]
    fn add_all_and_add_range_skip_blanks_in_order() {
        assert_eq!(
            ArgBuilder::new().add("a").add_opt(None).add("b").to_argv(),
            ["a", "b"]
        );
        assert_eq!(ArgBuilder::new().add_range(["x", "", "y"]).to_argv(), ["x", "y"]);
    }

    #[test]
    fn add_paths_inserts_double_dash_unless_empty() {
        assert_eq!(
            ArgBuilder::new()
                .add("status")
                .add_paths(&["a.txt", "b.txt"])
                .to_argv(),
            ["status", "--", "a.txt", "b.txt"]
        );
        assert_eq!(
            ArgBuilder::new().add("status").add_paths::<&str>(&[]).to_argv(),
            ["status"]
        );
    }

    #[test]
    fn rejects_invalid_command_name() {
        assert_eq!(
            GitArgBuilder::new("Not Valid!").unwrap_err(),
            ArgError::InvalidCommand("Not Valid!".into())
        );
        assert!(GitArgBuilder::new("Not Valid!")
            .unwrap_err()
            .to_string()
            .contains("invalid characters"));
    }

    #[test]
    fn command_name_precedes_its_arguments() {
        let mut b = GitArgBuilder::new("commit").unwrap();
        b.args().add("--amend");
        assert_eq!(b.to_argv(), ["commit", "--amend"]);
    }

    #[test]
    fn config_items_precede_the_command_as_two_tokens() {
        let mut b = GitArgBuilder::new("status").unwrap();
        b.add_config(GitConfigItem {
            key: "core.quotepath".into(),
            value: "false".into(),
        })
        .unwrap();
        assert_eq!(b.to_argv(), ["-c", "core.quotepath=false", "status"]);
    }

    #[test]
    fn same_key_replaces_instead_of_duplicating() {
        let mut b = GitArgBuilder::new("status").unwrap();
        b.add_config(GitConfigItem {
            key: "color.ui".into(),
            value: "always".into(),
        })
        .unwrap();
        b.add_config(GitConfigItem {
            key: "color.ui".into(),
            value: "never".into(),
        })
        .unwrap();
        assert_eq!(b.to_argv(), ["-c", "color.ui=never", "status"]);
    }

    #[test]
    fn git_options_precede_config_and_command() {
        let b = GitArgBuilder::with_options("status", &["--no-optional-locks"], &[]).unwrap();
        assert_eq!(b.to_argv(), ["--no-optional-locks", "status"]);
    }

    #[test]
    fn rejects_malformed_config_key() {
        let mut b = GitArgBuilder::new("status").unwrap();
        let err = b
            .add_config(GitConfigItem {
                key: "not-a-section-key".into(),
                value: "x".into(),
            })
            .unwrap_err();
        assert!(err.to_string().contains("section.name"));
    }

    // Edge: option-looking and unicode tokens pass through untouched (quoting is the runner's non-issue: no shell);
    // an empty command, an uppercase key mix and keys with a dotted name are handled.
    #[test]
    fn edge_option_looking_unicode_empty_command_and_dotted_key() {
        assert_eq!(
            ArgBuilder::new().add("--upload-pack=evil").add("功能").to_argv(),
            ["--upload-pack=evil", "功能"]
        );
        assert!(GitArgBuilder::new("").is_err());
        let mut b = GitArgBuilder::new("log").unwrap();
        b.add_config(GitConfigItem {
            key: "http.https://x.extraheader".into(),
            value: "v".into(),
        })
        .unwrap_err();
        b.add_config(GitConfigItem {
            key: "Remote.origin.url".into(),
            value: "u".into(),
        })
        .unwrap();
        b.add_config(GitConfigItem {
            key: "remote.ORIGIN.url".into(),
            value: "w".into(),
        })
        .unwrap();
        assert_eq!(b.to_argv(), ["-c", "remote.ORIGIN.url=w", "log"]);
    }

    // Edge: a BOM-only token is blank, like JS trim().
    #[test]
    fn bom_only_token_is_blank() {
        assert!(ArgBuilder::new().add("\u{feff}").is_empty());
    }
}
