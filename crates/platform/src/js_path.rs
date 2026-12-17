//! Node's `path.posix` and `path.win32` (`join`, `normalize`, `dirname`, `isAbsolute`) as pure string functions.
//!
//! Why: git discovery reasons about the PATHS OF ANOTHER OS than the one it runs on in its tests (a Windows exec-path on
//! a Linux CI machine), and `std::path` always follows the host. The algorithms are Node's own, so the results match
//! what `$SRC` computed. Not covered: the colon guard Node >= 20 adds for relative win32 paths containing `:`.

/// Splits a path into characters (all separators are ASCII, so char indices are enough).
fn chars_of(text: &str) -> Vec<char> {
    text.chars().collect()
}

/// Node's `normalizeString`: resolves `.` and `..` segments, collapsing repeated separators.
fn normalize_string(
    path: &[char],
    allow_above_root: bool,
    separator: char,
    is_separator: fn(char) -> bool,
) -> String {
    let mut result: Vec<char> = Vec::new();
    // `last_segment_length` and `last_slash` are signed because they start at -1 in Node
    let mut last_segment_length: isize = 0;
    let mut last_slash: isize = -1;
    let mut dots: isize = 0;
    let mut index: usize = 0;
    // 1. One extra iteration with a virtual separator closes the last segment
    loop {
        let code = if index < path.len() {
            path[index]
        } else if index == path.len() {
            separator
        } else {
            break;
        };
        let at = index as isize;
        if is_separator(code) || index == path.len() {
            // 2. An empty segment (two separators in a row) and a "." segment add nothing
            if last_slash == at - 1 || dots == 1 {
                // no-op
            } else if dots == 2 {
                // 3. ".." removes the last kept segment, unless that segment is itself ".."
                let ends_with_dotdot = result.len() >= 2
                    && last_segment_length == 2
                    && result[result.len() - 1] == '.'
                    && result[result.len() - 2] == '.';
                if !ends_with_dotdot {
                    if result.len() > 2 {
                        match result.iter().rposition(|c| *c == separator) {
                            None => {
                                result.clear();
                                last_segment_length = 0;
                            }
                            Some(position) => {
                                result.truncate(position);
                                let previous = result
                                    .iter()
                                    .rposition(|c| *c == separator)
                                    .map_or(-1, |p| p as isize);
                                last_segment_length = result.len() as isize - 1 - previous;
                            }
                        }
                        last_slash = at;
                        dots = 0;
                        index += 1;
                        continue;
                    } else if !result.is_empty() {
                        result.clear();
                        last_segment_length = 0;
                        last_slash = at;
                        dots = 0;
                        index += 1;
                        continue;
                    }
                }
                // 4. Above the root a relative path keeps its ".."
                if allow_above_root {
                    if !result.is_empty() {
                        result.push(separator);
                    }
                    result.extend(['.', '.']);
                    last_segment_length = 2;
                }
            } else {
                // 5. An ordinary segment is appended after a separator (unless it is the first one)
                if !result.is_empty() {
                    result.push(separator);
                }
                result.extend(&path[(last_slash + 1) as usize..index]);
                last_segment_length = at - last_slash - 1;
            }
            last_slash = at;
            dots = 0;
        } else if code == '.' && dots != -1 {
            dots += 1;
        } else {
            dots = -1;
        }
        index += 1;
    }
    result.into_iter().collect()
}

/// `path.posix`.
pub mod posix {
    use super::{chars_of, normalize_string};

    fn is_separator(c: char) -> bool {
        c == '/'
    }

    /// `path.posix.isAbsolute`.
    pub fn is_absolute(path: &str) -> bool {
        path.starts_with('/')
    }

    /// `path.posix.normalize`.
    pub fn normalize(path: &str) -> String {
        if path.is_empty() {
            return ".".to_owned();
        }
        let absolute = path.starts_with('/');
        let trailing = path.ends_with('/');
        let mut normalized = normalize_string(&chars_of(path), !absolute, '/', is_separator);
        if normalized.is_empty() {
            if absolute {
                return "/".to_owned();
            }
            return if trailing { "./".to_owned() } else { ".".to_owned() };
        }
        if trailing {
            normalized.push('/');
        }
        if absolute {
            format!("/{normalized}")
        } else {
            normalized
        }
    }

    /// `path.posix.join`.
    pub fn join(parts: &[&str]) -> String {
        let joined: Vec<&str> = parts.iter().copied().filter(|part| !part.is_empty()).collect();
        if joined.is_empty() {
            return ".".to_owned();
        }
        normalize(&joined.join("/"))
    }
}

/// `path.win32`.
pub mod win32 {
    use super::{chars_of, normalize_string};

    fn is_separator(c: char) -> bool {
        c == '/' || c == '\\'
    }

    fn is_device_root(c: char) -> bool {
        c.is_ascii_alphabetic()
    }

    /// Position after the run of non-separators starting at `from`.
    fn skip_name(chars: &[char], mut from: usize) -> usize {
        while from < chars.len() && !is_separator(chars[from]) {
            from += 1;
        }
        from
    }

    /// Position after the run of separators starting at `from`.
    fn skip_separators(chars: &[char], mut from: usize) -> usize {
        while from < chars.len() && is_separator(chars[from]) {
            from += 1;
        }
        from
    }

    /// `path.win32.isAbsolute`.
    pub fn is_absolute(path: &str) -> bool {
        let chars = chars_of(path);
        let Some(&first) = chars.first() else {
            return false;
        };
        if is_separator(first) {
            return true;
        }
        is_device_root(first) && chars.len() > 2 && chars[1] == ':' && is_separator(chars[2])
    }

    /// `path.win32.normalize`.
    pub fn normalize(path: &str) -> String {
        let chars = chars_of(path);
        let len = chars.len();
        if len == 0 {
            return ".".to_owned();
        }
        if len == 1 {
            return if chars[0] == '/' {
                "\\".to_owned()
            } else {
                path.to_owned()
            };
        }
        let mut root_end = 0;
        let mut device: Option<String> = None;
        let mut absolute = false;
        if is_separator(chars[0]) {
            absolute = true;
            if is_separator(chars[1]) {
                // 1. A UNC path: `\\server\share`
                let mut j = skip_name(&chars, 2);
                if j < len && j != 2 {
                    let first_part: String = chars[2..j].iter().collect();
                    let after_first = j;
                    j = skip_separators(&chars, j);
                    if j < len && j != after_first && (first_part == "." || first_part == "?") {
                        // Device path (`\\.\` or `\\?\`, Node >= 22): the name after it is ordinary path text, so `..` can remove it
                        device = Some(format!("\\\\{first_part}"));
                        root_end = j;
                    } else if j < len && j != after_first {
                        let share_start = j;
                        j = skip_name(&chars, j);
                        if j == len {
                            // The path is only `\\server\share`: it gets its own trailing separator
                            let share: String = chars[share_start..].iter().collect();
                            return format!("\\\\{first_part}\\{share}\\");
                        }
                        if j != share_start {
                            let share: String = chars[share_start..j].iter().collect();
                            device = Some(format!("\\\\{first_part}\\{share}"));
                            root_end = j;
                        }
                    }
                }
            } else {
                root_end = 1;
            }
        } else if is_device_root(chars[0]) && chars[1] == ':' {
            // 2. A drive: `C:` or `C:\`
            device = Some(chars[..2].iter().collect());
            root_end = 2;
            if len > 2 && is_separator(chars[2]) {
                absolute = true;
                root_end = 3;
            }
        }
        let mut tail = if root_end < len {
            normalize_string(&chars[root_end..], !absolute, '\\', is_separator)
        } else {
            String::new()
        };
        if tail.is_empty() && !absolute {
            tail = ".".to_owned();
        }
        if !tail.is_empty() && is_separator(chars[len - 1]) {
            tail.push('\\');
        }
        match (device, absolute) {
            (None, true) => format!("\\{tail}"),
            (None, false) => tail,
            (Some(device), true) => format!("{device}\\{tail}"),
            (Some(device), false) => format!("{device}{tail}"),
        }
    }

    /// `path.win32.join`.
    pub fn join(parts: &[&str]) -> String {
        let non_empty: Vec<&str> = parts.iter().copied().filter(|part| !part.is_empty()).collect();
        let Some(first_part) = non_empty.first() else {
            return ".".to_owned();
        };
        let mut joined = non_empty.join("\\");
        // 1. Count the leading separators of the first part: a UNC path keeps its two, anything else collapses to one
        let first: Vec<char> = first_part.chars().collect();
        let mut needs_replace = true;
        let mut slash_count = 0;
        if is_separator(first[0]) {
            slash_count += 1;
            if first.len() > 1 && is_separator(first[1]) {
                slash_count += 1;
                if first.len() > 2 {
                    if is_separator(first[2]) {
                        slash_count += 1;
                    } else {
                        needs_replace = false;
                    }
                }
            }
        }
        if needs_replace {
            let chars: Vec<char> = joined.chars().collect();
            while slash_count < chars.len() && is_separator(chars[slash_count]) {
                slash_count += 1;
            }
            if slash_count >= 2 {
                joined = format!("\\{}", chars[slash_count..].iter().collect::<String>());
            }
        }
        normalize(&joined)
    }

    /// `path.win32.dirname`.
    pub fn dirname(path: &str) -> String {
        let chars = chars_of(path);
        let len = chars.len();
        if len == 0 {
            return ".".to_owned();
        }
        if len == 1 {
            return if is_separator(chars[0]) {
                path.to_owned()
            } else {
                ".".to_owned()
            };
        }
        let mut root_end: isize = -1;
        let mut offset = 0;
        if is_separator(chars[0]) {
            root_end = 1;
            offset = 1;
            if is_separator(chars[1]) {
                let mut j = skip_name(&chars, 2);
                if j < len && j != 2 {
                    let after_first = j;
                    j = skip_separators(&chars, j);
                    if j < len && j != after_first {
                        let share_start = j;
                        j = skip_name(&chars, j);
                        if j == len {
                            return path.to_owned();
                        }
                        if j != share_start {
                            root_end = j as isize + 1;
                            offset = j + 1;
                        }
                    }
                }
            }
        } else if is_device_root(chars[0]) && chars[1] == ':' {
            root_end = if len > 2 && is_separator(chars[2]) { 3 } else { 2 };
            offset = root_end as usize;
        }
        // 2. The last separator after the root that follows a real name ends the directory part
        let mut end: isize = -1;
        let mut matched_slash = true;
        let mut index = len;
        while index > offset {
            index -= 1;
            if is_separator(chars[index]) {
                if !matched_slash {
                    end = index as isize;
                    break;
                }
            } else {
                matched_slash = false;
            }
        }
        if end == -1 {
            if root_end == -1 {
                return ".".to_owned();
            }
            end = root_end;
        }
        chars[..end as usize].iter().collect()
    }
}
