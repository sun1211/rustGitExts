//! Shared byte/text helpers of the parsers.

use std::borrow::Cow;

/// Decodes git output: UTF-8, invalid sequences replaced by U+FFFD. Never fails.
pub fn decode(bytes: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(bytes)
}

/// Splits `-z` output into NUL-terminated records. `-z` ends EVERY record with NUL, so the empty tail after the
/// last NUL is dropped (but an empty record in the middle is kept, exactly like the original).
pub fn split_nul(text: &str) -> Vec<&str> {
    let mut records: Vec<&str> = text.split('\0').collect();
    if records.last().is_some_and(|last| last.is_empty()) {
        records.pop();
    }
    records
}

/// JS `String.prototype.trim` whitespace (Unicode White_Space plus the byte-order mark).
pub fn is_js_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

/// JS `Number.parseInt(text, 10)`: skips leading white space, takes an optional sign and the leading digits;
/// `None` when there are none (JS `NaN`). Values beyond `i64` saturate.
pub fn parse_int(text: &str) -> Option<i64> {
    let trimmed = text.trim_start_matches(is_js_space);
    let (negative, digits) = match trimmed.as_bytes().first() {
        Some(b'-') => (true, &trimmed[1..]),
        Some(b'+') => (false, &trimmed[1..]),
        _ => (false, trimmed),
    };
    let count = digits.bytes().take_while(u8::is_ascii_digit).count();
    if count == 0 {
        return None;
    }
    // Saturating accumulation keeps absurdly long digit runs from overflowing.
    let value = digits.as_bytes()[..count].iter().fold(0i64, |acc, d| {
        acc.saturating_mul(10).saturating_add(i64::from(d - b'0'))
    });
    Some(if negative { -value } else { value })
}

/// `text.slice(count)` for BMP text: drops the first `count` characters.
pub fn skip_chars(text: &str, count: usize) -> String {
    text.chars().skip(count).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_nul_drops_only_the_final_empty_record() {
        assert_eq!(split_nul("a\0b\0"), ["a", "b"]);
        assert_eq!(split_nul("a\0\0b\0"), ["a", "", "b"]);
        assert!(split_nul("").is_empty());
        assert_eq!(split_nul("a"), ["a"]);
    }

    #[test]
    fn parse_int_follows_js_rules() {
        assert_eq!(parse_int("1700000000"), Some(1_700_000_000));
        assert_eq!(parse_int("  42abc"), Some(42));
        assert_eq!(parse_int("-7"), Some(-7));
        assert_eq!(parse_int("+7"), Some(7));
        assert_eq!(parse_int(""), None);
        assert_eq!(parse_int("abc"), None);
        assert_eq!(parse_int("-"), None);
        assert_eq!(parse_int(&"9".repeat(40)), Some(i64::MAX));
    }

    #[test]
    fn decode_never_fails_on_invalid_utf8() {
        assert_eq!(decode(b"a\xffb"), "a\u{fffd}b");
    }
}
