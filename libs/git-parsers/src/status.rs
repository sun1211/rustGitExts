//! Parses `git status --porcelain=2 -z` output (convention §11.2: the only status format core parses).
//! Ported: $SRC packages/core/src/git/parsers/status.ts (Original: `GetAllChangedFilesOutputParser`).
//!
//! Records are NUL separated. A rename/copy record consumes a SECOND NUL token (the original path) right after
//! it; every other record is a single token.

use crate::text::{decode, skip_chars, split_nul};
use gx_git_model::{compute_item_status_path, try_parse_object_id, GitItemStatus, StagedStatus};

/// What one status-code character (X or Y) switches on.
#[derive(Clone, Copy, Default)]
struct CharFlags {
    is_new: bool,
    is_deleted: bool,
    is_changed: bool,
    is_renamed: bool,
    is_copied: bool,
}

/// Maps one porcelain v2 code character to its flags (`.`, ` ` and anything unknown switch nothing on).
fn map_status_char(code: char) -> CharFlags {
    let mut flags = CharFlags::default();
    match code {
        'M' | 'T' => flags.is_changed = true,
        'A' => flags.is_new = true,
        'D' => flags.is_deleted = true,
        'R' => flags.is_renamed = true,
        'C' => flags.is_copied = true,
        _ => {}
    }
    flags
}

/// Fields that differ between the entries a record can produce.
#[derive(Default)]
struct Extra {
    old_name: Option<String>,
    tree_id: Option<gx_git_model::ObjectId>,
    rename_copy_percentage: Option<String>,
    is_tracked_override: Option<bool>,
    is_ignored: bool,
    is_unmerged: bool,
    is_submodule: bool,
    is_dirty: bool,
}

fn make_status(name: &str, staged: StagedStatus, flags: CharFlags, extra: Extra) -> GitItemStatus {
    GitItemStatus {
        name: name.to_string(),
        old_name: extra.old_name,
        path: compute_item_status_path(name),
        tree_id: extra.tree_id,
        rename_copy_percentage: extra.rename_copy_percentage,
        staged,
        is_tracked: extra.is_tracked_override.unwrap_or(true),
        is_deleted: flags.is_deleted,
        is_changed: flags.is_changed,
        is_new: flags.is_new,
        is_ignored: extra.is_ignored,
        is_renamed: flags.is_renamed,
        is_copied: flags.is_copied,
        is_unmerged: extra.is_unmerged,
        is_submodule: extra.is_submodule,
        is_dirty: extra.is_dirty,
        ..Default::default()
    }
}

/// `sub` is 4 chars: `N...` (not a submodule) or `S<C><M><U>` (commit / modified / untracked changed).
fn parse_submodule_flags(sub: &str) -> (bool, bool) {
    let is_submodule = sub.starts_with('S');
    (is_submodule, is_submodule && skip_chars(sub, 1) != "...")
}

/// Splits the first `count` space-separated fields off `line` and returns them with the remainder (a path that may
/// itself contain spaces, so splitting stops after exactly `count` fields).
fn split_leading_fields(line: &str, count: usize) -> (Vec<&str>, &str) {
    let mut fields = Vec::with_capacity(count);
    let mut rest = line;
    for _ in 0..count {
        let Some((field, tail)) = rest.split_once(' ') else {
            break;
        };
        fields.push(field);
        rest = tail;
    }
    (fields, rest)
}

/// Entries of an ordinary (`1`) or rename/copy (`2`) record: `<kind> XY sub mH mI mW hH hI [Xscore] <path>`.
fn parse_ordinary_record(line: &str, orig_path: Option<&str>) -> Vec<GitItemStatus> {
    // 1. Kind "1" has 8 fields before the path, kind "2" has 9 (the extra rename/copy score).
    let field_count = if line.starts_with("2 ") { 9 } else { 8 };
    let (parts, path) = split_leading_fields(line, field_count);
    // 2. parts = [kind, XY, sub, mH, mI, mW, hH, hI, score]; missing fields fall back to "unmodified".
    let xy = parts.get(1).copied().unwrap_or("");
    let mut codes = xy.chars();
    let x = codes.next().unwrap_or('.');
    let y = codes.next().unwrap_or('.');
    let (is_submodule, is_dirty) = parse_submodule_flags(parts.get(2).copied().unwrap_or("N..."));
    let tree_id = try_parse_object_id(parts.get(6).copied().unwrap_or(""));
    // The score is `<letter><percent>` (e.g. `R100`); the UI shows the percent.
    let percentage = parts.get(8).map(|score| skip_chars(score, 1));
    let extra = |with_tree: bool| Extra {
        old_name: orig_path.map(String::from),
        tree_id: if with_tree { tree_id.clone() } else { None },
        rename_copy_percentage: percentage.clone(),
        is_submodule,
        is_dirty,
        ..Default::default()
    };
    let mut results = Vec::new();
    // 3. Index (staged) side: only when the index differs from HEAD.
    if x != '.' && x != ' ' {
        results.push(make_status(
            path,
            StagedStatus::Index,
            map_status_char(x),
            extra(true),
        ));
    }
    // 4. Work-tree (unstaged) side: only when the work tree differs from the index.
    if y != '.' && y != ' ' {
        results.push(make_status(
            path,
            StagedStatus::WorkTree,
            map_status_char(y),
            extra(false),
        ));
    }
    results
}

/// `u XY sub m1 m2 m3 mW h1 h2 h3 <path>`: 10 leading fields, then the path.
fn parse_unmerged_record(line: &str) -> GitItemStatus {
    let (_, path) = split_leading_fields(line, 10);
    make_status(
        path,
        StagedStatus::Unset,
        CharFlags::default(),
        Extra {
            is_unmerged: true,
            ..Default::default()
        },
    )
}

/// Parses `-z`-terminated `git status --porcelain=2` output into changed-file entries.
pub fn parse_status_porcelain_v2(bytes: &[u8]) -> Vec<GitItemStatus> {
    let text = decode(bytes);
    let tokens = split_nul(&text);
    let mut results = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let token = tokens[i];
        match token.chars().next() {
            Some('1') => results.extend(parse_ordinary_record(token, None)),
            Some('2') => {
                // A rename/copy record's original path is the NEXT NUL-separated token.
                i += 1;
                results.extend(parse_ordinary_record(token, tokens.get(i).copied()));
            }
            Some('u') => results.push(parse_unmerged_record(token)),
            Some('?') => results.push(make_status(
                &skip_chars(token, 2),
                StagedStatus::WorkTree,
                CharFlags {
                    is_new: true,
                    ..Default::default()
                },
                Extra {
                    is_tracked_override: Some(false),
                    ..Default::default()
                },
            )),
            Some('!') => results.push(make_status(
                &skip_chars(token, 2),
                StagedStatus::None,
                CharFlags::default(),
                Extra {
                    is_tracked_override: Some(false),
                    is_ignored: true,
                    ..Default::default()
                },
            )),
            // Blank or unrecognized token (e.g. a `# branch.*` header that slipped through): nothing to add.
            _ => {}
        }
        i += 1;
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &str = "1111111111111111111111111111111111111111";
    const I: &str = "2222222222222222222222222222222222222222";

    fn parse(line: &str) -> Vec<GitItemStatus> {
        parse_status_porcelain_v2(format!("{line}\0").as_bytes())
    }

    // Ported: $SRC test/git/parsers/status.test.ts
    #[test]
    fn parsers_a_status_index_only() {
        let e = parse(&format!("1 M. N... 100644 100644 100644 {H} {I} file.txt"));
        assert_eq!(e.len(), 1);
        assert_eq!(
            (e[0].name.as_str(), e[0].staged, e[0].is_changed),
            ("file.txt", StagedStatus::Index, true)
        );
    }

    #[test]
    fn parsers_a_status_worktree_only() {
        let e = parse(&format!("1 .M N... 100644 100644 100644 {H} {I} file.txt"));
        assert_eq!(e.len(), 1);
        assert_eq!((e[0].staged, e[0].is_changed), (StagedStatus::WorkTree, true));
    }

    #[test]
    fn parsers_a_status_both_sides_emit_two_entries() {
        let e = parse(&format!("1 MM N... 100644 100644 100644 {H} {I} file.txt"));
        let staged: Vec<StagedStatus> = e.iter().map(|x| x.staged).collect();
        assert_eq!(staged, [StagedStatus::Index, StagedStatus::WorkTree]);
    }

    #[test]
    fn parsers_a_status_added_file() {
        let zero = "0".repeat(40);
        let e = parse(&format!("1 A. N... 000000 100644 100644 {zero} {I} new.txt"));
        assert_eq!((e[0].is_new, e[0].staged), (true, StagedStatus::Index));
    }

    #[test]
    fn parsers_a_status_rename_consumes_the_following_token() {
        let line = format!("2 R. N... 100644 100644 100644 {H} {I} R100 new.txt");
        let e = parse_status_porcelain_v2(format!("{line}\0old.txt\0").as_bytes());
        assert_eq!(e.len(), 1);
        assert_eq!(
            (
                e[0].name.as_str(),
                e[0].old_name.as_deref(),
                e[0].is_renamed,
                e[0].rename_copy_percentage.as_deref()
            ),
            ("new.txt", Some("old.txt"), true, Some("100"))
        );
    }

    #[test]
    fn parsers_a_status_unmerged_entry() {
        let e = parse(&format!(
            "u UU N... 100644 100644 100644 100644 {H} {H} {I} conflicted.txt"
        ));
        assert_eq!(
            (e[0].name.as_str(), e[0].is_unmerged, e[0].staged),
            ("conflicted.txt", true, StagedStatus::Unset)
        );
    }

    #[test]
    fn parsers_a_status_untracked_entry() {
        let e = parse("? untracked.txt");
        assert_eq!(
            (e[0].name.as_str(), e[0].is_new, e[0].is_tracked, e[0].staged),
            ("untracked.txt", true, false, StagedStatus::WorkTree)
        );
    }

    #[test]
    fn parsers_a_status_ignored_entry() {
        let e = parse("! ignored.txt");
        assert_eq!(
            (e[0].name.as_str(), e[0].is_ignored, e[0].is_tracked),
            ("ignored.txt", true, false)
        );
    }

    #[test]
    fn parsers_a_status_submodule_flags() {
        let e = parse(&format!("1 .M SC.. 160000 160000 160000 {H} {I} sub"));
        assert_eq!((e[0].is_submodule, e[0].is_dirty), (true, true));
    }

    #[test]
    fn parsers_a_status_empty_input() {
        assert!(parse_status_porcelain_v2(b"").is_empty());
    }

    // Edge (P1-07): a clean submodule (`S...`) is not dirty; a path with spaces and unicode survives; a rename with
    // a missing original path does not panic; a truncated record and non-UTF-8 path degrade instead of failing;
    // a `# branch` header token is ignored; the staged side carries the tree id, the work-tree side does not.
    #[test]
    fn parsers_a_status_edge_cases() {
        let clean = parse(&format!("1 .M S... 160000 160000 160000 {H} {I} sub"));
        assert_eq!((clean[0].is_submodule, clean[0].is_dirty), (true, false));

        let spaced = parse(&format!(
            "1 .M N... 100644 100644 100644 {H} {I} dir with space/功能.txt"
        ));
        assert_eq!(spaced[0].name, "dir with space/功能.txt");
        assert_eq!(spaced[0].path.as_str(), "dir with space");

        let lone_rename = parse(&format!("2 R. N... 100644 100644 100644 {H} {I} R50 new.txt"));
        assert_eq!(lone_rename[0].old_name, None);
        assert_eq!(lone_rename[0].rename_copy_percentage.as_deref(), Some("50"));

        assert!(parse("1 M.").is_empty()); // XY field missing: reads as unmodified, same as $SRC
        assert!(parse("1").is_empty());
        assert!(parse("# branch.oid abc").is_empty());

        let mut raw = b"? bad".to_vec();
        raw.extend([0xff, 0]);
        assert_eq!(parse_status_porcelain_v2(&raw)[0].name, "bad\u{fffd}");

        let both = parse(&format!("1 MM N... 100644 100644 100644 {H} {I} f"));
        assert!(both[0].tree_id.is_some() && both[1].tree_id.is_none());
    }
}
