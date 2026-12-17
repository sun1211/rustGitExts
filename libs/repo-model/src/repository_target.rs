//! Where "Create new repository" puts the repository and what it is called. Shared by every app so the name is
//! detected the same way everywhere. A location typed or picked on its own *is* the repository folder; a typed name
//! makes the location its parent.

use crate::text::js_trim;

/// Why a target cannot be created yet. A [`RepositoryTarget`] without a problem is ready.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepositoryTargetProblem {
    NoLocation,
    NoName,
    InvalidName,
}

/// Whether the name was typed by the user or detected from the location.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameSource {
    Typed,
    Detected,
}

/// The resolved target: the folder to run `git init` in, and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepositoryTarget {
    /// The folder `git init` runs in (created when missing); empty while the location is unknown.
    pub path: String,
    /// The repository's name, which is its folder's name.
    pub name: String,
    pub name_source: NameSource,
    /// What blocks creating the repository, or `None` when it can be created.
    pub problem: Option<RepositoryTargetProblem>,
}

/// Whether `c` may not appear in a portable folder name: separators, Windows-reserved characters, controls U+0000-U+001F.
fn is_invalid_name_character(c: char) -> bool {
    matches!(c, '\\' | '/' | '<' | '>' | ':' | '"' | '|' | '?' | '*') || c <= '\u{1f}'
}

/// Whether `c` is a path separator in either style.
fn is_separator(c: char) -> bool {
    c == '/' || c == '\\'
}

/// `text` without trailing separators.
fn trim_trailing_separators(text: &str) -> &str {
    text.trim_end_matches(is_separator)
}

/// Whether `text` is a bare drive such as `C:` (a letter, then a colon, nothing else).
fn is_bare_drive(text: &str) -> bool {
    let mut chars = text.chars();
    matches!((chars.next(), chars.next(), chars.next()), (Some(letter), Some(':'), None) if letter.is_ascii_alphabetic())
}

/// Last path segment of `path` (`/work/app/` -> `app`, `C:\work\app` -> `app`); empty for a root.
pub fn folder_name_of(path: &str) -> String {
    // 1. A trailing separator must not make the last segment empty
    let trimmed = trim_trailing_separators(js_trim(path));
    // 2. "C:" is a drive root, not a folder called "C:"
    if is_bare_drive(trimmed) {
        return String::new();
    }
    // 3. Either separator may appear; the name is what follows the last one (or everything when there is none)
    match trimmed.rfind(is_separator) {
        Some(index) => trimmed[index + 1..].to_owned(),
        None => trimmed.to_owned(),
    }
}

/// `directory` + `name` with one separator between them, in the style `directory` already uses.
pub fn join_folder_path(directory: &str, name: &str) -> String {
    // 1. Nothing to put a separator between
    if directory.is_empty() || name.is_empty() {
        return format!("{directory}{name}");
    }
    // 2. A path written only with backslashes is a Windows path: keep its separator style
    let separator = if directory.contains('\\') && !directory.contains('/') {
        '\\'
    } else {
        '/'
    };
    // 3. Drop trailing separators first so "/work/" + "app" never becomes "/work//app"
    format!("{}{separator}{name}", trim_trailing_separators(directory))
}

/// Why `name` cannot be the name of a new repository folder, or `None` when it can.
pub fn get_repository_name_problem(name: &str) -> Option<RepositoryTargetProblem> {
    let trimmed = js_trim(name);
    // 1. Blank counts as empty
    if trimmed.is_empty() {
        return Some(RepositoryTargetProblem::NoName);
    }
    // 2. "." and ".." resolve to existing folders; a trailing dot is silently dropped by Windows
    if trimmed == "." || trimmed == ".." || trimmed.ends_with('.') {
        return Some(RepositoryTargetProblem::InvalidName);
    }
    // 3. A separator would nest folders, and the other characters fail on Windows
    if trimmed.chars().any(is_invalid_name_character) {
        return Some(RepositoryTargetProblem::InvalidName);
    }
    None
}

/// `path` without trailing separators, except for a root, whose separator is part of its meaning.
fn strip_trailing_separators(path: &str) -> &str {
    let stripped = trim_trailing_separators(path);
    // "/" strips to "" and "C:\" to "C:" (the drive's *current* folder): keep roots as typed
    if stripped.is_empty() || is_bare_drive(stripped) {
        return path;
    }
    stripped
}

/// A missing location is the only problem a location can have on its own.
fn get_location_problem(location: &str) -> Option<RepositoryTargetProblem> {
    location.is_empty().then_some(RepositoryTargetProblem::NoLocation)
}

/// Resolves the Location and Name boxes into the folder to create and the repository's name.
///
/// - `typed_name == None`: the location *is* the repository folder; its name is detected from the last segment.
/// - `typed_name == Some(..)`: the location is the parent and the repository is `<location>/<name>`.
pub fn resolve_repository_target(location: &str, typed_name: Option<&str>) -> RepositoryTarget {
    let trimmed_location = js_trim(location);
    // 1. A typed name always wins: the location becomes its parent folder
    if let Some(typed) = typed_name {
        let name = js_trim(typed);
        // 1a. A name problem is reported before a missing location: it is what the user is typing now
        let problem = get_repository_name_problem(name).or_else(|| get_location_problem(trimmed_location));
        // 1b. Without a usable location there is no path yet, even though the name is already known
        let path = if problem.is_some() {
            String::new()
        } else {
            join_folder_path(trimmed_location, name)
        };
        return RepositoryTarget {
            path,
            name: name.to_owned(),
            name_source: NameSource::Typed,
            problem,
        };
    }
    // 2. No name typed: detect it from the location. Only emptiness is checked: a detected name is never rejected
    //    for characters the OS itself allowed in that folder's name
    let name = folder_name_of(trimmed_location);
    let problem = get_location_problem(trimmed_location)
        .or_else(|| name.is_empty().then_some(RepositoryTargetProblem::NoName));
    RepositoryTarget {
        path: strip_trailing_separators(trimmed_location).to_owned(),
        name,
        name_source: NameSource::Detected,
        problem,
    }
}
