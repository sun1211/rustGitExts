//! Parses `git ls-tree -z` and `git ls-files --stage -z` output. Ported: $SRC packages/core/src/git/parsers/tree.ts
//! (Original: `GitTreeParser`).

use crate::text::{decode, parse_int, split_nul};
use gx_git_model::{to_relative_path, try_parse_object_id, ObjectId, RelativePath};

/// Kind column of `ls-tree`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeEntryKind {
    Blob,
    Tree,
    Commit,
}

/// One `ls-tree -z` entry: `<mode> <type> <objectId>\t<path>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeEntry {
    pub mode: String,
    pub kind: TreeEntryKind,
    pub object_id: ObjectId,
    pub path: RelativePath,
}

/// Unknown kinds count as blobs (as in the original).
fn parse_kind(kind: &str) -> TreeEntryKind {
    match kind {
        "tree" => TreeEntryKind::Tree,
        "commit" => TreeEntryKind::Commit,
        _ => TreeEntryKind::Blob,
    }
}

/// Parses `ls-tree -z`; entries without a tab or with an invalid id are skipped.
pub fn parse_ls_tree_output(bytes: &[u8]) -> Vec<TreeEntry> {
    let text = decode(bytes);
    let mut entries = Vec::new();
    for token in split_nul(&text) {
        // 1. Header and path are separated by the FIRST tab (a path may itself contain tabs).
        let Some((header, path)) = token.split_once('\t') else {
            continue;
        };
        // 2. `<mode> <type> <objectId>`.
        let mut parts = header.split(' ');
        let (Some(mode), Some(kind)) = (parts.next(), parts.next()) else {
            continue;
        };
        let Some(object_id) = try_parse_object_id(parts.next().unwrap_or("")) else {
            continue;
        };
        entries.push(TreeEntry {
            mode: mode.to_string(),
            kind: parse_kind(kind),
            object_id,
            path: to_relative_path(path),
        });
    }
    entries
}

/// One `ls-files --stage -z` entry: `<mode> <objectId> <stage>\t<path>` (conflict listing).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StagedFileEntry {
    pub mode: String,
    pub object_id: ObjectId,
    pub stage: i64,
    pub path: RelativePath,
}

/// Parses `ls-files --stage -z`; a missing or non-numeric stage reads as 0 (JS `NaN` has no Rust equivalent).
pub fn parse_ls_files_stage_output(bytes: &[u8]) -> Vec<StagedFileEntry> {
    let text = decode(bytes);
    let mut entries = Vec::new();
    for token in split_nul(&text) {
        let Some((header, path)) = token.split_once('\t') else {
            continue;
        };
        let mut parts = header.split(' ');
        let Some(mode) = parts.next() else {
            continue;
        };
        let Some(object_id) = try_parse_object_id(parts.next().unwrap_or("")) else {
            continue;
        };
        entries.push(StagedFileEntry {
            mode: mode.to_string(),
            object_id,
            stage: parse_int(parts.next().unwrap_or("0")).unwrap_or(0),
            path: to_relative_path(path),
        });
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    // Ported: $SRC test/git/parsers/tree.test.ts
    #[test]
    fn parsers_a_tree_parses_a_blob_and_a_tree_entry() {
        let text = [
            format!("100644 blob {H}\tfile.txt"),
            format!("040000 tree {H}\tsrc"),
        ]
        .join("\0")
            + "\0";
        let entries = parse_ls_tree_output(text.as_bytes());
        assert_eq!(entries.len(), 2);
        assert_eq!(
            (
                entries[0].mode.as_str(),
                entries[0].kind,
                entries[0].object_id.as_str(),
                entries[0].path.as_str()
            ),
            ("100644", TreeEntryKind::Blob, H, "file.txt")
        );
        assert_eq!(
            (entries[1].kind, entries[1].path.as_str()),
            (TreeEntryKind::Tree, "src")
        );
    }

    #[test]
    fn parsers_a_tree_parses_a_staged_conflict_entry() {
        let entries = parse_ls_files_stage_output(format!("100644 {H} 2\tconflicted.txt\0").as_bytes());
        assert_eq!(entries.len(), 1);
        assert_eq!(
            (
                entries[0].mode.as_str(),
                entries[0].object_id.as_str(),
                entries[0].stage,
                entries[0].path.as_str()
            ),
            ("100644", H, 2, "conflicted.txt")
        );
    }

    // Edge (P1-07): empty, truncated (no tab / short header), non-UTF-8 path, path with a tab and spaces, commit
    // (submodule) kind, unknown kind.
    #[test]
    fn parsers_a_tree_edge_cases() {
        assert!(parse_ls_tree_output(b"").is_empty());
        assert!(parse_ls_tree_output(format!("100644 blob {H}").as_bytes()).is_empty());
        assert!(parse_ls_tree_output(b"100644\tx\0").is_empty());
        let mut raw = format!("100644 blob {H}\tbad").into_bytes();
        raw.extend([0xff, 0]);
        assert_eq!(parse_ls_tree_output(&raw)[0].path.as_str(), "bad\u{fffd}");
        let e = parse_ls_tree_output(format!("160000 commit {H}\ta b\tc\0").as_bytes());
        assert_eq!((e[0].kind, e[0].path.as_str()), (TreeEntryKind::Commit, "a b\tc"));
        let e = parse_ls_tree_output(format!("100644 weird {H}\tx\0").as_bytes());
        assert_eq!(e[0].kind, TreeEntryKind::Blob);
        assert_eq!(
            parse_ls_files_stage_output(format!("100644 {H}\tx\0").as_bytes())[0].stage,
            0
        );
    }
}
