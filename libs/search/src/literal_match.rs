//! Literal text matching behind the "Match case" and "Whole word" toggles, and behind highlighting (ADR 0019). Plain
//! string scans, deliberately not regular expressions: the needle comes from a user, and a regex built from it could be
//! made to run for minutes. Ported: $SRC `features/search/literal-match.ts`.
//!
//! Offsets are UTF-16 code units (`TextRange`), like the `$SRC` UI highlights, so the scans work on `u16` slices.

use crate::limits::SEARCH_SNIPPET_MAX_CHARS;
use crate::tokenizer::split_identifier_parts;
use crate::util::utf16_len;
use gx_git_model::TextRange;

/// How a needle is compared with the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiteralOptions {
    pub match_case: bool,
    pub whole_word: bool,
}

fn is_high_surrogate(unit: u16) -> bool {
    (0xD800..0xDC00).contains(&unit)
}

fn is_low_surrogate(unit: u16) -> bool {
    (0xDC00..0xE000).contains(&unit)
}

/// A character that continues a word: letters, digits and `_` (the same set a code identifier uses).
fn is_word_char(c: char) -> bool {
    c == '_' || crate::tokenizer::is_letter_or_number(c)
}

/// Whether the code point starting at unit `index` is a word character; past either end there is none, and a lone
/// surrogate is not one.
fn is_word_char_at(text: &[u16], index: isize) -> bool {
    if index < 0 || index as usize >= text.len() {
        return false;
    }
    let at = index as usize;
    // `codePointAt`: a high surrogate followed by a low one is one code point; anything else is read as one unit.
    let decoded = if is_high_surrogate(text[at]) && text.get(at + 1).is_some_and(|u| is_low_surrogate(*u)) {
        char::decode_utf16([text[at], text[at + 1]])
            .next()
            .and_then(Result::ok)
    } else {
        char::decode_utf16([text[at]]).next().and_then(Result::ok)
    };
    decoded.is_some_and(is_word_char)
}

/// Whether the character that ENDS just before unit `at` is a word character.
///
/// Deviation (bug fix): `$SRC` asks `codePointAt(at - 1)`, which for an astral letter is its lone low surrogate and so
/// never counts; the intent (its own comment: "a surrogate pair is read as one code point") is that the whole pair does.
fn is_word_char_before(text: &[u16], at: usize) -> bool {
    if at >= 2 && is_low_surrogate(text[at - 1]) && is_high_surrogate(text[at - 2]) {
        return is_word_char_at(text, at as isize - 2);
    }
    is_word_char_at(text, at as isize - 1)
}

/// Folds to the same case unless the comparison is case-sensitive (UTF-16 units of the result).
fn fold(text: &str, options: LiteralOptions) -> Vec<u16> {
    if options.match_case {
        text.encode_utf16().collect()
    } else {
        text.to_lowercase().encode_utf16().collect()
    }
}

/// First index >= `from` where `target` occurs in `haystack` (JS `indexOf` on code units).
fn index_of(haystack: &[u16], target: &[u16], from: usize) -> Option<usize> {
    if target.is_empty() || from + target.len() > haystack.len() {
        return None;
    }
    (from..=haystack.len() - target.len()).find(|start| haystack[*start..*start + target.len()] == *target)
}

/// Every place `needle` occurs in `text`, as ranges into `text`. With `whole_word`, an occurrence only counts when no
/// word character touches it on either side.
pub fn find_literal_ranges(text: &str, needle: &str, options: LiteralOptions) -> Vec<TextRange> {
    let mut ranges = Vec::new();
    if needle.is_empty() {
        return ranges;
    }
    let original: Vec<u16> = text.encode_utf16().collect();
    let haystack = fold(text, options);
    let target = fold(needle, options);
    // 1. `to_lowercase` can change a string's length (e.g. "İ"); then offsets into the folded text would lie.
    if haystack.len() != original.len() || target.len() != utf16_len(needle) {
        return find_literal_ranges_slow(&original, needle, options);
    }
    let mut from = 0;
    while from + target.len() <= haystack.len() {
        let Some(at) = index_of(&haystack, &target, from) else {
            break;
        };
        let end = at + target.len();
        // 2. Whole word: reject an occurrence that is a piece of a longer word.
        if !options.whole_word
            || (!is_word_char_before(&original, at) && !is_word_char_at(&original, end as isize))
        {
            ranges.push(TextRange {
                start: at as u32,
                end: end as u32,
            });
        }
        from = at + 1;
    }
    ranges
}

/// Fallback for texts whose case folding changes their length: compares window by window, no shared offsets.
fn find_literal_ranges_slow(text: &[u16], needle: &str, options: LiteralOptions) -> Vec<TextRange> {
    let mut ranges = Vec::new();
    let target = fold(needle, options);
    let width = utf16_len(needle);
    let mut start = 0;
    while start + width <= text.len() {
        let end = start + width;
        // A window that splits a surrogate pair is not valid text, and the (valid) needle cannot equal it.
        if let Ok(window_text) = String::from_utf16(&text[start..end]) {
            if fold(&window_text, options) == target
                && (!options.whole_word
                    || (!is_word_char_before(text, start) && !is_word_char_at(text, end as isize)))
            {
                ranges.push(TextRange {
                    start: start as u32,
                    end: end as u32,
                });
            }
        }
        start += 1;
    }
    ranges
}

/// `true` when `needle` occurs in `text` under `options`.
pub fn contains_literal(text: &str, needle: &str, options: LiteralOptions) -> bool {
    if needle.is_empty() {
        return false;
    }
    // 1. The common case needs no ranges at all: one substring search.
    if !options.whole_word && options.match_case {
        return text.contains(needle);
    }
    if !options.whole_word {
        return text.to_lowercase().contains(&needle.to_lowercase());
    }
    !find_literal_ranges(text, needle, options).is_empty()
}

/// The strings a query word is looked up by in a text: the word itself plus the parts of an identifier
/// (`retryPolicy` -> `retryPolicy`, `retry`, `Policy`), in the case the user typed them.
pub fn needles_of(word: &str) -> Vec<String> {
    let mut needles = vec![word.to_string()];
    for part in split_identifier_parts(word) {
        // Single letters ("a" of `a_b`) match everywhere and would highlight half the line.
        if utf16_len(&part) >= 2 {
            needles.push(part);
        }
    }
    needles
}

/// Sorts ranges and merges the ones that touch or overlap, so a highlight never nests.
pub fn merge_ranges(ranges: &[TextRange]) -> Vec<TextRange> {
    let mut sorted = ranges.to_vec();
    sorted.sort_by(|a, b| a.start.cmp(&b.start).then(a.end.cmp(&b.end)));
    let mut merged: Vec<TextRange> = Vec::new();
    for range in sorted {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

/// The merged ranges of every needle in `text`.
pub fn highlight_ranges(text: &str, needles: &[String], options: LiteralOptions) -> Vec<TextRange> {
    let all: Vec<TextRange> = needles
        .iter()
        .flat_map(|needle| find_literal_ranges(text, needle, options))
        .collect();
    merge_ranges(&all)
}

/// A cut line with the matches that survived the cut, offsets relative to `text`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutSnippet {
    pub text: String,
    pub ranges: Vec<TextRange>,
}

/// A window of `line` around its first match, at most `SEARCH_SNIPPET_MAX_CHARS` long, with `…` where it was cut.
///
/// Deviation: a window edge that would split a surrogate pair moves one unit inward (a `String` cannot hold the lone
/// half `$SRC` keeps); the ranges stay consistent with the text returned.
pub fn cut_snippet(line: &str, ranges: &[TextRange]) -> CutSnippet {
    let units: Vec<u16> = line.encode_utf16().collect();
    let max = SEARCH_SNIPPET_MAX_CHARS;
    let to_string = |slice: &[u16]| String::from_utf16_lossy(slice);
    let first = ranges.first();
    // 1. The line already fits: keep it whole.
    if units.len() <= max || first.is_none() {
        let kept = units.len().min(max);
        // A cut of a long line without ranges can still split a pair: step back over a trailing high surrogate.
        let kept = if kept > 0 && is_high_surrogate(units[kept - 1]) && kept < units.len() {
            kept - 1
        } else {
            kept
        };
        return CutSnippet {
            text: to_string(&units[..kept]),
            ranges: ranges
                .iter()
                .filter(|range| range.end as usize <= max)
                .copied()
                .collect(),
        };
    }
    let first_start = first.map_or(0, |range| range.start as i64);
    // 2. Centre the window on the first match, but never start before the line or run past its end.
    let lead = (max / 3) as i64;
    let mut start = 0.max((first_start - lead).min(units.len() as i64 - max as i64)) as usize;
    let mut end = units.len().min(start + max);
    // 3. Never begin on a low surrogate or end after a high one.
    if start > 0 && is_low_surrogate(units[start]) {
        start += 1;
    }
    if end < units.len() && is_high_surrogate(units[end - 1]) {
        end -= 1;
    }
    let prefix = if start > 0 { "…" } else { "" };
    let suffix = if end < units.len() { "…" } else { "" };
    let shift = utf16_len(prefix) as i64 - start as i64;
    let kept: Vec<TextRange> = ranges
        .iter()
        .filter(|range| range.start as usize >= start && range.end as usize <= end)
        .map(|range| TextRange {
            start: (i64::from(range.start) + shift) as u32,
            end: (i64::from(range.end) + shift) as u32,
        })
        .collect();
    CutSnippet {
        text: format!("{prefix}{}{suffix}", to_string(&units[start..end])),
        ranges: kept,
    }
}
