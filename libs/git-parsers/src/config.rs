//! Parses `git config --list -z --show-origin` output. Ported: $SRC packages/core/src/git/parsers/config.ts
//! (Original: `EffectiveGitConfigSettings` support).
//!
//! DEVIATION (finding of the P1-10 real-git contract suite): `$SRC` reads each entry as `<origin>\t<key>=<value>`, but
//! real git 2.43 emits `<origin> NUL <key> NL <value> NUL`, i.e. the origin is a token of its own and tokens alternate
//! origin / entry. On real output `$SRC` therefore lost every origin and added a bogus entry per origin token. Both
//! shapes are read here: the real one (detected by a first token that is an origin) and the `$SRC` one the ported
//! tests pin.

use crate::text::{decode, split_nul};

/// One config entry with the file it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitConfigEntry {
    pub key: String,
    pub value: String,
    pub origin: Option<String>,
}

/// True for the origin text git prints before every entry of `--show-origin` (`file:<path>`, `blob:<id>`,
/// `standard input`, `command line:`).
fn is_origin_token(token: &str) -> bool {
    !token.contains(['\t', '\n', '='])
        && (token.starts_with("file:")
            || token.starts_with("blob:")
            || token == "standard input"
            || token == "command line:")
}

/// One entry text: `key\nvalue` (also a multi-line value, which is why `-z` is needed), `key=value`, or a bare key.
fn split_entry(rest: &str) -> (&str, &str) {
    match rest.split_once('\n') {
        Some((key, value)) => (key, value),
        None => rest.split_once('=').unwrap_or((rest, "")),
    }
}

/// Real git: tokens alternate `<origin>`, `<key>\n<value>`. A trailing origin without an entry is dropped.
fn parse_real(tokens: &[&str]) -> Vec<GitConfigEntry> {
    tokens
        .chunks(2)
        .filter_map(|pair| {
            let [origin, entry] = pair else {
                return None;
            };
            // A bare key of a valueless entry has no newline: the value is empty.
            let (key, value) = match entry.split_once('\n') {
                Some((key, value)) => (key, value),
                None => (*entry, ""),
            };
            Some(GitConfigEntry {
                key: key.to_string(),
                value: value.to_string(),
                origin: Some((*origin).to_string()),
            })
        })
        .collect()
}

/// `$SRC` shape: each token is `<origin>\t<key>=<value>`.
fn parse_legacy(tokens: &[&str]) -> Vec<GitConfigEntry> {
    let mut entries = Vec::new();
    for token in tokens {
        if token.is_empty() {
            continue;
        }
        // 1. Split off the origin at the first tab, when there is one.
        let (origin, rest) = match token.split_once('\t') {
            Some((origin, rest)) => (Some(origin.to_string()), rest),
            None => (None, *token),
        };
        // 2. Embedded newline = the `key\nvalue` form; otherwise `key=value` (or a bare key).
        let (key, value) = split_entry(rest);
        entries.push(GitConfigEntry {
            key: key.to_string(),
            value: value.to_string(),
            origin,
        });
    }
    entries
}

/// Parses `git config --list -z [--show-origin]` output (see the module comment for the two shapes).
pub fn parse_config_list_output(bytes: &[u8]) -> Vec<GitConfigEntry> {
    let text = decode(bytes);
    let tokens = split_nul(&text);
    // The real shape starts with an origin token; anything else is the `$SRC` shape (or no origins at all).
    if tokens.first().is_some_and(|t| is_origin_token(t)) {
        return parse_real(&tokens);
    }
    parse_legacy(&tokens)
}

/// The LAST value for `key` (git config semantics: later entries override earlier ones).
pub fn get_last_config_value<'a>(entries: &'a [GitConfigEntry], key: &str) -> Option<&'a str> {
    entries
        .iter()
        .rev()
        .find(|e| e.key == key)
        .map(|e| e.value.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(key: &str, value: &str, origin: Option<&str>) -> GitConfigEntry {
        GitConfigEntry {
            key: key.to_string(),
            value: value.to_string(),
            origin: origin.map(String::from),
        }
    }

    // Ported: $SRC test/git/parsers/config.test.ts
    #[test]
    fn parsers_a_config_parses_key_value_entries_with_their_origin() {
        let text = "file:/home/me/.gitconfig\tuser.name=Alice\0file:.git/config\tcore.bare=false\0";
        assert_eq!(
            parse_config_list_output(text.as_bytes()),
            vec![
                e("user.name", "Alice", Some("file:/home/me/.gitconfig")),
                e("core.bare", "false", Some("file:.git/config")),
            ]
        );
    }

    #[test]
    fn parsers_a_config_get_last_value_returns_the_highest_priority_entry() {
        let entries = parse_config_list_output(b"a\tuser.name=Global\0b\tuser.name=Local\0");
        assert_eq!(get_last_config_value(&entries, "user.name"), Some("Local"));
        assert_eq!(get_last_config_value(&entries, "missing.key"), None);
    }

    // Edge (P1-07): no origin, bare key, multi-line value form, value containing '=', empty tokens, empty input.
    #[test]
    fn parsers_a_config_edge_cases() {
        assert_eq!(parse_config_list_output(b"a.b=c\0"), vec![e("a.b", "c", None)]);
        assert_eq!(
            parse_config_list_output(b"o\tbare.key\0"),
            vec![e("bare.key", "", Some("o"))]
        );
        assert_eq!(
            parse_config_list_output(b"o\ta.b\nline1\nline2\0"),
            vec![e("a.b", "line1\nline2", Some("o"))]
        );
        assert_eq!(
            parse_config_list_output(b"a.url=x=y\0"),
            vec![e("a.url", "x=y", None)]
        );
        assert_eq!(parse_config_list_output(b"\0\0a.b=c\0").len(), 1);
        assert!(parse_config_list_output(b"").is_empty());
    }

    // Edge (P1-10, REAL git 2.43 bytes from `git config --list -z --show-origin --local`): origin and entry are
    // alternating tokens; the origin is kept and no bogus entry appears.
    #[test]
    fn parsers_a_config_reads_the_real_git_shape_with_origins() {
        let real = b"file:.git/config\0core.bare\nfalse\0file:.git/config\0user.name\nE2E Tester\0file:/etc/gitconfig\0core.multi\nline1\nline2\0";
        assert_eq!(
            parse_config_list_output(real),
            vec![
                e("core.bare", "false", Some("file:.git/config")),
                e("user.name", "E2E Tester", Some("file:.git/config")),
                e("core.multi", "line1\nline2", Some("file:/etc/gitconfig")),
            ]
        );
        // Other origin kinds, a valueless key, and a dangling origin at the end.
        let odd = b"command line:\0a.b\nc\0standard input\0flag\0blob:abc\0";
        assert_eq!(
            parse_config_list_output(odd),
            vec![
                e("a.b", "c", Some("command line:")),
                e("flag", "", Some("standard input"))
            ]
        );
    }
}
