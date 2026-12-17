//! Identifier-aware tokenizer shared by the index and the query (ADR 0019). Commit text mixes prose, code identifiers,
//! issue keys, hashes and several languages, so it does not stem and drops no stop words: `retryPolicy`,
//! `retry_policy` and `GX-1234` must all stay findable. Ported: $SRC `features/search/tokenizer.ts`.
//!
//! The Unicode classes (`\p{L}`, `\p{Lu}` ...) are the same general categories and scripts the `$SRC` regexes use,
//! through the `regex` crate.

use crate::util::is_js_space;
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Bump when `tokenize` changes: an index built by another version is thrown away and rebuilt.
pub const TOKENIZER_VERSION: u32 = 1;

/// The compiled patterns (built once; every pattern is a constant, so a failure here is a programming error caught by
/// the first test).
struct Patterns {
    word: Option<Regex>,
    cjk: Option<Regex>,
    letter_or_number: Option<Regex>,
    lower_to_upper: Option<Regex>,
    acronym_end: Option<Regex>,
}

fn patterns() -> &'static Patterns {
    static PATTERNS: OnceLock<Patterns> = OnceLock::new();
    PATTERNS.get_or_init(|| Patterns {
        // Runs of letters, digits, `_` and `-`; everything else separates words.
        word: Regex::new(r"[\p{L}\p{N}_-]+").ok(),
        // One character of a script that has no spaces between words (Han, Kana, Hangul).
        cjk: Regex::new(r"^[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}]$").ok(),
        // `[\p{L}\p{N}]` for one character: what continues a word in a code identifier.
        letter_or_number: Regex::new(r"^[\p{L}\p{N}]$").ok(),
        // `retryPolicy`: a lower-case letter or digit followed by an upper-case letter marks a new part.
        lower_to_upper: Regex::new(r"([\p{Ll}\p{N}])(\p{Lu})").ok(),
        // `HTTPServer`: the last capital of an acronym starts the next word.
        acronym_end: Regex::new(r"(\p{Lu})(\p{Lu}\p{Ll})").ok(),
    })
}

/// A hash fragment (7-64 hex chars, either case): kept whole, so a camel-case boundary never cuts a SHA.
fn is_hex_run(word: &str) -> bool {
    (7..=64).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_cjk_char(c: char) -> bool {
    let mut buffer = [0u8; 4];
    patterns()
        .cjk
        .as_ref()
        .is_some_and(|re| re.is_match(c.encode_utf8(&mut buffer)))
}

/// `\p{L}` or `\p{N}` for one character.
pub(crate) fn is_letter_or_number(c: char) -> bool {
    let mut buffer = [0u8; 4];
    patterns()
        .letter_or_number
        .as_ref()
        .is_some_and(|re| re.is_match(c.encode_utf8(&mut buffer)))
}

/// The parts of one word, in their original letter case: split on `_` / `-` and on camel-case boundaries. A word with
/// a single part yields an empty list (there is nothing to split).
pub fn split_identifier_parts(word: &str) -> Vec<String> {
    // 1. A hash is one unit.
    if is_hex_run(word) {
        return Vec::new();
    }
    // 2. Mark every camel-case boundary with a space.
    let p = patterns();
    let (Some(lower_to_upper), Some(acronym_end)) = (&p.lower_to_upper, &p.acronym_end) else {
        return Vec::new();
    };
    let first = lower_to_upper.replace_all(word, "${1} ${2}");
    let marked = acronym_end.replace_all(&first, "${1} ${2}");
    // 3. Split on whitespace (the marks) and on `_` / `-`, like `/[\s_-]+/`.
    let parts: Vec<String> = marked
        .split(|c: char| is_js_space(c) || c == '_' || c == '-')
        .filter(|piece| !piece.is_empty())
        .map(str::to_string)
        .collect();
    if parts.len() > 1 {
        parts
    } else {
        Vec::new()
    }
}

/// `word` cut into per-character and per-pair tokens when it contains CJK text, otherwise `[word]`.
fn split_cjk(word: &str) -> Vec<String> {
    let chars: Vec<char> = word.chars().collect();
    // 1. No CJK character: nothing to split.
    if !chars.iter().any(|c| is_cjk_char(*c)) {
        return vec![word.to_string()];
    }
    let mut tokens = Vec::new();
    let mut latin = String::new();
    for (index, c) in chars.iter().enumerate() {
        if !is_cjk_char(*c) {
            latin.push(*c);
            continue;
        }
        if !latin.is_empty() {
            tokens.push(std::mem::take(&mut latin));
        }
        // 2. A CJK character is a word by itself, and each neighbouring pair is one too: the usual dictionary-free way
        //    to make "検索機能" findable by "検索" and by "機能".
        tokens.push(c.to_string());
        if let Some(next) = chars.get(index + 1) {
            if is_cjk_char(*next) {
                tokens.push(format!("{c}{next}"));
            }
        }
    }
    if !latin.is_empty() {
        tokens.push(latin);
    }
    tokens
}

/// The lower-cased index terms of `input`, in reading order and with repeats (the count is the term frequency). A
/// compound word contributes itself and, when it has parts, each part as well.
pub fn tokenize(input: &str) -> Vec<String> {
    let mut terms = Vec::new();
    let Some(word_pattern) = &patterns().word else {
        return terms;
    };
    for found in word_pattern.find_iter(input) {
        // 1. CJK text is cut into characters and pairs; anything else stays one word.
        for piece in split_cjk(found.as_str()) {
            // 2. Hyphens and underscores at the edges (`--force`, `_x`) are punctuation, not part of the word.
            let trimmed = piece.trim_matches(['_', '-']);
            if trimmed.is_empty() {
                continue;
            }
            // 3. The compound itself, so `GX-1234` and `retry_policy` match as written.
            terms.push(trimmed.to_lowercase());
            // 4. Its parts, so `retryPolicy` is also found by `retry` or `policy`.
            for part in split_identifier_parts(trimmed) {
                terms.push(part.to_lowercase());
            }
        }
    }
    terms
}

/// The distinct terms of `input`, in first-seen order.
pub fn unique_terms(input: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    tokenize(input)
        .into_iter()
        .filter(|term| seen.insert(term.clone()))
        .collect()
}

/// Term -> how many times it occurs, for one text.
pub fn count_terms(terms: &[String]) -> BTreeMap<String, u32> {
    let mut counts = BTreeMap::new();
    for term in terms {
        *counts.entry(term.clone()).or_insert(0) += 1;
    }
    counts
}
