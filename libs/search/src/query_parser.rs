//! Parses what a user typed into the search box (ADR 0019):
//!
//! ```text
//! retry logic author:ana path:src/net "exponential backoff" -wip since:2026-01-01
//! ```
//!
//! Words and quoted phrases are what is looked for, `-word` / `-"a phrase"` are exclusions, and `field:value` operators
//! narrow the history. Text that merely contains a colon (`fix: crash`) is ordinary text: only the known fields, written
//! without a space after the colon, are operators. Ported: $SRC `features/search/query-parser.ts`.

use crate::limits::{SEARCH_MAX_QUERY_LENGTH, SEARCH_MAX_QUERY_TERMS};
use crate::util::{is_js_space, js_trim, truncate_utf16, utf16_len};
use chrono::{Local, LocalResult, NaiveDate, TimeZone};
use gx_git_model::{SearchNotice, SearchNoticeKind};
use serde::Serialize;

/// The narrowing operators of the query language.
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedFilters {
    /// Every value must match the author's name or e-mail (case-insensitive substring).
    pub authors: Vec<String>,
    pub committers: Vec<String>,
    /// Repository-relative paths; git itself decides which commits touch them.
    pub paths: Vec<String>,
    /// Author time lower bound (inclusive), Unix seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since_unix: Option<i64>,
    /// Author time upper bound (inclusive, through the end of that day), Unix seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until_unix: Option<i64>,
}

/// A parsed search box.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedQuery {
    /// Single words to look for, as typed (letter case kept for the "match case" check).
    pub words: Vec<String>,
    /// Quoted phrases; each one must appear literally in a result.
    pub phrases: Vec<String>,
    /// `-word`s and `-"phrase"`s: a result containing one is dropped by every signal.
    pub exclusions: Vec<String>,
    pub filters: ParsedFilters,
    pub notices: Vec<SearchNotice>,
    /// `true` when the text part (words and phrases) is empty and only operators / exclusions were given.
    pub has_no_text: bool,
    /// `true` when at least one narrowing operator was given.
    pub has_filters: bool,
}

const FILTER_KEYS: &[&str] = &["author", "committer", "path", "since", "until", "after", "before"];

/// One whitespace-separated unit of the query, with whether it was quoted.
struct Chunk {
    text: String,
    is_quoted: bool,
    is_negated: bool,
    /// The operator name when the chunk was `key:value` (value in `text`).
    key: Option<&'static str>,
}

/// The known operator at the start of `rest` (`key:` directly followed by a non-space), and how many chars it takes.
fn operator_at(rest: &[char]) -> Option<(&'static str, usize)> {
    // `^([a-z]+):(?=\S)` with the `i` flag: ASCII letters only.
    let letters = rest.iter().take_while(|c| c.is_ascii_alphabetic()).count();
    if letters == 0
        || rest.get(letters) != Some(&':')
        || !rest.get(letters + 1).is_some_and(|c| !is_js_space(*c))
    {
        return None;
    }
    let name: String = rest[..letters].iter().collect::<String>().to_ascii_lowercase();
    FILTER_KEYS
        .iter()
        .find(|key| **key == name)
        .map(|key| (*key, letters + 1))
}

/// Cuts the raw text into chunks, honouring double quotes (`"a b"`, `-"a b"`, `author:"Ana Maria"`).
fn split_chunks(raw: &str) -> Vec<Chunk> {
    let chars: Vec<char> = raw.chars().collect();
    let mut chunks = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        // 1. Skip the whitespace between chunks.
        if is_js_space(chars[index]) {
            index += 1;
            continue;
        }
        // 2. A leading `-` negates the chunk, but only when something follows it.
        let mut is_negated = false;
        if chars[index] == '-' && index + 1 < chars.len() && !is_js_space(chars[index + 1]) {
            is_negated = true;
            index += 1;
        }
        // 3. `key:` directly followed by a value makes an operator when `key` is a known field (never when negated).
        let mut key = None;
        if !is_negated {
            if let Some((name, consumed)) = operator_at(&chars[index..]) {
                key = Some(name);
                index += consumed;
            }
        }
        // 4. The value is a quoted run (up to the closing quote, or the end) or a run of non-space characters.
        if chars.get(index) == Some(&'"') {
            let close = chars[index + 1..]
                .iter()
                .position(|c| *c == '"')
                .map(|offset| index + 1 + offset);
            let end = close.unwrap_or(chars.len());
            chunks.push(Chunk {
                text: chars[index + 1..end].iter().collect(),
                is_quoted: true,
                is_negated,
                key,
            });
            index = close.map_or(chars.len(), |position| position + 1);
            continue;
        }
        let mut end = index;
        while end < chars.len() && !is_js_space(chars[end]) {
            end += 1;
        }
        chunks.push(Chunk {
            text: chars[index..end].iter().collect(),
            is_quoted: false,
            is_negated,
            key,
        });
        index = end;
    }
    chunks
}

/// Local midnight (Unix seconds) of a calendar day, or `None` when that day does not exist in the local zone. Mirrors
/// `new Date(year, month - 1, day)`: a midnight inside a DST gap lands after the gap (offset before the transition),
/// a repeated midnight takes the first one, and a day that the zone skipped altogether is rejected.
pub fn local_day_start(year: i32, month: u32, day: u32) -> Option<i64> {
    // 1. `new Date(y, ...)` maps years 0..99 to 1900..1999, so they never round-trip: rejected.
    if !(100..=9999).contains(&year) {
        return None;
    }
    let midnight = NaiveDate::from_ymd_opt(year, month, day)?.and_hms_opt(0, 0, 0)?;
    let stamp = match Local.from_local_datetime(&midnight) {
        LocalResult::Single(date) => date.timestamp(),
        LocalResult::Ambiguous(first, second) => first.timestamp().min(second.timestamp()),
        // 2. Inside a gap: use the offset in force just before it, like the ECMAScript spec.
        LocalResult::None => {
            let before = Local
                .from_local_datetime(&(midnight - chrono::Duration::days(1)))
                .earliest()?;
            midnight.and_utc().timestamp() - i64::from(before.offset().local_minus_utc())
        }
    };
    // 3. A date that does not round-trip is not a date (the zone skipped the whole day).
    let back = Local.timestamp_opt(stamp, 0).single()?;
    let same_day = chrono::Datelike::year(&back) == year
        && chrono::Datelike::month(&back) == month
        && chrono::Datelike::day(&back) == day;
    same_day.then_some(stamp)
}

/// `YYYY-MM-DD` as local midnight Unix seconds, or `None` for anything else (including `2026-02-31`).
fn parse_day_start(text: &str, day_start: &dyn Fn(i32, u32, u32) -> Option<i64>) -> Option<i64> {
    // `^(\d{4})-(\d{2})-(\d{2})$` with ASCII digits only.
    let bytes = text.as_bytes();
    let digit_at = |range: std::ops::Range<usize>| -> Option<u32> {
        let slice = bytes.get(range)?;
        slice
            .iter()
            .all(u8::is_ascii_digit)
            .then(|| slice.iter().fold(0, |acc, b| acc * 10 + u32::from(b - b'0')))
    };
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let (year, month, day) = (digit_at(0..4)?, digit_at(5..7)?, digit_at(8..10)?);
    day_start(year as i32, month, day)
}

/// A `path:` value that stays inside the repository (no `..` segment, not absolute).
fn is_repository_relative_path(path: &str) -> bool {
    let mut chars = path.chars();
    let (first, second) = (chars.next(), chars.next());
    if path.starts_with('/')
        || path.starts_with('\\')
        || (first.is_some_and(|c| c.is_ascii_alphabetic()) && second == Some(':'))
    {
        return false;
    }
    !path.split(['\\', '/']).any(|segment| segment == "..")
}

const SECONDS_PER_DAY: i64 = 86_400;

/// [`parse_search_query_with`] reading `since:` / `until:` days in the local time zone.
pub fn parse_search_query(raw: &str) -> ParsedQuery {
    parse_search_query_with(raw, &local_day_start)
}

/// Turns the raw query into words, phrases, exclusions and filters, with a notice for every part that had to be
/// dropped. `day_start(y, m, d)` gives the Unix seconds of that day's start (local midnight in production).
pub fn parse_search_query_with(raw: &str, day_start: &dyn Fn(i32, u32, u32) -> Option<i64>) -> ParsedQuery {
    let mut notices: Vec<SearchNotice> = Vec::new();
    // 1. Bound the input before any work is done on it.
    let mut text = raw;
    if utf16_len(text) > SEARCH_MAX_QUERY_LENGTH {
        text = truncate_utf16(text, SEARCH_MAX_QUERY_LENGTH);
        notices.push(SearchNotice {
            kind: SearchNoticeKind::QueryTruncated,
            detail: None,
        });
    }

    let mut words: Vec<String> = Vec::new();
    let mut phrases: Vec<String> = Vec::new();
    let mut exclusions: Vec<String> = Vec::new();
    let mut filters = ParsedFilters::default();
    let mut has_filters = false;

    // 2. Sort every chunk into its bucket.
    for chunk in split_chunks(text) {
        let value = js_trim(&chunk.text).to_string();
        if value.is_empty() {
            continue;
        }
        if let Some(key) = chunk.key {
            match key {
                "author" => {
                    filters.authors.push(value);
                    has_filters = true;
                }
                "committer" => {
                    filters.committers.push(value);
                    has_filters = true;
                }
                "path" => {
                    // A path that escapes the repository is dropped rather than handed to git.
                    if is_repository_relative_path(&value) {
                        filters.paths.push(value);
                        has_filters = true;
                    } else {
                        notices.push(SearchNotice {
                            kind: SearchNoticeKind::InvalidPath,
                            detail: Some(value),
                        });
                    }
                }
                _ => {
                    // since/after and until/before: a day, inclusive on both ends.
                    match parse_day_start(&value, day_start) {
                        None => notices.push(SearchNotice {
                            kind: SearchNoticeKind::InvalidDate,
                            detail: Some(format!("{key}:{value}")),
                        }),
                        Some(start) if key == "since" || key == "after" => {
                            filters.since_unix = Some(start);
                            has_filters = true;
                        }
                        Some(start) => {
                            // "until:2026-01-31" includes the 31st, so the bound is the last second of that day.
                            filters.until_unix = Some(start + SECONDS_PER_DAY - 1);
                            has_filters = true;
                        }
                    }
                }
            }
            continue;
        }
        if chunk.is_negated {
            exclusions.push(value);
        } else if chunk.is_quoted {
            phrases.push(value);
        } else {
            words.push(value);
        }
    }

    // 3. Cap how many words are searched for: the words and phrases share one budget.
    let budget = SEARCH_MAX_QUERY_TERMS;
    if words.len() + phrases.len() > budget {
        phrases.truncate(budget);
        words.truncate(budget.saturating_sub(phrases.len()));
        notices.push(SearchNotice {
            kind: SearchNoticeKind::TermsDropped,
            detail: None,
        });
    }

    let has_no_text = words.is_empty() && phrases.is_empty();
    // 4. Only exclusions: nothing to look for (they are never inverted into "everything else").
    if has_no_text && !has_filters && !exclusions.is_empty() {
        notices.push(SearchNotice {
            kind: SearchNoticeKind::ExclusionsOnly,
            detail: None,
        });
    }
    ParsedQuery {
        words,
        phrases,
        exclusions,
        filters,
        notices,
        has_no_text,
        has_filters,
    }
}
