//! Pure helpers for OS integration (macOS and shared where sensible): `gitext://` links, the "Open in Terminal" command
//! line, Dock badge text, window titles and notification text. The rules (what is trusted, what is redacted) are
//! unit-tested here without any shell.

use crate::cli_verbs::CliVerb;
use crate::text::{js_trim, replace_url_tokens};
use gx_settings_model::DockBadgeMode;
use std::collections::HashMap;

/// Whether `text` holds a control character U+0000..=U+001F.
fn has_control_character(text: &str) -> bool {
    text.chars().any(|c| c <= '\u{1f}')
}

/// True for a POSIX (`/x`) or Windows (`C:\x`, `\\server\x`) absolute path without control characters.
pub fn is_absolute_path(path: &str) -> bool {
    if path.is_empty() || has_control_character(path) {
        return false;
    }
    // 1. POSIX root, or a UNC path
    if path.starts_with('/') || path.starts_with("\\\\") {
        return true;
    }
    // 2. A drive letter, a colon and a separator
    let bytes = path.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

/// A parsed `gitext://open` link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenUrlRequest {
    pub path: String,
    pub verb: CliVerb,
}

/// `decodeURIComponent`, or `None` where JavaScript throws `URIError` (a bad `%` escape or invalid UTF-8).
pub fn decode_uri_component(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    // 1. Read one `%XX` escape starting at `at`
    let escape = |at: usize| -> Option<u8> {
        if bytes.get(at) != Some(&b'%') {
            return None;
        }
        let high = char::from(*bytes.get(at + 1)?).to_digit(16)?;
        let low = char::from(*bytes.get(at + 2)?).to_digit(16)?;
        u8::try_from(high * 16 + low).ok()
    };
    while index < bytes.len() {
        if bytes[index] != b'%' {
            // 2. Anything else is copied (the text is already valid UTF-8)
            out.push(bytes[index]);
            index += 1;
            continue;
        }
        let first = escape(index)?;
        // 3. An ASCII escape decodes alone
        if first < 0x80 {
            out.push(first);
            index += 3;
            continue;
        }
        // 4. A multi-byte sequence: the lead byte says how many escapes follow, each a continuation byte (checked with the whole sequence below)
        let count = match first {
            0xc0..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf7 => 4,
            _ => return None,
        };
        let mut sequence = vec![first];
        for step in 1..count {
            sequence.push(escape(index + 3 * step)?);
        }
        // 5. The whole sequence must be well-formed UTF-8 (no overlong forms, no surrogates, nothing past U+10FFFF)
        std::str::from_utf8(&sequence).ok()?;
        out.extend_from_slice(&sequence);
        index += 3 * count;
    }
    String::from_utf8(out).ok()
}

/// `gitext://open?path=/abs/dir&verb=browse`. The link comes from outside the app, so it may only name an absolute
/// directory and one of the known verbs: nothing in it is executed.
pub fn parse_open_url(url: &str) -> Option<OpenUrlRequest> {
    // 1. The fixed shape `gitext://open?<query>`; `.` in the JS pattern stops at line terminators
    let query = url.strip_prefix("gitext://open?")?;
    if query.contains(['\n', '\r', '\u{2028}', '\u{2029}']) {
        return None;
    }
    let mut params: HashMap<String, String> = HashMap::new();
    for pair in query.split('&') {
        // 2. `key=value`; further "=" signs and everything after them are ignored, a missing value is ""
        let mut parts = pair.split('=');
        let raw_key = parts.next().unwrap_or("");
        let raw_value = parts.next().unwrap_or("");
        // 3. Malformed percent-encoding rejects the whole link; a repeated key keeps the last value
        params.insert(decode_uri_component(raw_key)?, decode_uri_component(raw_value)?);
    }
    // 4. The path is required and absolute; the verb defaults to "browse" and must be a known one
    let path = params.get("path")?;
    let verb = CliVerb::from_word(params.get("verb").map_or("browse", String::as_str))?;
    if !is_absolute_path(path) {
        return None;
    }
    Some(OpenUrlRequest {
        path: path.clone(),
        verb,
    })
}

/// Argument list for `open -a <App> <dir>` (an argv array, never a shell string, so paths with spaces or quotes are
/// safe). `app_name` is an app name (`iTerm`) or an absolute `.app` path.
pub fn build_open_in_terminal_args(app_name: &str, directory: &str) -> Option<Vec<String>> {
    let app = js_trim(app_name);
    // 1. An empty name, an option-looking name ("-n") or control characters are refused
    let invalid = app.is_empty() || app.starts_with('-') || has_control_character(app);
    // 2. A path must be an `.app` bundle (not "/bin/sh")
    let is_path = app.starts_with('/');
    if invalid || (is_path && !app.ends_with(".app")) || !is_absolute_path(directory) {
        return None;
    }
    Some(vec!["-a".to_owned(), app.to_owned(), directory.to_owned()])
}

/// What the Dock badge counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DockBadgeInput {
    pub changed_files: i64,
    pub ahead: i64,
}

/// Text for `app.dock.setBadge`; empty clears it.
pub fn dock_badge_text(mode: DockBadgeMode, input: DockBadgeInput) -> String {
    let count = match mode {
        DockBadgeMode::Changes => input.changed_files,
        DockBadgeMode::AheadBehind => input.ahead,
        DockBadgeMode::Off => 0,
    };
    // 1. Nothing to show for zero or less
    if count <= 0 {
        return String::new();
    }
    // 2. Three digits at most
    if count > 999 {
        "999+".to_owned()
    } else {
        count.to_string()
    }
}

/// Window title: `repo — branch`, or just the app name on the dashboard.
pub fn window_title_for(repo_name: Option<&str>, branch: Option<&str>) -> String {
    let Some(repo) = repo_name.filter(|name| !name.is_empty()) else {
        return "GitExt".to_owned();
    };
    match branch.filter(|name| !name.is_empty()) {
        Some(branch) => format!("{repo} \u{2014} {branch}"),
        None => repo.to_owned(),
    }
}

/// Text of a notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationText {
    pub title: String,
    pub body: String,
}

/// Text for a "background operation finished" notification. Repository content never appears: no file names, no
/// commit messages, and any URL (which may carry credentials) is replaced.
pub fn operation_notification(operation: &str, succeeded: bool, repo_name: Option<&str>) -> NotificationText {
    // 1. A URL in the operation text is hidden; an empty result falls back to "Operation"
    let cleaned = replace_url_tokens(operation, "\u{2026}");
    let trimmed = js_trim(&cleaned);
    let safe_operation = if trimmed.is_empty() { "Operation" } else { trimmed };
    // 2. The repository name is shown after the same URL hiding
    let location = match repo_name.filter(|name| !name.is_empty()) {
        Some(name) => format!(" in {}", replace_url_tokens(name, "\u{2026}")),
        None => String::new(),
    };
    NotificationText {
        title: "GitExt".to_owned(),
        body: format!(
            "{safe_operation} {}{location}",
            if succeeded { "finished" } else { "failed" }
        ),
    }
}
