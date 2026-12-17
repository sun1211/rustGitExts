//! Parses `git submodule status --recursive` and `.gitmodules` config output.
//! Ported: $SRC packages/core/src/git/parsers/submodule.ts.

use crate::text::{decode, is_js_space, split_nul};
use gx_git_model::{to_relative_path, try_parse_object_id, Submodule, SubmoduleState};
use std::collections::BTreeMap;

fn state_from_prefix(prefix: char) -> SubmoduleState {
    match prefix {
        '-' => SubmoduleState::NotInitialized,
        '+' => SubmoduleState::DifferentCommit,
        'U' => SubmoduleState::MergeConflicts,
        _ => SubmoduleState::UpToDate,
    }
}

/// One status line `<prefix><commit> <path> [(<describe>)]` as `(prefix, commit, path)`, or `None`. Same language
/// as the original regexp `^([-+U ])([0-9a-f]{40,64}) (\S+)(?: \((.+)\))?$`, written by hand.
fn split_status_line(line: &str) -> Option<(char, &str, &str)> {
    // 1. Prefix: one of `-`, `+`, `U` or a space.
    let prefix = line
        .chars()
        .next()
        .filter(|c| matches!(c, '-' | '+' | 'U' | ' '))?;
    let rest = &line[prefix.len_utf8()..];
    // 2. Commit: 40..=64 lowercase hex digits, then a space. (A longer run cannot match: the next char must be a
    //    space, so the regexp cannot give digits back.)
    let hex_len = rest
        .bytes()
        .take_while(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        .count();
    if !(40..=64).contains(&hex_len) || rest.as_bytes().get(hex_len) != Some(&b' ') {
        return None;
    }
    let commit = &rest[..hex_len];
    let after = &rest[hex_len + 1..];
    // 3. Path: the maximal run of non-white-space characters (at least one).
    let path_len = after
        .char_indices()
        .find(|(_, c)| is_js_space(*c))
        .map_or(after.len(), |(at, _)| at);
    if path_len == 0 {
        return None;
    }
    let path = &after[..path_len];
    let tail = &after[path_len..];
    // 4. Optional ` (<describe>)` closes the line; `.+` needs one character and no line terminator.
    let describe_ok = || {
        tail.strip_prefix(" (")
            .and_then(|t| t.strip_suffix(')'))
            .is_some_and(|d| !d.is_empty() && !d.contains(['\r', '\u{2028}', '\u{2029}']))
    };
    (tail.is_empty() || describe_ok()).then_some((prefix, commit, path))
}

/// Parses `git submodule status` output. The leading character is meaningful (it is the status prefix), so only a
/// trailing `\r` is stripped. Lines that do not match, or whose commit is not a valid object id (e.g. 41 digits),
/// are skipped.
pub fn parse_submodule_status_output(bytes: &[u8]) -> Vec<Submodule> {
    let text = decode(bytes);
    let mut results = Vec::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if line.trim_matches(is_js_space).is_empty() {
            continue;
        }
        let Some((prefix, commit, path)) = split_status_line(line) else {
            continue;
        };
        let Some(commit_id) = try_parse_object_id(commit) else {
            continue;
        };
        results.push(Submodule {
            name: path.to_string(),
            path: to_relative_path(path),
            url: None,
            state: state_from_prefix(prefix),
            commit_id,
            expected_commit_id: None,
            is_dirty: prefix == '+',
        });
    }
    results
}

/// `-z` emits `key=value`, or `key\nvalue` when the value has an embedded newline (same rule as `config.rs`).
fn split_config_token(token: &str) -> (&str, &str) {
    match token.split_once('\n') {
        Some(pair) => pair,
        None => token.split_once('=').unwrap_or((token, "")),
    }
}

/// `submodule.<name>.<path|url|branch>` → (`<name>`, field). The name is greedy: it may itself contain dots.
fn split_gitmodules_key(key: &str) -> Option<(&str, &str)> {
    let inner = key.strip_prefix("submodule.")?;
    ["path", "url", "branch"].into_iter().find_map(|field| {
        let name = inner.strip_suffix(field)?.strip_suffix('.')?;
        (!name.is_empty()).then_some((name, field))
    })
}

/// Maps each submodule's checked-out PATH to its URL. `.gitmodules` keys a submodule by its declared NAME, which
/// can differ from where it is checked out, so the name is resolved to its `path=` first and the `url=` is then
/// attached to that path.
pub fn parse_gitmodules_urls(bytes: &[u8]) -> BTreeMap<String, String> {
    let text = decode(bytes);
    let mut paths_by_name: BTreeMap<String, String> = BTreeMap::new();
    let mut urls_by_name: BTreeMap<String, String> = BTreeMap::new();
    for token in split_nul(&text).into_iter().filter(|t| !t.is_empty()) {
        let (key, value) = split_config_token(token);
        let Some((name, field)) = split_gitmodules_key(key) else {
            continue;
        };
        match field {
            "path" => {
                paths_by_name.insert(name.to_string(), to_relative_path(value).as_str().to_string());
            }
            "url" => {
                urls_by_name.insert(name.to_string(), value.to_string());
            }
            // `branch` is recognised but not needed here.
            _ => {}
        }
    }
    let mut urls_by_path = BTreeMap::new();
    for (name, path) in paths_by_name {
        if let Some(url) = urls_by_name.get(&name) {
            urls_by_path.insert(path, url.clone());
        }
    }
    urls_by_path
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    // Ported: $SRC test/git/parsers/submodule.test.ts
    #[test]
    fn parsers_a_submodule_up_to_date() {
        let s = parse_submodule_status_output(format!(" {H} libs/foo (heads/main)").as_bytes());
        assert_eq!(
            (s[0].path.as_str(), s[0].state, s[0].commit_id.as_str()),
            ("libs/foo", SubmoduleState::UpToDate, H)
        );
    }

    #[test]
    fn parsers_a_submodule_not_initialized() {
        let s = parse_submodule_status_output(format!("-{H} libs/foo").as_bytes());
        assert_eq!(s[0].state, SubmoduleState::NotInitialized);
    }

    #[test]
    fn parsers_a_submodule_dirty_different_commit() {
        let s = parse_submodule_status_output(format!("+{H} libs/foo (heads/main)").as_bytes());
        assert_eq!(
            (s[0].state, s[0].is_dirty),
            (SubmoduleState::DifferentCommit, true)
        );
    }

    #[test]
    fn parsers_a_submodule_merge_conflict() {
        let s = parse_submodule_status_output(format!("U{H} libs/foo").as_bytes());
        assert_eq!(s[0].state, SubmoduleState::MergeConflicts);
    }

    #[test]
    fn parsers_a_submodule_gitmodules_maps_path_to_url() {
        let urls = parse_gitmodules_urls(
            b"submodule.foo.path=libs/foo\0submodule.foo.url=https://example.com/foo.git\0",
        );
        assert_eq!(
            urls.get("libs/foo").map(String::as_str),
            Some("https://example.com/foo.git")
        );
    }

    #[test]
    fn parsers_a_submodule_gitmodules_resolves_several_independently() {
        let text = "submodule.foo.path=libs/foo\0submodule.foo.url=https://example.com/foo.git\0\
                    submodule.bar.path=vendor/bar\0submodule.bar.url=git@example.com:bar.git\0";
        let urls = parse_gitmodules_urls(text.as_bytes());
        assert_eq!(
            urls.get("libs/foo").map(String::as_str),
            Some("https://example.com/foo.git")
        );
        assert_eq!(
            urls.get("vendor/bar").map(String::as_str),
            Some("git@example.com:bar.git")
        );
    }

    #[test]
    fn parsers_a_submodule_gitmodules_name_differs_from_path() {
        let text = "submodule.renamed-name.path=libs/actual-path\0submodule.renamed-name.url=https://example.com/foo.git\0";
        let urls = parse_gitmodules_urls(text.as_bytes());
        assert_eq!(
            urls.get("libs/actual-path").map(String::as_str),
            Some("https://example.com/foo.git")
        );
        assert!(!urls.contains_key("renamed-name"));
    }

    #[test]
    fn parsers_a_submodule_gitmodules_ignores_unrelated_keys_and_empty_input() {
        assert!(parse_gitmodules_urls(b"").is_empty());
        assert!(parse_gitmodules_urls(b"core.bare=false\0submodule.foo.branch=main\0").is_empty());
    }

    // Edge (P1-07): CRLF, blank lines, a 41-digit commit (not an id) is skipped without losing its neighbours,
    // a sha256 (64) id parses, an uppercase id does not match, a name with dots, a describe without a closing
    // bracket, a path with unicode.
    #[test]
    fn parsers_a_submodule_edge_cases() {
        let text = format!(
            "\r\n {H} a (x)\r\n\n+{H}1 bad\n-{} sha256\n U{H} up\n",
            "b".repeat(64)
        );
        let s = parse_submodule_status_output(text.as_bytes());
        let paths: Vec<&str> = s.iter().map(|x| x.path.as_str()).collect();
        assert_eq!(paths, ["a", "sha256"]);
        assert!(parse_submodule_status_output(format!(" {} up", H.to_uppercase()).as_bytes()).is_empty());
        assert!(parse_submodule_status_output(format!(" {H} p (open").as_bytes()).is_empty());
        let u = parse_submodule_status_output(format!(" {H} 功能/ü").as_bytes());
        assert_eq!(u[0].path.as_str(), "功能/ü");

        let dots = parse_gitmodules_urls(b"submodule.a.b.path=p\0submodule.a.b.url=u\0");
        assert_eq!(dots.get("p").map(String::as_str), Some("u"));
        let multi = parse_gitmodules_urls(b"submodule.x.path\nline1\nline2\0submodule.x.url=u\0");
        assert_eq!(multi.get("line1\nline2").map(String::as_str), Some("u"));
    }
}
