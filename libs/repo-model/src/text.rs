//! JavaScript string rules the `$SRC` functions lean on (`String.prototype.trim`).

/// Whether `c` is white space or a line terminator to ECMAScript (`WhiteSpace` + `LineTerminator`).
///
/// Rust's `char::is_whitespace` differs: it includes U+0085 (JS does not) and omits U+FEFF (JS includes it), so
/// `trim()` would disagree with `$SRC` on exactly those two characters.
pub fn is_js_trim_char(c: char) -> bool {
    // 1. The ASCII set: tab, line feed, vertical tab, form feed, carriage return, space
    // 2. The rest of ECMAScript's list: NBSP, BOM, Ogham space, the U+2000 block, line/paragraph separators, NNBSP, MMSP, ideographic space
    matches!(
        c,
        '\u{9}'..='\u{d}' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// `text.trim()` as JavaScript does it.
pub fn js_trim(text: &str) -> &str {
    text.trim_matches(is_js_trim_char)
}
