//! Redaction of URLs, argv tokens and free text. Ported: $SRC packages/core/src/log/redact.ts.
//! Written without a regex engine: the patterns are small and fixed.

/// True for a char allowed in a URL scheme after its first letter: `[a-z0-9+.-]` (any case).
fn is_scheme_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-')
}

/// Length in bytes of a leading `scheme://` (scheme = letter then scheme chars), or `None`.
fn scheme_prefix_len(text: &str) -> Option<usize> {
    // 1. First char must be an ASCII letter.
    let mut chars = text.char_indices();
    let (_, first) = chars.next()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    // 2. Scheme continues over scheme chars; the first other char must start `://`.
    let end = chars
        .find(|(_, c)| !is_scheme_char(*c))
        .map_or(text.len(), |(i, _)| i);
    text[end..].starts_with("://").then_some(end + 3)
}

/// Strips `user:pass@` userinfo from a URL, keeping the scheme and host for diagnosability.
pub fn redact_url(url: &str) -> String {
    // 1. Only a URL that starts with `scheme://` is touched.
    let Some(prefix) = scheme_prefix_len(url) else {
        return url.to_string();
    };
    let rest = &url[prefix..];
    // 2. Userinfo is one or more chars that are neither '/' nor '@', followed by '@'.
    let stop = rest.find(['/', '@']).unwrap_or(rest.len());
    if stop > 0 && rest[stop..].starts_with('@') {
        format!("{}***@{}", &url[..prefix], &rest[stop + 1..])
    } else {
        url.to_string()
    }
}

/// True when position `start` of `text` may begin a scheme: a letter that follows a non-word char (`\b`).
fn is_scheme_start(text: &str, start: usize) -> bool {
    let first_ok = text[start..]
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic());
    let boundary_ok = text[..start]
        .chars()
        .next_back()
        .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'));
    first_ok && boundary_ok
}

/// Redacts the `user:pass@` userinfo of every URL inside free text (command output such as `git remote -v`).
pub fn redact_urls_in_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut copied = 0; // bytes of `text` already written to `out`
    let mut search = 0;
    while let Some(rel) = text[search..].find("://") {
        let colon = search + rel;
        // 1. Walk back over scheme chars to the start of the run.
        let run_start = text[..colon]
            .char_indices()
            .rev()
            .take_while(|(_, c)| is_scheme_char(*c))
            .last()
            .map_or(colon, |(i, _)| i);
        // 2. The earliest valid scheme start inside the run (regex scans left to right).
        let scheme_start = (run_start..colon)
            .filter(|i| text.is_char_boundary(*i))
            .find(|i| is_scheme_start(text, *i));
        let after = colon + 3;
        let user_len = text[after..]
            .find(|c: char| c.is_whitespace() || c == '/' || c == '@')
            .unwrap_or(text.len() - after);
        // 3. Userinfo = 1+ chars that are not whitespace, '/' or '@', then '@'.
        if scheme_start.is_some() && user_len > 0 && text[after + user_len..].starts_with('@') {
            out.push_str(&text[copied..after]);
            out.push_str("***@");
            copied = after + user_len + 1;
            search = copied;
        } else {
            search = after;
        }
    }
    out.push_str(&text[copied..]);
    out
}

/// Flag prefixes whose value is a secret (matched case-insensitively), e.g. `--token=abc`.
const SECRET_FLAGS: [&str; 3] = ["--token=", "--password=", "--auth="];

/// Config keys (after `-c`) whose value may carry an Authorization header or token.
const SECRET_CONFIG_KEY_SUFFIX: &str = "extraheader=";

/// True when `value` has at least one char and no line break (`.+` of the original pattern).
fn is_flag_value(value: &str) -> bool {
    !value.is_empty() && !value.contains(['\n', '\r', '\u{2028}', '\u{2029}'])
}

/// Redacts one argv token: URLs lose their userinfo, `--token=` style flags lose their value, and
/// `http.<url>.extraHeader=` config values are replaced (plan P1-02 edge: token in `-c http.extraHeader`).
pub fn redact_argv_token(token: &str) -> String {
    let lower = token.to_ascii_lowercase();
    // 1. `http.extraHeader=` / `http.<url>.extraHeader=`: checked before URLs because `http.https://h/` looks like one.
    if let Some(eq) = lower.find(SECRET_CONFIG_KEY_SUFFIX) {
        let end = eq + SECRET_CONFIG_KEY_SUFFIX.len();
        if lower.starts_with("http.") && !lower[..eq].contains('=') && end < token.len() {
            return format!("{}***", &token[..end]);
        }
    }
    // 2. URL tokens lose their userinfo.
    if scheme_prefix_len(token).is_some() {
        return redact_url(token);
    }
    // 3. Secret flags keep their name and lose the value.
    for flag in SECRET_FLAGS {
        if lower.starts_with(flag) && is_flag_value(&token[flag.len()..]) {
            return format!("{}***", &token[..flag.len()]);
        }
    }
    token.to_string()
}

/// Redacts every token in an argv list (used before logging or displaying a `GitCommand`).
pub fn redact_argv<S: AsRef<str>>(argv: &[S]) -> Vec<String> {
    argv.iter().map(|t| redact_argv_token(t.as_ref())).collect()
}

/// Fields that may appear in a log context (convention §13 allow-list). Never log credentials, file contents,
/// diffs, commit messages, author emails, full paths or user input.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogContext {
    pub repo_id: Option<String>,
    pub command_kind: Option<String>,
    pub exit_code: Option<i32>,
    pub duration_ms: Option<u64>,
    pub count: Option<u64>,
    pub size: Option<u64>,
    pub error_kind: Option<String>,
    pub engine: Option<String>,
    pub platform: Option<String>,
    pub git_version: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ported: $SRC test/log/redact.test.ts
    #[test]
    fn url_userinfo_stripped_keeping_scheme_and_host() {
        assert_eq!(
            redact_url("https://someone:secret@example.com/x.git"),
            "https://***@example.com/x.git"
        );
    }

    #[test]
    fn argv_url_and_token_flag_redacted() {
        let argv = ["remote", "add", "o", "https://u:p@h/x.git", "--token=abc"];
        assert_eq!(
            redact_argv(&argv),
            ["remote", "add", "o", "https://***@h/x.git", "--token=***"]
        );
    }

    #[test]
    fn text_urls_redacted_on_every_line() {
        let output = "origin\thttps://a:pw1@host.example/r.git (fetch)\norigin\thttps://a:pw1@host.example/r.git (push)\nremote.x.url=ssh://git:tok@h/y";
        let expected = "origin\thttps://***@host.example/r.git (fetch)\norigin\thttps://***@host.example/r.git (push)\nremote.x.url=ssh://***@h/y";
        assert_eq!(redact_urls_in_text(output), expected);
    }

    #[test]
    fn text_without_credentials_is_untouched() {
        let text = "git@github.com:owner/repo.git\nhttps://example.com/a@b\nnothing here";
        assert_eq!(redact_urls_in_text(text), text);
    }

    // Edge (P1-02): user only, user + password, SSH URL.
    #[test]
    fn edge_user_only_user_password_and_ssh() {
        assert_eq!(redact_url("https://tok@host/r.git"), "https://***@host/r.git");
        assert_eq!(
            redact_url("https://u:p@host:8443/r.git"),
            "https://***@host:8443/r.git"
        );
        assert_eq!(redact_url("ssh://git@host/r.git"), "ssh://***@host/r.git");
        // No userinfo: unchanged. Empty userinfo (`https://@host`) is unchanged too.
        assert_eq!(redact_url("https://host/r.git"), "https://host/r.git");
        assert_eq!(redact_url("https://@host/r.git"), "https://@host/r.git");
    }

    // Edge (P1-02): a token in `-c http.extraHeader=...` is replaced, other config keeps its value.
    #[test]
    fn edge_extra_header_token_redacted() {
        assert_eq!(
            redact_argv_token("http.extraHeader=Authorization: Bearer abc123"),
            "http.extraHeader=***"
        );
        assert_eq!(
            redact_argv_token("http.https://h/.extraheader=Authorization: Basic xx"),
            "http.https://h/.extraheader=***"
        );
        assert_eq!(redact_argv_token("core.autocrlf=false"), "core.autocrlf=false");
    }

    // Edge: flag names are case-insensitive, a value-less flag and plain args pass through.
    #[test]
    fn edge_flags_case_and_empty() {
        assert_eq!(redact_argv_token("--PASSWORD=hunter2"), "--PASSWORD=***");
        assert_eq!(redact_argv_token("--token="), "--token=");
        assert_eq!(redact_argv_token("--auth=x\ny"), "--auth=x\ny");
        assert_eq!(redact_argv_token("main"), "main");
        assert_eq!(redact_argv_token(""), "");
    }

    // Edge: a scheme glued to a word char is not a URL start (`\b` rule), unicode text survives.
    #[test]
    fn edge_boundary_and_unicode() {
        assert_eq!(redact_urls_in_text("9abc://u:p@h/x"), "9abc://u:p@h/x");
        assert_eq!(redact_urls_in_text("功能 +abc://u@h/x"), "功能 +abc://***@h/x");
        assert_eq!(redact_urls_in_text(""), "");
    }
}
