//! Changed-file entries. Ported: $SRC packages/core/src/domain/models/status.ts (Original: GitItemStatus).

use crate::primitives::{to_relative_path, ObjectId, RelativePath};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// Whether a changed file can be staged (work tree → index), is already staged, or the status does not apply.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StagedStatus {
    #[default]
    Unset,
    None,
    WorkTree,
    Index,
    Unknown,
}

/// A single changed / tracked file entry from status or diff output.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitItemStatus {
    pub name: String,
    pub old_name: Option<String>,
    pub path: RelativePath,
    pub error_message: Option<String>,
    pub tree_id: Option<ObjectId>,
    pub rename_copy_percentage: Option<String>,
    pub staged: StagedStatus,
    pub is_tracked: bool,
    pub is_deleted: bool,
    /// For files: the content changed. For submodules: the pointed-at commit changed.
    pub is_changed: bool,
    pub is_new: bool,
    pub is_ignored: bool,
    pub is_renamed: bool,
    pub is_copied: bool,
    pub is_unmerged: bool,
    pub is_assume_unchanged: bool,
    pub is_skip_worktree: bool,
    pub is_submodule: bool,
    /// Submodule has its own uncommitted changes.
    pub is_dirty: bool,
    /// Not a real git item: a marker row rather than parsed status.
    pub is_status_only: bool,
    /// Computed by `git range-diff`, not native git status.
    pub is_range_diff: bool,
}

/// Parent-directory path for a status entry's `name` (Original: GitItemStatus.Name setter → GetPathEndIndex).
pub fn compute_item_status_path(name: &str) -> RelativePath {
    // 1. Empty name has no parent.
    if name.is_empty() {
        return to_relative_path("");
    }
    // 2. A trailing "/" (directory entries) is not the split point: search before it.
    let search_end = if name.ends_with('/') {
        name.len() - 1
    } else {
        name.len()
    };
    // 3. Split at the last "/" of the remainder.
    match name[..search_end].rfind('/') {
        Some(i) => to_relative_path(&name[..i]),
        None => to_relative_path(""),
    }
}

impl GitItemStatus {
    /// True when the item was added in this (artificial or real) commit.
    pub fn is_added(&self) -> bool {
        self.is_new || self.is_copied
    }

    /// True when the item is yet to be committed (belongs to WorkTree or Index).
    pub fn is_uncommitted(&self) -> bool {
        matches!(self.staged, StagedStatus::WorkTree | StagedStatus::Index)
    }

    /// True when the item is both newly added and not yet committed.
    pub fn is_uncommitted_added(&self) -> bool {
        self.is_uncommitted() && self.is_added()
    }

    /// A copy as if the two sides of the diff were swapped (Original: GitItemStatus.InvertStatus).
    pub fn inverted(&self) -> GitItemStatus {
        // 1. A rename swaps the two names; other statuses keep their name.
        let inverted_name = if self.is_renamed {
            self.old_name.clone().unwrap_or_default()
        } else {
            self.name.clone()
        };
        GitItemStatus {
            old_name: if self.is_renamed {
                Some(self.name.clone())
            } else {
                self.old_name.clone()
            },
            path: compute_item_status_path(&inverted_name),
            name: inverted_name,
            is_new: self.is_deleted,
            is_deleted: self.is_new,
            ..self.clone()
        }
    }
}

/// Orders by `name`, then `old_name` (Original: GitItemStatus.CompareName).
/// Deviation: `localeCompare` (ICU) is approximated by a case-insensitive compare, ties broken by the raw text.
pub fn compare_item_status_name(a: &GitItemStatus, b: &GitItemStatus) -> Ordering {
    fn locale_like(x: &str, y: &str) -> Ordering {
        x.to_lowercase().cmp(&y.to_lowercase()).then_with(|| y.cmp(x))
    }
    locale_like(&a.name, &b.name).then_with(|| {
        locale_like(
            a.old_name.as_deref().unwrap_or(""),
            b.old_name.as_deref().unwrap_or(""),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(name: &str) -> GitItemStatus {
        GitItemStatus {
            name: name.into(),
            path: to_relative_path("src"),
            staged: StagedStatus::None,
            is_tracked: true,
            ..Default::default()
        }
    }

    // Ported: $SRC test/domain/models/status.test.ts
    #[test]
    fn path_of_nested_file() {
        assert_eq!(
            compute_item_status_path("src/domain/file.ts").as_str(),
            "src/domain"
        );
    }

    #[test]
    fn path_of_root_file_and_empty() {
        assert_eq!(compute_item_status_path("file.ts").as_str(), "");
        assert_eq!(compute_item_status_path("").as_str(), "");
    }

    #[test]
    fn path_with_trailing_slash() {
        assert_eq!(compute_item_status_path("src/domain/").as_str(), "src");
    }

    #[test]
    fn added_is_new_or_copied() {
        assert!(GitItemStatus {
            is_new: true,
            ..make("a")
        }
        .is_added());
        assert!(GitItemStatus {
            is_copied: true,
            ..make("a")
        }
        .is_added());
        assert!(!make("a").is_added());
    }

    #[test]
    fn uncommitted_is_work_tree_or_index() {
        assert!(GitItemStatus {
            staged: StagedStatus::WorkTree,
            ..make("a")
        }
        .is_uncommitted());
        assert!(GitItemStatus {
            staged: StagedStatus::Index,
            ..make("a")
        }
        .is_uncommitted());
        assert!(!make("a").is_uncommitted());
    }

    #[test]
    fn uncommitted_added_needs_both() {
        assert!(GitItemStatus {
            staged: StagedStatus::Index,
            is_new: true,
            ..make("a")
        }
        .is_uncommitted_added());
        assert!(!GitItemStatus {
            is_new: true,
            ..make("a")
        }
        .is_uncommitted_added());
    }

    #[test]
    fn invert_rename_swaps_names_and_flags() {
        let s = GitItemStatus {
            is_renamed: true,
            name: "new.ts".into(),
            old_name: Some("old.ts".into()),
            is_new: true,
            ..make("x")
        };
        let i = s.inverted();
        assert_eq!(i.name, "old.ts");
        assert_eq!(i.old_name.as_deref(), Some("new.ts"));
        assert!(!i.is_new);
        assert!(i.is_deleted);
    }

    #[test]
    fn invert_non_rename_keeps_name() {
        let s = GitItemStatus {
            is_new: true,
            ..make("src/file.ts")
        };
        let i = s.inverted();
        assert_eq!(i.name, s.name);
        assert!(!i.is_new);
        assert!(i.is_deleted);
    }

    #[test]
    fn compare_by_name_then_old_name() {
        assert_eq!(compare_item_status_name(&make("a"), &make("b")), Ordering::Less);
        let a = GitItemStatus {
            old_name: Some("a".into()),
            ..make("same")
        };
        let b = GitItemStatus {
            old_name: Some("b".into()),
            ..make("same")
        };
        assert_eq!(compare_item_status_name(&a, &b), Ordering::Less);
    }

    // Edge: JSON field names equal $SRC's camelCase so data files and the control channel agree.
    #[test]
    fn json_uses_camel_case_and_kebab_staged() {
        let s = GitItemStatus {
            staged: StagedStatus::WorkTree,
            is_assume_unchanged: true,
            ..make("a")
        };
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains("\"isAssumeUnchanged\":true"), "{json}");
        assert!(json.contains("\"staged\":\"work-tree\""), "{json}");
    }
}
