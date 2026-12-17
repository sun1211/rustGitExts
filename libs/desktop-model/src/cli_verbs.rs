//! Parses the "verb" style CLI invocation GitExt supports for OS shell integration: `gitext <verb> [path]`, e.g. what an
//! Explorer context-menu entry or a `git gitext` alias would run. Pure parsing only.

use serde::{Deserialize, Serialize};

/// The verbs GitExt understands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CliVerb {
    Browse,
    Commit,
    Push,
    Pull,
    Fetch,
    Clone,
    Settings,
}

/// Every verb, in `$SRC`'s order.
pub const CLI_VERBS: [CliVerb; 7] = [
    CliVerb::Browse,
    CliVerb::Commit,
    CliVerb::Push,
    CliVerb::Pull,
    CliVerb::Fetch,
    CliVerb::Clone,
    CliVerb::Settings,
];

impl CliVerb {
    /// The word on the command line and in `gitext://` links.
    pub fn word(self) -> &'static str {
        match self {
            CliVerb::Browse => "browse",
            CliVerb::Commit => "commit",
            CliVerb::Push => "push",
            CliVerb::Pull => "pull",
            CliVerb::Fetch => "fetch",
            CliVerb::Clone => "clone",
            CliVerb::Settings => "settings",
        }
    }

    /// The verb spelled `word` (exact, case-sensitive), if any.
    pub fn from_word(word: &str) -> Option<CliVerb> {
        CLI_VERBS.into_iter().find(|verb| verb.word() == word)
    }
}

/// What the command line asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliInvocation {
    pub verb: CliVerb,
    /// The repo (or clone destination, for `clone`) the verb acts on; `None` opens the dashboard.
    pub path: Option<String>,
}

/// Parses the invocation's own argument list (the caller strips the executable and, for a packaged app, the script
/// path). Any argument starting with "-" is skipped so `--no-sandbox` never becomes a verb or a path.
pub fn parse_cli_args(args: &[String]) -> CliInvocation {
    // 1. Only positional arguments count
    let mut positional = args.iter().filter(|arg| !arg.starts_with('-'));
    let first = positional.next();
    let second = positional.next();
    // 2. A recognised verb takes the next positional as its path
    if let Some(verb) = first.and_then(|word| CliVerb::from_word(word)) {
        return CliInvocation {
            verb,
            path: second.cloned(),
        };
    }
    // 3. No verb: a bare path (double-clicking a repo folder) defaults to "browse", the normal landing view
    CliInvocation {
        verb: CliVerb::Browse,
        path: first.cloned(),
    }
}
