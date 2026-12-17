//! The toolbar's search toggles (Match case, Whole word, Regex) as the pattern git is given. Ported: $SRC
//! `features/revision-filter/text-pattern.ts`.
//!
//! `git log --grep/--author/--committer/-G` take one regular expression each, and `--regexp-ignore-case` /
//! `--extended-regexp` are global flags of the walk, so everything the toggles mean has to be said inside the pattern
//! text (Whole word) or in those two flags (case, dialect). This is the only place that decides it.

/// What the user switched on beside the search field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextMatchOptions {
    /// Letter case must be identical (the "Aa" toggle). Off: `--regexp-ignore-case`.
    pub match_case: bool,
    /// The text only counts as a whole word, never inside a longer word (the "ab" toggle).
    pub whole_word: bool,
    /// The text is a regular expression (the ".*" toggle). Off: every character is taken literally.
    pub regex: bool,
}

/// What a field search starts as: case-insensitive, literal text, anywhere in a word.
pub const DEFAULT_TEXT_MATCH: TextMatchOptions = TextMatchOptions {
    match_case: false,
    whole_word: false,
    regex: false,
};

/// Characters an extended regular expression gives a meaning to; each one is escaped to be matched as itself.
const ERE_SPECIAL_CHARS: &[char] = &[
    '\\', '^', '$', '.', '|', '?', '*', '+', '(', ')', '[', ']', '{', '}',
];

/// `text` as an extended regular expression that matches exactly that text.
pub fn escape_for_extended_regex(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        // A backslash before a special character is a literal in every POSIX ERE implementation (glibc, macOS,
        // git's compat/regex).
        if ERE_SPECIAL_CHARS.contains(&ch) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// A character that cannot be part of a word: anything but a letter, digit or `_`. POSIX classes rather than `\b`,
/// `\<` or `\w`, which are GNU/PCRE extensions that git on macOS and on Windows do not agree on.
const NON_WORD: &str = "[^[:alnum:]_]";

/// The pattern git matches for `text` under `options`, always an extended regular expression (the caller passes
/// `--extended-regexp` whenever it uses this). Empty text gives an empty pattern.
pub fn build_text_pattern(text: &str, options: &TextMatchOptions) -> String {
    // 1. Nothing typed: no pattern, so the caller adds no filter at all.
    if text.is_empty() {
        return String::new();
    }
    // 2. Literal text is escaped; a regex is the user's own, and a failure to compile it is git's to report.
    let body = if options.regex {
        text.to_string()
    } else {
        escape_for_extended_regex(text)
    };
    // 3. Anywhere in a word is what git does with the body as it is.
    if !options.whole_word {
        return body;
    }
    // 4. Whole word: a line start or a non-word character before, and a line end or a non-word character after. The
    //    body is grouped so an alternation (`a|b`) stays inside the boundaries instead of splitting them.
    format!("(^|{NON_WORD})({body})({NON_WORD}|$)")
}

/// `true` when the toggles ask for nothing beyond git's own default (so the walk needs no extra flags).
pub fn is_default_text_match(options: &TextMatchOptions) -> bool {
    *options == DEFAULT_TEXT_MATCH
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ported: $SRC test/features/revision-filter/text-pattern.test.ts
    #[test]
    fn revision_filter_escape_escapes_every_character_an_extended_regex_gives_a_meaning_to() {
        assert_eq!(escape_for_extended_regex("a.b*c+d?e"), "a\\.b\\*c\\+d\\?e");
        assert_eq!(
            escape_for_extended_regex("(x|y)[z]{1}^$\\"),
            "\\(x\\|y\\)\\[z\\]\\{1\\}\\^\\$\\\\"
        );
    }

    #[test]
    fn revision_filter_escape_leaves_letters_digits_spaces_and_non_ascii_text_alone() {
        assert_eq!(
            escape_for_extended_regex("fix #42 über-café"),
            "fix #42 über-café"
        );
    }

    #[test]
    fn revision_filter_pattern_is_empty_for_empty_text_whatever_the_toggles_say() {
        let all = TextMatchOptions {
            match_case: true,
            whole_word: true,
            regex: true,
        };
        assert_eq!(build_text_pattern("", &all), "");
    }

    #[test]
    fn revision_filter_pattern_takes_the_text_literally_by_default() {
        assert_eq!(
            build_text_pattern("fix(core): a.b", &DEFAULT_TEXT_MATCH),
            "fix\\(core\\): a\\.b"
        );
    }

    #[test]
    fn revision_filter_pattern_hands_a_regex_to_git_exactly_as_typed() {
        let regex = TextMatchOptions {
            regex: true,
            ..DEFAULT_TEXT_MATCH
        };
        assert_eq!(build_text_pattern("^fix|^feat", &regex), "^fix|^feat");
    }

    #[test]
    fn revision_filter_pattern_wraps_literal_text_in_word_boundaries_made_of_posix_classes() {
        let word = TextMatchOptions {
            whole_word: true,
            ..DEFAULT_TEXT_MATCH
        };
        assert_eq!(
            build_text_pattern("fix", &word),
            "(^|[^[:alnum:]_])(fix)([^[:alnum:]_]|$)"
        );
    }

    #[test]
    fn revision_filter_pattern_keeps_an_alternation_inside_the_boundaries() {
        let both = TextMatchOptions {
            regex: true,
            whole_word: true,
            ..DEFAULT_TEXT_MATCH
        };
        assert_eq!(
            build_text_pattern("fix|feat", &both),
            "(^|[^[:alnum:]_])(fix|feat)([^[:alnum:]_]|$)"
        );
    }

    #[test]
    fn revision_filter_pattern_does_not_use_the_escapes_macos_and_windows_git_disagree_on() {
        let word = TextMatchOptions {
            whole_word: true,
            ..DEFAULT_TEXT_MATCH
        };
        let pattern = build_text_pattern("fix", &word);
        // A backslash followed by b, B, w, W, < or >: the GNU/PCRE escapes that are not portable.
        let chars: Vec<char> = pattern.chars().collect();
        let has_gnu_escape = chars
            .windows(2)
            .any(|w| w[0] == '\\' && matches!(w[1], 'b' | 'B' | 'w' | 'W' | '<' | '>'));
        assert!(!has_gnu_escape);
    }

    #[test]
    fn revision_filter_default_match_is_true_only_when_no_toggle_is_on() {
        assert!(is_default_text_match(&DEFAULT_TEXT_MATCH));
        assert!(!is_default_text_match(&TextMatchOptions {
            match_case: true,
            ..DEFAULT_TEXT_MATCH
        }));
        assert!(!is_default_text_match(&TextMatchOptions {
            whole_word: true,
            ..DEFAULT_TEXT_MATCH
        }));
        assert!(!is_default_text_match(&TextMatchOptions {
            regex: true,
            ..DEFAULT_TEXT_MATCH
        }));
    }

    // Edge: a literal whole-word search for text with special characters escapes inside the boundaries; a lone
    // backslash and non-BMP text survive.
    #[test]
    fn revision_filter_pattern_edge_special_characters_inside_whole_word_and_astral_text() {
        let word = TextMatchOptions {
            whole_word: true,
            ..DEFAULT_TEXT_MATCH
        };
        assert_eq!(
            build_text_pattern("a.b", &word),
            "(^|[^[:alnum:]_])(a\\.b)([^[:alnum:]_]|$)"
        );
        assert_eq!(escape_for_extended_regex("\u{1F600}\\"), "\u{1F600}\\\\");
    }
}
