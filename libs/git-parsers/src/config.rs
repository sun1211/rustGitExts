//! Parses `git config --list -z --show-origin` output. Ported: $SRC packages/core/src/git/parsers/config.ts
//! (Original: `EffectiveGitConfigSettings` support).
//!
//! OPEN FINDING (for the P1-10 real-git contract suite): `$SRC` reads each entry as `<origin>\t<key>=<value>`, but
//! real git 2.43 emits `<origin> NUL <key> NL <value> NUL`, i.e. the origin is a token of its own. On real output
//! the keys and values still come out right (the origin token becomes a harmless entry whose key is the origin
//! text) but `origin` is lost. Ported unchanged here because the ported tests pin the `$SRC` format.

use crate::text::{decode, split_nul};

/// One config entry with the file it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitConfigEntry {
    pub key: String,
    pub value: String,
    pub origin: Option<String>,
}

/// Each token is `<origin>\t<key>=<value>`; a multi-line value is emitted as `key\nvalue`, which is exactly why
/// `-z` is needed and `\n` cannot be the record separator.
pub fn parse_config_list_output(bytes: &[u8]) -> Vec<GitConfigEntry> {
    let text = decode(bytes);
    let mut entries = Vec::new();
    for token in split_nul(&text) {
        if token.is_empty() {
            continue;
        }
        // 1. Split off the origin at the first tab, when there is one.
        let (origin, rest) = match token.split_once('\t') {
            Some((origin, rest)) => (Some(origin.to_string()), rest),
            None => (None, token),
        };
        // 2. Embedded newline = the `key\nvalue` form; otherwise `key=value` (or a bare key).
        let (key, value) = match rest.split_once('\n') {
            Some((key, value)) => (key, value),
            None => rest.split_once('=').unwrap_or((rest, "")),
        };
        entries.push(GitConfigEntry {
            key: key.to_string(),
            value: value.to_string(),
            origin,
        });
    }
    entries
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
}
