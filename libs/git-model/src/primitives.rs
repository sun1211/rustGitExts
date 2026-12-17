//! Core primitives shared by every domain model: object ids and repository-relative paths.
//! Ported: $SRC packages/core/src/domain/primitives.ts (`assertNever` is replaced by `match` exhaustiveness).

use serde::{Deserialize, Serialize};

/// Hex length of a SHA-1 object id.
const SHA1_HEX_LENGTH: usize = 40;
/// Hex length of a SHA-256 object id (architect §4.3).
const SHA256_HEX_LENGTH: usize = 64;

/// A validated git object id: 40 lowercase hex chars (SHA-1) or 64 (SHA-256).
/// The inner string is private, so a plain `String` can never be passed where an `ObjectId` is required.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ObjectId(String);

/// Failure of [`parse_object_id`] (`Unable to parse object ID "<input>".`).
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("Unable to parse object ID \"{0}\".")]
pub struct ObjectIdError(pub String);

/// A bad length passed to [`ObjectId::short`] (Ported: `RangeError`).
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ShortLengthError {
    #[error("length must be at least 1")]
    TooSmall,
    #[error("length must be at most {0}")]
    TooLarge(usize),
}

impl ObjectId {
    /// Builds an id from text already known to be valid (private: only constants use it).
    fn unchecked(hex: String) -> Self {
        Self(hex)
    }

    /// Artificial id for uncommitted working-tree changes (Original: ObjectId.WorkTreeId, 40 × "1").
    pub fn work_tree() -> Self {
        Self::unchecked("1".repeat(SHA1_HEX_LENGTH))
    }

    /// Artificial id for staged (index) changes (Original: ObjectId.IndexId, 40 × "2").
    pub fn index() -> Self {
        Self::unchecked("2".repeat(SHA1_HEX_LENGTH))
    }

    /// Artificial id for a merge commit's combined diff (Original: ObjectId.CombinedDiffId, 40 × "3").
    pub fn combined_diff() -> Self {
        Self::unchecked("3".repeat(SHA1_HEX_LENGTH))
    }

    /// The all-zero id: unset, empty, or a failed parse; never pass it to a git command.
    pub fn zero() -> Self {
        Self::unchecked("0".repeat(SHA1_HEX_LENGTH))
    }

    /// The id as lowercase hex.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// True for the all-zero id (unset / not yet populated).
    pub fn is_zero(&self) -> bool {
        *self == Self::zero()
    }

    /// True for one of the three GitExt-internal sentinel ids (WorkTree / Index / CombinedDiff).
    pub fn is_artificial(&self) -> bool {
        *self == Self::work_tree() || *self == Self::index() || *self == Self::combined_diff()
    }

    /// True when the id does not represent a real git object at all.
    pub fn is_zero_or_artificial(&self) -> bool {
        self.is_zero() || self.is_artificial()
    }

    /// The first `length` hex characters, for display (`toShortObjectId`, default 8).
    pub fn short(&self, length: usize) -> Result<&str, ShortLengthError> {
        // 1. Reject lengths that cannot be a prefix.
        if length < 1 {
            return Err(ShortLengthError::TooSmall);
        }
        if length > self.0.len() {
            return Err(ShortLengthError::TooLarge(self.0.len()));
        }
        // 2. Hex is ASCII, so a byte slice is always on a char boundary.
        Ok(&self.0[..length])
    }
}

impl std::fmt::Display for ObjectId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// True when `s` is lowercase hex only (and not empty).
fn is_lower_hex(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// True when `s` is exactly 40 or 64 lowercase hex characters.
pub fn is_valid_object_id_hex(s: &str) -> bool {
    (s.len() == SHA1_HEX_LENGTH || s.len() == SHA256_HEX_LENGTH) && is_lower_hex(s)
}

/// True when `s` is a valid *partial* id: at least `min_length` characters, at most a full hash, lowercase hex.
pub fn is_valid_partial_object_id_hex(s: &str, min_length: usize) -> bool {
    s.len() >= min_length && s.len() <= SHA256_HEX_LENGTH && is_lower_hex(s)
}

/// Parses an id case-insensitively. Deviation from the original `ObjectId.Parse` (which rejects uppercase):
/// git accepts mixed-case hex on the command line, so we normalize instead of rejecting.
pub fn try_parse_object_id(s: &str) -> Option<ObjectId> {
    // 1. Normalize to lowercase, then validate length and alphabet.
    let lower = s.to_lowercase();
    is_valid_object_id_hex(&lower).then(|| ObjectId::unchecked(lower))
}

/// Like [`try_parse_object_id`], but reports the failing input.
pub fn parse_object_id(s: &str) -> Result<ObjectId, ObjectIdError> {
    try_parse_object_id(s).ok_or_else(|| ObjectIdError(s.to_string()))
}

/// A repository-relative path in git's own form: forward slashes, no leading slash, no drive letter.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RelativePath(String);

impl RelativePath {
    /// The path text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Normalizes a path (backslashes → forward slashes, strips leading slashes) into a [`RelativePath`].
pub fn to_relative_path(path: &str) -> RelativePath {
    // 1. Backslashes become slashes; 2. every leading slash is removed.
    let normalized = path.replace('\\', "/");
    RelativePath(normalized.trim_start_matches('/').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ported: $SRC test/domain/primitives.test.ts (one test per `it`)
    #[test]
    fn parses_a_valid_sha1() {
        assert_eq!(
            parse_object_id(&"a".repeat(40)).map(|i| i.to_string()),
            Ok("a".repeat(40))
        );
    }

    #[test]
    fn parses_a_valid_sha256() {
        assert!(is_valid_object_id_hex(&"b".repeat(64)));
    }

    #[test]
    fn normalizes_uppercase_instead_of_rejecting() {
        assert_eq!(
            try_parse_object_id(&"A".repeat(40)).map(|i| i.to_string()),
            Some("a".repeat(40))
        );
    }

    #[test]
    fn rejects_the_wrong_length() {
        assert_eq!(try_parse_object_id("abc"), None);
    }

    #[test]
    fn rejects_non_hex_characters() {
        assert_eq!(try_parse_object_id(&"g".repeat(40)), None);
    }

    #[test]
    fn parse_failure_reports_the_input() {
        let err = parse_object_id("not-a-hash").unwrap_err();
        assert_eq!(err.to_string(), "Unable to parse object ID \"not-a-hash\".");
    }

    #[test]
    fn accepts_partial_hash_of_min_length() {
        assert!(is_valid_partial_object_id_hex("abc1234", 4));
        assert!(!is_valid_partial_object_id_hex("ab", 4));
    }

    #[test]
    fn recognizes_the_three_artificial_ids() {
        assert!(ObjectId::work_tree().is_artificial());
        assert!(ObjectId::index().is_artificial());
        assert!(ObjectId::combined_diff().is_artificial());
        assert!(!parse_object_id(&"a".repeat(40)).unwrap().is_artificial());
    }

    #[test]
    fn recognizes_the_zero_id() {
        assert!(ObjectId::zero().is_zero());
        assert!(ObjectId::work_tree().is_zero_or_artificial());
        assert!(!parse_object_id(&"c".repeat(40)).unwrap().is_zero_or_artificial());
    }

    #[test]
    fn shortens_to_the_requested_length() {
        let id = parse_object_id(&format!("abcdef01{}", "2".repeat(32))).unwrap();
        assert_eq!(id.short(8), Ok("abcdef01"));
        assert_eq!(id.short(4), Ok("abcd"));
    }

    #[test]
    fn rejects_out_of_range_short_length() {
        let id = parse_object_id(&"a".repeat(40)).unwrap();
        assert_eq!(id.short(0), Err(ShortLengthError::TooSmall));
        assert_eq!(id.short(41), Err(ShortLengthError::TooLarge(40)));
    }

    #[test]
    fn relative_path_converts_backslashes() {
        assert_eq!(to_relative_path("a\\b\\c").as_str(), "a/b/c");
    }

    #[test]
    fn relative_path_strips_leading_slash() {
        assert_eq!(to_relative_path("/a/b").as_str(), "a/b");
    }

    // Edge (P1-01): empty input, option-looking and unicode names pass through unchanged.
    #[test]
    fn relative_path_edge_cases() {
        assert_eq!(to_relative_path("").as_str(), "");
        assert_eq!(to_relative_path("//").as_str(), "");
        assert_eq!(to_relative_path("-rf/功能").as_str(), "-rf/功能");
    }

    // Edge: empty id text is invalid, and a 41-char id is invalid.
    #[test]
    fn id_edge_cases() {
        assert_eq!(try_parse_object_id(""), None);
        assert_eq!(try_parse_object_id(&"a".repeat(41)), None);
    }
}
