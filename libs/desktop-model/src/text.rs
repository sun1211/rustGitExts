//! JavaScript string behaviour the `$SRC` functions lean on, so the port gives the same answers on the same text.

/// Whether `c` is white space or a line terminator to ECMAScript (`\s`, `String.prototype.trim`).
///
/// Rust's `char::is_whitespace` differs: it includes U+0085 (JS does not) and omits U+FEFF (JS includes it).
pub fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\u{9}'..='\u{d}' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// `text.trim()` as JavaScript does it.
pub fn js_trim(text: &str) -> &str {
    text.trim_matches(is_js_space)
}

/// Replaces every run of non-space characters that contains `://` with `replacement` (the regex `/\S*:\/\/\S*/g`).
///
/// A match can never cross white space, so each maximal non-space run either matches whole or not at all.
pub fn replace_url_tokens(text: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut token_start: Option<usize> = None;
    // 1. Walk the text once, closing a token at each white-space character and at the end
    for (index, c) in text.char_indices().chain(std::iter::once((text.len(), ' '))) {
        if is_js_space(c) {
            if let Some(start) = token_start.take() {
                // 2. A token holding a URL scheme separator becomes the replacement; any other token is copied
                let token = &text[start..index];
                out.push_str(if token.contains("://") { replacement } else { token });
            }
            // 3. The synthetic end marker must not be copied; real white space is
            if index < text.len() {
                out.push(c);
            }
        } else if token_start.is_none() {
            token_start = Some(index);
        }
    }
    out
}

/// `text.replace(/\s+/g, " ")`: every run of white space becomes one space.
pub fn collapse_spaces(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_run = false;
    for c in text.chars() {
        if is_js_space(c) {
            if !in_run {
                out.push(' ');
            }
            in_run = true;
        } else {
            out.push(c);
            in_run = false;
        }
    }
    out
}

/// `text.slice(0, max_units)` counted in UTF-16 units.
///
/// Deviation: a Rust `String` cannot hold half of a surrogate pair, so when the cut would split a pair the whole
/// pair is dropped (JS keeps the lone high surrogate).
pub fn slice_utf16(text: &str, max_units: usize) -> String {
    let mut units = 0;
    let mut out = String::new();
    for c in text.chars() {
        // 1. Stop before the character that would cross the limit
        units += c.len_utf16();
        if units > max_units {
            break;
        }
        out.push(c);
    }
    out
}

/// `Math.round`: halves go toward positive infinity (Rust's `round` sends them away from zero).
pub fn js_round(value: f64) -> f64 {
    let floor = value.floor();
    // 1. Compare the fraction, not `value + 0.5`, so 0.49999999999999994 still rounds down
    if value - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

/// `String(number)` for the values the desktop code prints (integers, `NaN`, infinities, exponent form from 1e21).
pub fn js_number_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    // 1. `String(-0)` is "0"
    if value == 0.0 {
        return "0".to_owned();
    }
    // 2. JavaScript switches to exponent form at 1e21 (and below 1e-6)
    if value.abs() >= 1e21 || value.abs() < 1e-6 {
        let formatted = format!("{value:e}");
        return match formatted.split_once('e') {
            Some((mantissa, exponent)) if !exponent.starts_with('-') => format!("{mantissa}e+{exponent}"),
            _ => formatted,
        };
    }
    // 3. Otherwise Rust's shortest round-trip digits match JavaScript's
    format!("{value}")
}
