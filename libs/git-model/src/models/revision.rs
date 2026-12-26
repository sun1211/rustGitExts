//! Revisions. Ported: $SRC packages/core/src/domain/models/revision.ts (Original: GitRevision).

use super::refs::GitRef;
use crate::primitives::ObjectId;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// A single revision (commit, or an artificial WorkTree / Index / stash row).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitRevision {
    pub object_id: ObjectId,
    pub refs: Vec<GitRef>,
    /// `None` when parents have not been read yet (distinct from an empty list = no parents).
    pub parent_ids: Option<Vec<ObjectId>>,
    pub tree_id: Option<ObjectId>,
    /// The names and addresses are shared: a long history has few of them and names them again in every commit.
    pub author: Option<Arc<str>>,
    pub author_email: Option<Arc<str>>,
    /// Unix seconds; 0 means "not set".
    pub author_unix_time: i64,
    pub committer: Option<Arc<str>>,
    pub committer_email: Option<Arc<str>>,
    pub commit_unix_time: i64,
    pub subject: String,
    /// Full message excluding notes. `None` when not loaded and the message is multi-line.
    pub body: Option<String>,
    pub has_multi_line_message: bool,
    /// `body` holds only the first lines of the message (a list page trimmed by [`preview_revision_body`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_body_truncated: bool,
    /// `None` = not loaded yet; `Some("")` = loaded and empty.
    pub notes: Option<String>,
    pub is_autostash: bool,
    /// Set for stash entries, e.g. `stash@{0}`.
    pub reflog_selector: Option<String>,
}

/// True when `id` is a 40-char lowercase hex string.
pub fn is_full_sha1_hash(id: &str) -> bool {
    id.len() == 40
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl GitRevision {
    /// True for the WorkTree / Index / CombinedDiff synthetic rows shown above real commits.
    pub fn is_artificial(&self) -> bool {
        self.object_id.is_artificial()
    }

    /// True for a stash entry (Original: GitRevision.IsStash: the reflog selector is set).
    pub fn is_stash(&self) -> bool {
        self.reflog_selector.is_some()
    }

    /// True when the revision has at least one parent.
    pub fn has_parent(&self) -> bool {
        self.parent_ids.as_ref().is_some_and(|p| !p.is_empty())
    }

    /// The first parent id, or `None` for a root commit / not-yet-loaded parents.
    pub fn first_parent_id(&self) -> Option<&ObjectId> {
        self.parent_ids.as_ref().and_then(|p| p.first())
    }

    /// The body to show: the stored body, or the subject when the message is a single line.
    pub fn body_or_subject(&self) -> Option<&str> {
        match &self.body {
            Some(b) => Some(b),
            None if self.has_multi_line_message => None,
            None => Some(&self.subject),
        }
    }

    /// The author time in unix seconds, or `None` when unset (0).
    pub fn author_time(&self) -> Option<i64> {
        (self.author_unix_time != 0).then_some(self.author_unix_time)
    }

    /// The commit time in unix seconds, or `None` when unset (0).
    pub fn commit_time(&self) -> Option<i64> {
        (self.commit_unix_time != 0).then_some(self.commit_unix_time)
    }
}

/// Lines a list page keeps of each message.
pub const BODY_PREVIEW_MAX_LINES: usize = 8;
/// UTF-16 units a list page keeps of each message (the `$SRC` limit counts JS string units).
pub const BODY_PREVIEW_MAX_CHARS: usize = 800;

/// Byte offset of the first character that would start at UTF-16 unit `limit`, or `None` when shorter.
fn byte_at_utf16_unit(text: &str, limit: usize) -> Option<usize> {
    let mut units = 0;
    for (byte, ch) in text.char_indices() {
        // 1. Stop before a char that would cross the limit (never split a surrogate pair).
        if units + ch.len_utf16() > limit {
            return Some(byte);
        }
        units += ch.len_utf16();
    }
    None
}

/// `revision` with its body cut to a short preview, flagged `is_body_truncated` when anything was cut.
/// A history page carries thousands of revisions; views that need the whole message read that commit.
pub fn preview_revision_body(revision: &GitRevision) -> GitRevision {
    let Some(body) = &revision.body else {
        return revision.clone();
    };
    // 1. Cut at the line limit: find the 8th newline (search restarts after each one found).
    let mut end: Option<usize> = Some(0);
    for line in 0..BODY_PREVIEW_MAX_LINES {
        let Some(from) = end else { break };
        let start = if line == 0 { 0 } else { from + 1 };
        end = body
            .get(start..)
            .and_then(|rest| rest.find('\n'))
            .map(|i| start + i);
    }
    let line_cut = end.unwrap_or(body.len());
    // 2. Cut at the character limit; the shorter of the two wins.
    let char_cut = byte_at_utf16_unit(body, BODY_PREVIEW_MAX_CHARS).unwrap_or(body.len());
    let cut = line_cut.min(char_cut);
    // 3. Nothing to cut: return the same content, not flagged.
    if cut >= body.len() {
        return revision.clone();
    }
    GitRevision {
        body: Some(body[..cut].to_string()),
        is_body_truncated: true,
        ..revision.clone()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::primitives::parse_object_id;

    pub(crate) fn make_revision() -> GitRevision {
        GitRevision {
            object_id: parse_object_id(&"a".repeat(40)).unwrap(),
            refs: vec![],
            parent_ids: None,
            tree_id: None,
            author: None,
            author_email: None,
            author_unix_time: 0,
            committer: None,
            committer_email: None,
            commit_unix_time: 0,
            subject: String::new(),
            body: None,
            has_multi_line_message: false,
            is_body_truncated: false,
            notes: None,
            is_autostash: false,
            reflog_selector: None,
        }
    }

    // Ported: $SRC test/domain/models/revision.test.ts
    #[test]
    fn full_sha1_accepts_lowercase_40() {
        assert!(is_full_sha1_hash(&"a".repeat(40)));
    }

    #[test]
    fn full_sha1_rejects_uppercase_or_wrong_length() {
        assert!(!is_full_sha1_hash(&"A".repeat(40)));
        assert!(!is_full_sha1_hash(&"a".repeat(39)));
    }

    #[test]
    fn artificial_revision_work_tree_true_real_false() {
        let mut r = make_revision();
        assert!(!r.is_artificial());
        r.object_id = ObjectId::work_tree();
        assert!(r.is_artificial());
    }

    #[test]
    fn stash_revision_by_reflog_selector() {
        let mut r = make_revision();
        assert!(!r.is_stash());
        r.reflog_selector = Some("stash@{0}".into());
        assert!(r.is_stash());
    }

    #[test]
    fn parents_not_loaded_vs_loaded() {
        let mut r = make_revision();
        assert!(!r.has_parent());
        assert!(r.first_parent_id().is_none());
        let parent = parse_object_id(&"b".repeat(40)).unwrap();
        r.parent_ids = Some(vec![parent.clone()]);
        assert!(r.has_parent());
        assert_eq!(r.first_parent_id(), Some(&parent));
    }

    #[test]
    fn body_stored_wins() {
        let mut r = make_revision();
        r.body = Some("explicit body".into());
        assert_eq!(r.body_or_subject(), Some("explicit body"));
    }

    #[test]
    fn body_falls_back_to_subject_for_single_line() {
        let mut r = make_revision();
        r.subject = "fix: bug".into();
        assert_eq!(r.body_or_subject(), Some("fix: bug"));
    }

    #[test]
    fn body_unloaded_multi_line_is_none() {
        let mut r = make_revision();
        r.subject = "fix: bug".into();
        r.has_multi_line_message = true;
        assert_eq!(r.body_or_subject(), None);
    }

    #[test]
    fn author_time_unset_and_set() {
        let mut r = make_revision();
        assert_eq!(r.author_time(), None);
        r.author_unix_time = 1_700_000_000;
        assert_eq!(r.author_time(), Some(1_700_000_000));
    }

    // Ported: $SRC test/domain/revision-preview.test.ts
    fn with_body(body: Option<&str>) -> GitRevision {
        let mut r = make_revision();
        r.subject = "Subject".into();
        r.body = body.map(String::from);
        r.has_multi_line_message = body.is_some();
        r
    }

    #[test]
    fn preview_leaves_short_message_untouched() {
        let r = with_body(Some("Subject\n\nOne line of detail."));
        assert_eq!(preview_revision_body(&r), r);
    }

    #[test]
    fn preview_leaves_missing_body_untouched() {
        let r = with_body(None);
        assert_eq!(preview_revision_body(&r), r);
    }

    #[test]
    fn preview_keeps_first_lines_of_long_message() {
        let lines: Vec<String> = (0..20).map(|i| format!("line {i}")).collect();
        let p = preview_revision_body(&with_body(Some(&lines.join("\n"))));
        assert_eq!(p.body, Some(lines[..BODY_PREVIEW_MAX_LINES].join("\n")));
        assert!(p.is_body_truncated);
    }

    #[test]
    fn preview_cuts_long_lines_at_char_limit() {
        let p = preview_revision_body(&with_body(Some(&format!("Subject\n\n{}", "x".repeat(5000)))));
        assert_eq!(p.body.as_deref().map(str::len), Some(BODY_PREVIEW_MAX_CHARS));
        assert!(p.is_body_truncated);
    }

    #[test]
    fn preview_keeps_message_of_exactly_line_limit() {
        let body: Vec<String> = (0..BODY_PREVIEW_MAX_LINES).map(|i| format!("l{i}")).collect();
        let r = with_body(Some(&body.join("\n")));
        assert_eq!(preview_revision_body(&r), r);
    }

    // Edge: a surrogate pair straddling the limit is dropped whole, never split (multi-byte safe).
    #[test]
    fn preview_never_splits_a_character() {
        let body = format!("{}😀tail", "x".repeat(BODY_PREVIEW_MAX_CHARS - 1));
        let p = preview_revision_body(&with_body(Some(&body)));
        assert_eq!(p.body.as_deref().map(str::len), Some(BODY_PREVIEW_MAX_CHARS - 1));
    }
}
