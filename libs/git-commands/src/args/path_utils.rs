//! Path conversion helpers (Original: `PathUtil`). Ported: $SRC packages/core/src/git/args/path-utils.ts.
//! Core never reads the OS: every function that behaves differently per OS takes the separator as a parameter.

pub const POSIX_SEPARATOR: char = '/';
pub const WINDOWS_SEPARATOR: char = '\\';

/// Replaces `\` with `/` (Original: PathUtil.ToPosixPath).
pub fn to_posix_path(path: &str) -> String {
    path.replace(WINDOWS_SEPARATOR, "/")
}

/// Replaces `/` with the given native separator (Original: PathUtil.ToNativePath).
pub fn to_native_path(path: &str, native_separator: char) -> String {
    path.replace(POSIX_SEPARATOR, &native_separator.to_string())
}

/// `X:\a\b` → `<prefix>x/a/b`, for WSL (`/mnt/`) and Cygwin (`/cygdrive/`) path forms.
fn to_mount_path(path: &str, prefix: &str) -> String {
    // 1. Normalize separators first.
    let posix = to_posix_path(path);
    // 2. `^([a-zA-Z]):(.*)$`: a drive letter, a colon, anything after.
    let mut chars = posix.chars();
    match (chars.next(), chars.next()) {
        (Some(drive), Some(':')) if drive.is_ascii_alphabetic() => {
            format!("{prefix}{}{}", drive.to_ascii_lowercase(), &posix[2..])
        }
        _ => posix,
    }
}

/// Original: PathUtil.ToWslPath.
pub fn to_wsl_path(path: &str) -> String {
    to_mount_path(path, "/mnt/")
}

/// Original: PathUtil.ToCygwinPath.
pub fn to_cygwin_path(path: &str) -> String {
    to_mount_path(path, "/cygdrive/")
}

/// Strips one trailing separator (`/` or `\`), if present.
pub fn remove_trailing_path_separator(dir_path: &str) -> String {
    dir_path.strip_suffix(['/', '\\']).unwrap_or(dir_path).to_string()
}

/// Adds a trailing separator when `dir_path` does not already end with one; empty stays empty.
pub fn ensure_trailing_path_separator(dir_path: &str, native_separator: char) -> String {
    if dir_path.is_empty() || dir_path.ends_with(['/', '\\']) {
        return dir_path.to_string();
    }
    format!("{dir_path}{native_separator}")
}

/// True for a character git accepts in a branch name / loose-ref file name (Original: PathUtil.IsValidPathChar:
/// printable ASCII minus `^ : " < >`; the shared cross-OS subset).
pub fn is_valid_path_char(ch: char) -> bool {
    let code = ch as u32;
    if code <= 0x20 || code == 0x7f {
        return false;
    }
    !matches!(ch, '^' | ':' | '"' | '<' | '>')
}

/// The file-name portion after the last `/` or `\`.
pub fn get_file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_string()
}

/// True when `url` looks like a git remote URL: a well-formed absolute URI without `?` / `#`, or a path ending in
/// `.git` / `.git/` (Original: PathUtil.CanBeGitURL minus the local working-dir check).
pub fn can_be_git_url(url: Option<&str>) -> bool {
    let Some(url) = url else { return false };
    // 1. Blank input is never a URL.
    if url.trim().is_empty() {
        return false;
    }
    // 2. A `.git` path or a `.git/` path passes without further checks.
    if url.ends_with(".git") || url.ends_with(".git/") {
        return true;
    }
    // 3. `^[a-zA-Z][a-zA-Z0-9+.-]*://\S+$` without `?` or `#`.
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    let mut sc = scheme.chars();
    let scheme_ok = sc.next().is_some_and(|c| c.is_ascii_alphabetic())
        && sc.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'));
    scheme_ok && !rest.is_empty() && !rest.chars().any(char::is_whitespace) && !url.contains(['?', '#'])
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ported: $SRC test/git/args/path-utils.test.ts
    #[test]
    fn posix_and_native_conversion() {
        assert_eq!(to_posix_path("a\\b\\c"), "a/b/c");
        assert_eq!(to_native_path("a/b/c", '\\'), "a\\b\\c");
    }

    #[test]
    fn wsl_and_cygwin_drive_paths() {
        assert_eq!(to_wsl_path("C:\\Users\\me"), "/mnt/c/Users/me");
        assert_eq!(to_cygwin_path("D:\\repo"), "/cygdrive/d/repo");
    }

    #[test]
    fn non_drive_path_only_normalized() {
        assert_eq!(to_wsl_path("/already/posix"), "/already/posix");
    }

    #[test]
    fn removes_exactly_one_trailing_separator() {
        assert_eq!(remove_trailing_path_separator("/a/b/"), "/a/b");
        assert_eq!(remove_trailing_path_separator("/a/b"), "/a/b");
    }

    #[test]
    fn adds_separator_only_when_missing() {
        assert_eq!(ensure_trailing_path_separator("/a/b", '/'), "/a/b/");
        assert_eq!(ensure_trailing_path_separator("/a/b/", '/'), "/a/b/");
    }

    #[test]
    fn rejects_control_and_forbidden_punctuation() {
        for c in ['\u{1}', '^', ':', '"'] {
            assert!(!is_valid_path_char(c), "{c:?}");
        }
    }

    #[test]
    fn accepts_ordinary_chars() {
        assert!(is_valid_path_char('a'));
        assert!(is_valid_path_char('-'));
    }

    #[test]
    fn file_name_for_either_separator() {
        assert_eq!(get_file_name("a/b/c.txt"), "c.txt");
        assert_eq!(get_file_name("a\\b\\c.txt"), "c.txt");
        assert_eq!(get_file_name("c.txt"), "c.txt");
    }

    #[test]
    fn git_url_https_and_ssh() {
        assert!(can_be_git_url(Some("https://example.com/repo.git")));
        assert!(can_be_git_url(Some("ssh://git@example.com/repo.git")));
    }

    #[test]
    fn git_url_bare_dot_git_path() {
        assert!(can_be_git_url(Some("/home/me/repo.git")));
    }

    #[test]
    fn git_url_rejects_blank() {
        assert!(!can_be_git_url(Some("")));
        assert!(!can_be_git_url(None));
    }

    // Edge: query / fragment / whitespace / missing host / lone scheme are rejected; empty path stays empty;
    // a drive letter alone is not a drive path; unicode file names work.
    #[test]
    fn edge_cases() {
        assert!(!can_be_git_url(Some("https://h/x?y=1")));
        assert!(!can_be_git_url(Some("https://h/x#f")));
        assert!(!can_be_git_url(Some("https://h /x")));
        assert!(!can_be_git_url(Some("https://")));
        assert!(!can_be_git_url(Some("plain/path")));
        assert_eq!(ensure_trailing_path_separator("", '/'), "");
        assert_eq!(to_wsl_path("C:"), "/mnt/c");
        assert_eq!(to_wsl_path("1:\\x"), "1:/x");
        assert_eq!(get_file_name("dir/功能.txt"), "功能.txt");
        assert_eq!(get_file_name(""), "");
    }
}
