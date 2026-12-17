//! Parses `git fsck` output lines such as `dangling commit <sha>`, `unreachable blob <sha>`, `missing tree <sha>`;
//! every other line (progress, notices) is ignored. Ported: $SRC packages/core/src/git/parsers/fsck.ts
//! (Original: `FormVerify.LostObject`).

use crate::text::{decode, is_js_space};

/// What fsck says about the object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsckState {
    Dangling,
    Unreachable,
    Missing,
}

/// The object's type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsckObjectType {
    Commit,
    Blob,
    Tree,
    Tag,
}

/// One reported object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FsckObject {
    pub state: FsckState,
    pub kind: FsckObjectType,
    pub object_id: String,
}

/// `<state> <type> <40..64 hex>` at the start of a (trimmed) line; anything may follow the id.
fn parse_line(line: &str) -> Option<FsckObject> {
    let (state_word, rest) = line.split_once(' ')?;
    let state = match state_word {
        "dangling" => FsckState::Dangling,
        "unreachable" => FsckState::Unreachable,
        "missing" => FsckState::Missing,
        _ => return None,
    };
    let (type_word, rest) = rest.split_once(' ')?;
    let kind = match type_word {
        "commit" => FsckObjectType::Commit,
        "blob" => FsckObjectType::Blob,
        "tree" => FsckObjectType::Tree,
        "tag" => FsckObjectType::Tag,
        _ => return None,
    };
    // The id is the first 40..=64 hex digits (the original regexp has no end anchor, so extra hex is cut at 64).
    let hex_len = rest
        .bytes()
        .take_while(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        .count();
    if hex_len < 40 {
        return None;
    }
    Some(FsckObject {
        state,
        kind,
        object_id: rest[..hex_len.min(64)].to_string(),
    })
}

/// One [`FsckObject`] per object line; notices and progress are dropped.
pub fn parse_fsck_output(bytes: &[u8]) -> Vec<FsckObject> {
    let text = decode(bytes);
    text.split('\n')
        .filter_map(|line| parse_line(line.trim_matches(is_js_space)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    // Ported: $SRC test/git/parsers/fsck.test.ts
    #[test]
    fn parsers_b_fsck_keeps_object_lines_and_ignores_notices() {
        let text = format!(
            "Checking object directories: 100%\nnotice: HEAD points to an unborn branch\ndangling commit {A}\nunreachable blob {B}\nmissing tree {A}\n"
        );
        let o = parse_fsck_output(text.as_bytes());
        let rows: Vec<(FsckState, FsckObjectType, &str)> = o
            .iter()
            .map(|x| (x.state, x.kind, x.object_id.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                (FsckState::Dangling, FsckObjectType::Commit, A),
                (FsckState::Unreachable, FsckObjectType::Blob, B),
                (FsckState::Missing, FsckObjectType::Tree, A),
            ]
        );
    }

    // Edge (P1-08): CRLF, trailing text after the id, short id, unknown state/type, empty input.
    #[test]
    fn parsers_b_fsck_edge_cases() {
        let o = parse_fsck_output(format!("dangling tag {A} extra words\r\n").as_bytes());
        assert_eq!((o[0].kind, o[0].object_id.as_str()), (FsckObjectType::Tag, A));
        assert!(parse_fsck_output(b"dangling commit abc123").is_empty());
        assert!(parse_fsck_output(format!("lost commit {A}").as_bytes()).is_empty());
        assert!(parse_fsck_output(format!("dangling ref {A}").as_bytes()).is_empty());
        assert!(parse_fsck_output(b"").is_empty());
    }
}
