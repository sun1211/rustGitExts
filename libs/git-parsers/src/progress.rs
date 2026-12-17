//! Parses git's human-readable transfer-progress lines from stderr during fetch/pull/push/clone (architect §7.6).
//! Ported: $SRC packages/core/src/git/parsers/progress.ts (Original: progress parsing in `FormRemoteProcess`).

use crate::text::{decode, is_js_space, parse_int};

/// One progress report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitProgress {
    pub stage: String,
    pub percent: u32,
    pub current: Option<u64>,
    pub total: Option<u64>,
}

fn to_u64(text: &str) -> u64 {
    u64::try_from(parse_int(text).unwrap_or(0)).unwrap_or(u64::MAX)
}

/// `(<digits>/<digits>)` right at the start of `text` (after at least one blank), as (current, total).
fn parse_counts(text: &str) -> Option<(u64, u64)> {
    // 1. At least one blank, then `(`.
    let after_blank = text.trim_start_matches(is_js_space);
    if after_blank.len() == text.len() {
        return None;
    }
    let inner = after_blank.strip_prefix('(')?;
    // 2. `<digits>/<digits>)`.
    let (current, rest) = inner.split_once('/')?;
    let end = rest.find(')')?;
    let total = &rest[..end];
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    (digits(current) && digits(total)).then(|| (to_u64(current), to_u64(total)))
}

/// Parses one stderr line (`Receiving objects:  42% (21/50)`, `Compressing objects: 100% (5/5), done.`); `None`
/// when the line is not a progress line. Same language as the original regexp
/// `^([A-Za-z][A-Za-z ]*?):\s+(\d{1,3})%(?:\s+\((\d+)\/(\d+)\))?` applied to the trimmed line.
pub fn parse_git_progress_line(line: &str) -> Option<GitProgress> {
    let line = line.trim_matches(is_js_space);
    // 1. Stage: letters and spaces up to the first colon, starting with a letter.
    let (stage, rest) = line.split_once(':')?;
    let mut chars = stage.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        || !chars.all(|c| c.is_ascii_alphabetic() || c == ' ')
    {
        return None;
    }
    // 2. At least one blank, then 1 to 3 digits, then `%`.
    let after_blank = rest.trim_start_matches(is_js_space);
    if after_blank.len() == rest.len() {
        return None;
    }
    let digits_len = after_blank.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=3).contains(&digits_len) || after_blank.as_bytes().get(digits_len) != Some(&b'%') {
        return None;
    }
    let percent = after_blank[..digits_len].parse::<u32>().ok()?;
    // 3. The optional `(current/total)` follows the percent sign.
    let counts = parse_counts(&after_blank[digits_len + 1..]);
    Some(GitProgress {
        stage: stage.to_string(),
        percent,
        current: counts.map(|c| c.0),
        total: counts.map(|c| c.1),
    })
}

/// Git redraws one progress line in place by ending it with `\r` instead of `\n`. Kept as raw text that reads as
/// hundreds of near-identical lines; this keeps only the LAST redraw of each line, as a terminal would show it.
/// A trailing `\r` (line still being redrawn) keeps its last complete segment.
pub fn condense_progress_output(bytes: &[u8]) -> String {
    let text = decode(bytes);
    text.split('\n')
        .map(|line| {
            line.split('\r')
                .rfind(|segment| !segment.is_empty())
                .unwrap_or("")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The most recent progress line in the output (redrawn or not), or `None` before git has printed one.
pub fn find_latest_progress(bytes: &[u8]) -> Option<GitProgress> {
    let condensed = condense_progress_output(bytes);
    condensed.split('\n').rev().find_map(parse_git_progress_line)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ported: $SRC test/git/parsers/progress.test.ts
    #[test]
    fn parsers_b_progress_stage_with_percent_and_counts() {
        assert_eq!(
            parse_git_progress_line("Receiving objects:  42% (21/50)"),
            Some(GitProgress {
                stage: "Receiving objects".into(),
                percent: 42,
                current: Some(21),
                total: Some(50)
            })
        );
    }

    #[test]
    fn parsers_b_progress_stage_with_percent_only() {
        let p = parse_git_progress_line("Compressing objects: 100%, done.");
        assert_eq!(
            p.map(|p| (p.stage, p.percent, p.current)),
            Some(("Compressing objects".to_string(), 100, None))
        );
    }

    #[test]
    fn parsers_b_progress_non_progress_line_is_none() {
        assert_eq!(parse_git_progress_line("To github.com:user/repo.git"), None);
    }

    #[test]
    fn parsers_b_progress_condense_keeps_only_the_last_redraw() {
        let raw = "Writing objects:  10% (1/10)\rWriting objects:  50% (5/10)\rWriting objects: 100% (10/10), done.\n";
        assert_eq!(
            condense_progress_output(raw.as_bytes()),
            "Writing objects: 100% (10/10), done.\n"
        );
    }

    #[test]
    fn parsers_b_progress_condense_leaves_ordinary_lines_alone() {
        assert_eq!(
            condense_progress_output(b"remote: hello\nTo origin\n"),
            "remote: hello\nTo origin\n"
        );
    }

    #[test]
    fn parsers_b_progress_condense_keeps_the_last_segment_of_an_unfinished_line() {
        assert_eq!(
            condense_progress_output(b"Compressing objects:  30% (3/10)\r"),
            "Compressing objects:  30% (3/10)"
        );
    }

    #[test]
    fn parsers_b_progress_latest_skips_plain_text_after_it() {
        let text = "Compressing objects: 100% (54/54), done.\nWriting objects:  62% (186/300)\rWriting objects:  63% (189/300)\nremote: something\n";
        assert_eq!(
            find_latest_progress(text.as_bytes()),
            Some(GitProgress {
                stage: "Writing objects".into(),
                percent: 63,
                current: Some(189),
                total: Some(300)
            })
        );
    }

    #[test]
    fn parsers_b_progress_latest_is_none_before_any_progress() {
        assert_eq!(find_latest_progress(b"Enumerating objects...\n"), None);
        assert_eq!(find_latest_progress(b""), None);
    }

    // Edge (P1-08): 4-digit percent, no percent sign, no blank after the colon, stage starting with a digit, a
    // stage with a colon-free but non-letter character, malformed counts, huge counts saturate, remote: prefix.
    #[test]
    fn parsers_b_progress_edge_cases() {
        assert_eq!(parse_git_progress_line("Receiving objects: 1000% (1/2)"), None);
        assert_eq!(parse_git_progress_line("Receiving objects: 42 (1/2)"), None);
        assert_eq!(parse_git_progress_line("Receiving objects:42%"), None);
        assert_eq!(parse_git_progress_line("1st stage: 42%"), None);
        assert_eq!(parse_git_progress_line("remote: Counting objects: 5%"), None);
        let p = parse_git_progress_line("Resolving deltas: 7% (a/b)");
        assert_eq!(
            (p.as_ref().map(|p| p.percent), p.and_then(|p| p.current)),
            (Some(7), None)
        );
        let p = parse_git_progress_line("Receiving objects: 7% (99999999999999999999999/5)");
        // Counts beyond i64 saturate at i64::MAX (see text::parse_int).
        assert_eq!(p.and_then(|p| p.current), Some(i64::MAX as u64));
    }
}
