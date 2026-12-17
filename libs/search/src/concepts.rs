//! A small lexicon of the concepts commit messages are written about. Words of one concept are near-synonyms in this
//! domain (`fix`, `bug`, `patch`, `repair`; `retry`, `backoff`, `timeout`), so a query written in one wording reaches a
//! commit written in another. It is the built-in semantic provider's source of meaning. Ported: $SRC
//! `features/search/commit-concepts.ts`. Words are base forms in lower case; [`concepts_of`] also finds inflections.

use crate::util::utf16_len;
use std::collections::HashMap;
use std::sync::OnceLock;

/// concept id -> its words, in the order of `$SRC` (a word may belong to more than one concept).
const CONCEPT_WORDS: &[(&str, &[&str])] = &[
    (
        "fix",
        &[
            "fix",
            "bug",
            "bugfix",
            "hotfix",
            "patch",
            "repair",
            "resolve",
            "correct",
            "defect",
            "regression",
            "workaround",
            "glitch",
            "mistake",
            "broken",
        ],
    ),
    (
        "add",
        &[
            "add",
            "introduce",
            "implement",
            "create",
            "new",
            "feature",
            "support",
            "enable",
            "include",
            "initial",
            "init",
        ],
    ),
    (
        "remove",
        &[
            "remove",
            "delete",
            "drop",
            "purge",
            "strip",
            "eliminate",
            "deprecate",
            "obsolete",
            "unused",
            "discard",
        ],
    ),
    (
        "change",
        &[
            "update", "upgrade", "bump", "change", "modify", "adjust", "tweak", "revise", "alter", "switch",
            "replace",
        ],
    ),
    (
        "refactor",
        &[
            "refactor",
            "restructure",
            "rework",
            "cleanup",
            "tidy",
            "simplify",
            "reorganize",
            "rename",
            "extract",
            "move",
            "split",
            "consolidate",
            "polish",
        ],
    ),
    (
        "performance",
        &[
            "perf",
            "performance",
            "optimize",
            "optimise",
            "speed",
            "fast",
            "faster",
            "slow",
            "latency",
            "cache",
            "throughput",
            "memory",
            "efficient",
            "lazy",
            "bottleneck",
            "scalability",
        ],
    ),
    (
        "docs",
        &[
            "doc",
            "docs",
            "documentation",
            "readme",
            "comment",
            "changelog",
            "guide",
            "typo",
            "tutorial",
            "example",
            "explain",
        ],
    ),
    (
        "test",
        &[
            "test",
            "testing",
            "spec",
            "e2e",
            "unit",
            "coverage",
            "assert",
            "mock",
            "fixture",
            "flaky",
            "integration",
        ],
    ),
    (
        "build",
        &[
            "build",
            "ci",
            "pipeline",
            "workflow",
            "deploy",
            "release",
            "package",
            "bundle",
            "compile",
            "publish",
            "docker",
            "installer",
            "version",
            "ship",
        ],
    ),
    (
        "resilience",
        &[
            "retry",
            "backoff",
            "timeout",
            "reconnect",
            "resilient",
            "resilience",
            "fallback",
            "recover",
            "recovery",
            "rerun",
            "reliability",
            "robust",
        ],
    ),
    (
        "security",
        &[
            "security",
            "vulnerability",
            "cve",
            "auth",
            "authentication",
            "authorization",
            "login",
            "token",
            "credential",
            "password",
            "permission",
            "secure",
            "xss",
            "csrf",
            "sanitize",
            "encrypt",
            "secret",
            "ssl",
            "tls",
        ],
    ),
    (
        "revert",
        &["revert", "rollback", "undo", "restore", "reset", "backout"],
    ),
    (
        "merge",
        &[
            "merge",
            "rebase",
            "conflict",
            "cherry-pick",
            "integrate",
            "squash",
        ],
    ),
    (
        "ui",
        &[
            "ui", "ux", "style", "css", "layout", "theme", "color", "colour", "design", "button", "dialog",
            "icon", "view", "render", "display", "screen", "window", "toolbar", "menu", "panel", "font",
        ],
    ),
    (
        "config",
        &[
            "config",
            "configuration",
            "settings",
            "setting",
            "option",
            "flag",
            "env",
            "environment",
            "preference",
            "default",
            "customize",
        ],
    ),
    (
        "dependency",
        &[
            "dependency",
            "deps",
            "library",
            "lib",
            "module",
            "vendor",
            "npm",
            "pnpm",
            "yarn",
            "lockfile",
        ],
    ),
    (
        "logging",
        &[
            "log",
            "logging",
            "trace",
            "debug",
            "telemetry",
            "metric",
            "diagnostic",
            "monitor",
            "observability",
            "verbose",
        ],
    ),
    (
        "data",
        &[
            "db",
            "database",
            "sql",
            "query",
            "schema",
            "migration",
            "index",
            "table",
            "storage",
            "persist",
            "store",
        ],
    ),
    (
        "git",
        &[
            "branch",
            "tag",
            "commit",
            "checkout",
            "stash",
            "fetch",
            "pull",
            "push",
            "remote",
            "clone",
            "repository",
            "repo",
            "history",
            "blame",
            "diff",
        ],
    ),
    (
        "search",
        &[
            "search", "find", "filter", "lookup", "match", "grep", "locate", "discover",
        ],
    ),
    (
        "error",
        &[
            "error",
            "exception",
            "throw",
            "catch",
            "panic",
            "failure",
            "fail",
            "handle",
            "validate",
            "guard",
        ],
    ),
    (
        "network",
        &[
            "network",
            "http",
            "https",
            "request",
            "response",
            "api",
            "endpoint",
            "socket",
            "websocket",
            "url",
            "server",
            "client",
        ],
    ),
    (
        "i18n",
        &[
            "i18n",
            "translation",
            "locale",
            "language",
            "localization",
            "l10n",
            "translate",
        ],
    ),
    (
        "accessibility",
        &[
            "accessibility",
            "a11y",
            "aria",
            "screenreader",
            "keyboard",
            "focus",
        ],
    ),
    (
        "platform",
        &[
            "windows",
            "mac",
            "macos",
            "linux",
            "darwin",
            "win32",
            "platform",
            "cross-platform",
        ],
    ),
    (
        "concurrency",
        &[
            "async",
            "await",
            "promise",
            "concurrency",
            "thread",
            "race",
            "deadlock",
            "lock",
            "mutex",
            "parallel",
            "queue",
            "worker",
            "debounce",
        ],
    ),
    (
        "file",
        &[
            "file",
            "directory",
            "folder",
            "path",
            "filesystem",
            "fs",
            "read",
            "write",
        ],
    ),
    (
        "format",
        &[
            "format",
            "lint",
            "prettier",
            "eslint",
            "whitespace",
            "indent",
            "style",
        ],
    ),
];

/// word -> the concepts it belongs to (in lexicon order), built once.
fn concepts_by_word() -> &'static HashMap<&'static str, Vec<&'static str>> {
    static INDEX: OnceLock<HashMap<&'static str, Vec<&'static str>>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut index: HashMap<&'static str, Vec<&'static str>> = HashMap::new();
        for (concept, words) in CONCEPT_WORDS {
            for word in *words {
                index.entry(word).or_default().push(concept);
            }
        }
        index
    })
}

/// The base forms an inflected word may come from: `fixes` -> `fix`, `retried` -> `retry`, `fixing` -> `fix`.
fn base_forms(word: &str) -> Vec<String> {
    let mut forms = Vec::new();
    let length = utf16_len(word);
    // `x.slice(0, -n)` of a word ending in the ASCII suffix is the word without that suffix.
    let without = |suffix: &str| word.strip_suffix(suffix).map(str::to_string);
    if word.ends_with("ies") && length > 4 {
        forms.extend(without("ies").map(|stem| format!("{stem}y")));
    }
    if word.ends_with("ied") && length > 4 {
        forms.extend(without("ied").map(|stem| format!("{stem}y")));
    }
    if word.ends_with("es") && length > 3 {
        forms.extend(without("es"));
    }
    if word.ends_with('s') && length > 3 {
        forms.extend(without("s"));
    }
    if word.ends_with("ed") && length > 4 {
        // `removed` -> `remove`, `fixed` -> `fix`, `stopped` -> `stop`
        forms.extend(without("d"));
        forms.extend(without("ed"));
    }
    if word.ends_with("ing") && length > 5 {
        // `fixing` -> `fix`, `removing` -> `remove`
        forms.extend(without("ing"));
        forms.extend(without("ing").map(|stem| format!("{stem}e")));
    }
    forms
}

/// The concepts `word` (lower case) stands for, directly or through its inflection; empty when it is not in the lexicon.
pub fn concepts_of(word: &str) -> Vec<&'static str> {
    let index = concepts_by_word();
    if let Some(direct) = index.get(word) {
        return direct.clone();
    }
    for form in base_forms(word) {
        if let Some(found) = index.get(form.as_str()) {
            return found.clone();
        }
    }
    Vec::new()
}

/// Number of concepts in the lexicon.
pub fn concept_count() -> usize {
    CONCEPT_WORDS.len()
}
