//! Real avatar images for a commit's author, sourced from the author's own accounts: GitHub first (when the commit
//! email is one of GitHub's noreply addresses, which names the account), then Gravatar as a fallback. The UI tries each
//! candidate in order and falls back to initials when every image fails.

use crate::md5::md5_hex;

/// Default rendered pixel size requested from the avatar services (2x for HiDPI at the grid's 18-22 px).
pub const DEFAULT_AVATAR_SIZE: u32 = 64;

/// Prefix of GitHub's email -> account avatar endpoint.
pub const GITHUB_EMAIL_AVATAR_PREFIX: &str = "https://avatars.githubusercontent.com/u/e?email=";

/// The domain part GitHub's noreply addresses end with (matched ASCII case-insensitively, like the JS `/i` regex).
const GITHUB_NOREPLY_SUFFIX: &str = "@users.noreply.github.com";

/// ECMAScript `String.prototype.trim` characters (Rust's `trim` differs on U+0085 and U+FEFF).
fn is_js_trim_char(c: char) -> bool {
    matches!(
        c,
        '\u{9}'..='\u{d}' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// `text.trim()` as JavaScript does it.
fn js_trim(text: &str) -> &str {
    text.trim_matches(is_js_trim_char)
}

/// Splits `^(?:(\d+)\+)?([^@]+)@users\.noreply\.github\.com$` (case-insensitive, ASCII digits) into (id, login).
fn split_noreply(email: &str) -> Option<(Option<&str>, &str)> {
    // 1. The address must end with the noreply domain; only ASCII letters fold case (JS `/i` without the `u` flag)
    let split_at = email.len().checked_sub(GITHUB_NOREPLY_SUFFIX.len())?;
    if !email.is_char_boundary(split_at) || !email[split_at..].eq_ignore_ascii_case(GITHUB_NOREPLY_SUFFIX) {
        return None;
    }
    // 2. Everything before it is `[id+]login`, and may not contain '@' or be empty
    let local = &email[..split_at];
    if local.is_empty() || local.contains('@') {
        return None;
    }
    // 3. The optional `digits+` prefix is taken only when a login remains after it (the regex backtracks otherwise)
    let digits = local.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && local.as_bytes().get(digits) == Some(&b'+') && local.len() > digits + 1 {
        return Some((Some(&local[..digits]), &local[digits + 1..]));
    }
    Some((None, local))
}

/// The GitHub avatar URL for a commit email, when it is one of GitHub's noreply addresses (the only case where the
/// email names a GitHub account without a network lookup). `None` for any other email.
pub fn get_github_avatar_url(email: &str, size: u32) -> Option<String> {
    let (id, login) = split_noreply(js_trim(email))?;
    Some(match id {
        // 1. The current `<id>+<login>` shape resolves through the id-based endpoint
        Some(id) => format!("https://avatars.githubusercontent.com/u/{id}?v=4&s={size}"),
        // 2. Legacy noreply addresses (no numeric id) still resolve through the login-based endpoint
        None => format!("https://github.com/{login}.png?size={size}"),
    })
}

/// `encodeURIComponent`: everything except letters, digits and `-_.!~*'()` is percent-encoded as UTF-8.
fn encode_uri_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            )
        {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// GitHub's lookup by any commit email. For emails with no account it answers with a generated 420x420 identicon, so
/// the UI rejects an image of that size ([`is_github_identicon`]) and falls through to the next candidate.
pub fn get_github_email_avatar_url(email: &str, size: u32) -> String {
    format!(
        "{GITHUB_EMAIL_AVATAR_PREFIX}{}&s={size}",
        encode_uri_component(email)
    )
}

/// GitHub's identicon fallback is always 420 px wide, even when another size was requested.
pub fn is_github_identicon(url: &str, natural_width: u32, requested_size: u32) -> bool {
    url.starts_with(GITHUB_EMAIL_AVATAR_PREFIX) && natural_width == 420 && requested_size != 420
}

/// The Gravatar URL for any email; `d=404` so the caller can detect "no Gravatar" and fall further back.
pub fn get_gravatar_url(email: &str, size: u32) -> String {
    let hash = md5_hex(&js_trim(email).to_lowercase());
    format!("https://www.gravatar.com/avatar/{hash}?s={size}&d=404")
}

/// Every avatar URL worth trying for this author, in priority order, or an empty list when there is no email.
pub fn get_avatar_url_candidates(email: Option<&str>, size: u32) -> Vec<String> {
    // 1. No email (or only white space): the caller renders initials
    let trimmed = match email.map(js_trim) {
        Some(text) if !text.is_empty() => text,
        _ => return Vec::new(),
    };
    // 2. A GitHub noreply address names the account directly, then Gravatar
    if let Some(github) = get_github_avatar_url(trimmed, size) {
        return vec![github, get_gravatar_url(trimmed, size)];
    }
    // 3. Any other email: ask GitHub which account owns it, then Gravatar
    vec![
        get_github_email_avatar_url(trimmed, size),
        get_gravatar_url(trimmed, size),
    ]
}
