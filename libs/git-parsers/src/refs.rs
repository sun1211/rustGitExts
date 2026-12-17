//! Parses `for-each-ref --format=<REF_FORMAT>` output: one `<objectId>\t<refname>` line per ref.
//! Ported: $SRC packages/core/src/git/parsers/refs.ts.

use crate::text::decode;
use gx_git_model::{create_git_ref, try_parse_object_id, GitRef};

const REMOTES_PREFIX: &str = "refs/remotes/";

/// `refs/remotes/<remote>/<branch>` → `<remote>`; `""` for any other ref.
fn remote_name(complete_name: &str) -> &str {
    let Some(rest) = complete_name.strip_prefix(REMOTES_PREFIX) else {
        return "";
    };
    // The remote ends at the first slash (a remote name itself has none).
    rest.split_once('/').map_or(rest, |(remote, _)| remote)
}

/// One [`GitRef`] per well-formed line; blank lines, lines without a tab, bad ids and empty names are skipped.
pub fn parse_for_each_ref_output(bytes: &[u8]) -> Vec<GitRef> {
    let text = decode(bytes);
    let mut refs = Vec::new();
    for line in text.split('\n') {
        // 1. Blank or tab-less lines carry nothing.
        let Some((id_text, complete_name)) = line.split_once('\t') else {
            continue;
        };
        // 2. The id must be valid and the ref name non-empty.
        let Some(object_id) = try_parse_object_id(id_text) else {
            continue;
        };
        if complete_name.is_empty() {
            continue;
        }
        refs.push(create_git_ref(
            object_id,
            complete_name,
            remote_name(complete_name),
        ));
    }
    refs
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_git_model::RefKind;

    const H: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    // Ported: $SRC test/git/parsers/refs.test.ts
    #[test]
    fn parsers_a_refs_parses_a_head_a_remote_and_a_tag() {
        let text = [
            format!("{H}\trefs/heads/main"),
            format!("{H}\trefs/remotes/origin/main"),
            format!("{H}\trefs/tags/v1"),
        ]
        .join("\n");
        let refs = parse_for_each_ref_output(text.as_bytes());
        assert_eq!(refs.len(), 3);
        assert_eq!((refs[0].kind, refs[0].name.as_str()), (RefKind::Head, "main"));
        assert_eq!(
            (refs[1].kind, refs[1].name.as_str(), refs[1].remote.as_str()),
            (RefKind::Remote, "origin/main", "origin")
        );
        assert_eq!((refs[2].kind, refs[2].name.as_str()), (RefKind::Tag, "v1"));
    }

    #[test]
    fn parsers_a_refs_skips_blank_lines_and_lines_without_a_tab() {
        let text = format!("\n{H}\trefs/heads/main\n\nmalformed-line");
        assert_eq!(parse_for_each_ref_output(text.as_bytes()).len(), 1);
    }

    // Edge (P1-07): empty output, bad id, empty name, remote without a branch part, non-UTF-8 name.
    #[test]
    fn parsers_a_refs_edge_cases() {
        assert!(parse_for_each_ref_output(b"").is_empty());
        assert!(parse_for_each_ref_output(b"nothex\trefs/heads/x").is_empty());
        assert!(parse_for_each_ref_output(format!("{H}\t").as_bytes()).is_empty());
        let r = parse_for_each_ref_output(format!("{H}\trefs/remotes/origin").as_bytes());
        assert_eq!(r[0].remote, "origin");
        let mut raw = format!("{H}\trefs/heads/a").into_bytes();
        raw.push(0xff);
        assert_eq!(parse_for_each_ref_output(&raw)[0].name, "a\u{fffd}");
    }
}
