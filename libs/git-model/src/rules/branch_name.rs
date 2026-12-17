//! Branch-name normalization per `git check-ref-format` (Original: GitBranchNameNormaliser).
//! Ported: $SRC packages/core/src/domain/rules/branch-name.ts. Rule numbers match git's own numbering;
//! rule 2 ("must contain at least one '/'") is not applicable, same as the original.

/// Options of [`normalise_branch_name`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitBranchNameOptions {
    /// Replaces each illegal character / sequence removed by rules 1, 3, 4, 5, 7, 8, 9, 10.
    pub replacement_token: String,
    /// When false, rule 6 also strips a trailing slash.
    pub allow_trailing_slash: bool,
}

/// Replaces every run of `ch` (length >= `min_run`) with `token` once per run.
fn replace_runs(text: &str, ch: char, min_run: usize, token: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        // 1. Not the run character: copy through.
        if c != ch {
            out.push(c);
            continue;
        }
        // 2. Count the whole run.
        let mut run = 1;
        while chars.peek() == Some(&ch) {
            chars.next();
            run += 1;
        }
        // 3. A long-enough run becomes one token, a short run is kept.
        if run >= min_run {
            out.push_str(token);
        } else {
            out.extend(std::iter::repeat_n(ch, run));
        }
    }
    out
}

/// Normalizes `branch_name` so it satisfies every `git check-ref-format` rule. Returns `""` for blank input.
pub fn normalise_branch_name(branch_name: Option<&str>, options: &GitBranchNameOptions) -> String {
    // 1. Blank or missing input has no name.
    let Some(input) = branch_name else {
        return String::new();
    };
    if input.trim().is_empty() {
        return String::new();
    }
    let token = options.replacement_token.as_str();
    // 2. Rules run in reverse numeric order so an earlier rule cannot reintroduce a pattern a later one removed.
    let mut name = rule10_backslashes(input, token);
    name = rule09_bare_at(&name, token);
    name = name.replace("@{", token); // rule 8: reflog syntax
    name = rule07_trailing_dots(&name, token);
    name = name.replace(['?', '*', '['], token); // rule 5: glob characters
    name = rule04_control_and_punctuation(&name, token);
    name = replace_runs(&name, '.', 2, token); // rule 3: consecutive dots
                                               // 3. Rule 6 runs after the character rules so it collapses slashes they may have left.
    name = rule06_slashes(&name, options.allow_trailing_slash);
    rule01_component_boundaries(&name, token)
}

/// Rule 1: no path component may start with `.` or end with `.lock`.
fn rule01_component_boundaries(name: &str, token: &str) -> String {
    let parts: Vec<String> = name
        .split('/')
        .map(|part| {
            let mut t = part.to_string();
            // 1. A leading run of dots is replaced by the token.
            if t.starts_with('.') {
                t = format!("{token}{}", t.trim_start_matches('.'));
            }
            // 2. A `.lock` suffix (any case) becomes `<token>lock`.
            if t.to_lowercase().ends_with(".lock") {
                let keep = t.chars().count() - ".lock".chars().count();
                t = format!("{}{token}lock", t.chars().take(keep).collect::<String>());
            }
            t
        })
        .collect();
    parts.join("/")
}

/// Rule 4: ASCII control chars, DEL, space, `~`, `^` and `:` are illegal; everything else is kept.
fn rule04_control_and_punctuation(name: &str, token: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        let code = ch as u32;
        if code < 0x20 || code == 0x7f || matches!(ch, ' ' | '~' | '^' | ':') {
            out.push_str(token);
        } else {
            out.push(ch);
        }
    }
    out
}

/// Rule 6: no leading / trailing slash, no repeated slashes.
fn rule06_slashes(name: &str, allow_trailing: bool) -> String {
    // 1. Collapse every run of slashes to one.
    let mut out = replace_runs(name, '/', 2, "/");
    // 2. Strip one leading slash, and a trailing one unless allowed.
    if out.starts_with('/') {
        out.remove(0);
    }
    if !allow_trailing && out.ends_with('/') {
        out.pop();
    }
    out
}

/// Rule 7: a trailing run of dots becomes one token.
fn rule07_trailing_dots(name: &str, token: &str) -> String {
    let trimmed = name.trim_end_matches('.');
    if trimmed.len() == name.len() {
        name.to_string()
    } else {
        format!("{trimmed}{token}")
    }
}

/// Rule 9: the single character `@` is illegal.
fn rule09_bare_at(name: &str, token: &str) -> String {
    if name == "@" {
        token.to_string()
    } else {
        name.to_string()
    }
}

/// Rule 10: every run of backslashes becomes one token.
fn rule10_backslashes(name: &str, token: &str) -> String {
    replace_runs(name, '\\', 1, token)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts() -> GitBranchNameOptions {
        GitBranchNameOptions {
            replacement_token: "_".into(),
            allow_trailing_slash: false,
        }
    }
    fn norm(s: &str) -> String {
        normalise_branch_name(Some(s), &opts())
    }

    // Ported: $SRC test/domain/rules/branch-name.test.ts
    #[test]
    fn blank_input_is_empty() {
        assert_eq!(norm(""), "");
        assert_eq!(norm("   "), "");
        assert_eq!(normalise_branch_name(None, &opts()), "");
    }

    #[test]
    fn rule1_leading_dot() {
        assert_eq!(norm(".feature/x"), "_feature/x");
        assert_eq!(norm("feature/.x"), "feature/_x");
    }

    #[test]
    fn rule1_lock_suffix() {
        assert_eq!(norm("feature.lock"), "feature_lock");
    }

    #[test]
    fn rule3_consecutive_dots() {
        assert_eq!(norm("feature..x"), "feature_x");
    }

    #[test]
    fn rule4_control_space_tilde_caret_colon() {
        assert_eq!(norm("my feature"), "my_feature");
        assert_eq!(norm("a~b^c:d"), "a_b_c_d");
    }

    #[test]
    fn rule4_keeps_unicode_letters() {
        assert_eq!(norm("功能/新特性"), "功能/新特性");
    }

    #[test]
    fn rule5_glob_chars() {
        assert_eq!(norm("a?b*c[d"), "a_b_c_d");
    }

    #[test]
    fn rule6_slashes() {
        assert_eq!(norm("/a//b/"), "a/b");
    }

    #[test]
    fn rule6_trailing_slash_allowed() {
        let o = GitBranchNameOptions {
            allow_trailing_slash: true,
            ..opts()
        };
        assert_eq!(normalise_branch_name(Some("a/b/"), &o), "a/b/");
    }

    #[test]
    fn rule7_trailing_dot() {
        assert_eq!(norm("feature."), "feature_");
    }

    #[test]
    fn rule8_at_brace() {
        assert_eq!(norm("a@{1}"), "a_1}");
    }

    #[test]
    fn rule9_bare_at() {
        assert_eq!(norm("@"), "_");
    }

    #[test]
    fn rule10_backslash() {
        assert_eq!(norm("a\\b"), "a_b");
    }

    #[test]
    fn valid_name_untouched() {
        assert_eq!(norm("feature/nice-name_123"), "feature/nice-name_123");
    }

    // Edge (P1-01): option-looking and control-character names; a run of dots is one token, not many.
    #[test]
    fn edge_option_looking_and_controls() {
        assert_eq!(norm("-rf"), "-rf");
        assert_eq!(norm("a\tb"), "a_b");
        assert_eq!(norm("a....b"), "a_b");
        assert_eq!(norm("a\\\\b"), "a_b");
    }
}
