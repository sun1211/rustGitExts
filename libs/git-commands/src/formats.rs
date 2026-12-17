//! Contract output formats (architect §9, convention §14): fixed `--pretty=format:` / `--porcelain` strings shared
//! between the commands that request them and the parsers that read them, so the two can never drift apart.
//! Ported: $SRC packages/core/src/git/formats.ts.

/// Marks the start of the notes block appended after the body, in the log Contract format.
/// Why: the text mixes look-alike letters (U+039D, U+043E, U+0435, U+0282) on purpose so a commit message can
/// never contain it by accident; the bytes are copied from `$SRC` and must not be "fixed".
pub const LOG_NOTES_MARKER: &str = "\u{39d}\u{43e}t\u{435}\u{282}:";

/// Log record format: object id, tree id, parent ids, author time, committer time, author name + email, committer
/// name + email, then the raw body. Header fields are `%n`-separated; records end with `-z` (NUL).
/// Deviations from the original (kept from `$SRC`): refs (`%D`) and notes are not embedded.
pub const LOG_RECORD_FORMAT: &str = "%H%n%T%n%P%n%at%n%ct%n%aN%n%aE%n%cN%n%cE%n%B";

/// Number of `%n`-separated header fields before the body in [`LOG_RECORD_FORMAT`].
pub const LOG_RECORD_HEADER_FIELD_COUNT: usize = 9;

/// `git stash list` entries need their `stash@{N}` selector; `%gd` (reflog selector) is prepended.
pub const STASH_RECORD_FORMAT: &str = "%gd%n%H%n%T%n%P%n%at%n%ct%n%aN%n%aE%n%cN%n%cE%n%B";

/// `git status --porcelain=2 -z` (convention §11.2): the only status format core parses.
pub const STATUS_PORCELAIN_VERSION: &str = "2";

/// `for-each-ref` field order: peeled object id for annotated tags (the commit a grid decorates), else the object
/// id, a tab, then the ref name.
pub const REF_FORMAT: &str =
    "%(if)%(*objectname)%(then)%(*objectname)%(else)%(objectname)%(end)%09%(refname)";

#[cfg(test)]
mod tests {
    use super::*;

    // Expected values are copied from running $SRC (fixtures/argv/read/{log,stashList,getRefs}.json), not computed.
    #[test]
    fn formats_equal_src_values() {
        assert_eq!(LOG_RECORD_FORMAT, "%H%n%T%n%P%n%at%n%ct%n%aN%n%aE%n%cN%n%cE%n%B");
        assert_eq!(
            LOG_RECORD_FORMAT.matches("%n").count(),
            LOG_RECORD_HEADER_FIELD_COUNT
        );
        assert_eq!(STASH_RECORD_FORMAT, format!("%gd%n{LOG_RECORD_FORMAT}"));
        assert_eq!(LOG_NOTES_MARKER.chars().count(), 6);
        assert_eq!(LOG_NOTES_MARKER.len(), 10); // 4 two-byte look-alike letters (8 bytes) + ASCII t + ASCII colon
    }
}
