//! Paths handed to git after `--`. Git reads them as patterns (pathspecs), not as file names.

/// The pathspec that names exactly this file (or folder). A name with a pattern character, or one that starts like pathspec magic, gets
/// `:(literal)`; every other name stays as it is, so the arguments are the ones `$SRC` builds. Use it for names of files the person picked,
/// never for patterns the person typed.
pub fn literal_pathspec(path: &str) -> String {
    // 1. `*`, `?`, `[` and `\` are read as a pattern; a leading `:` starts pathspec magic.
    match path.starts_with(':') || path.contains(['*', '?', '[', '\\']) {
        true => format!(":(literal){path}"),
        false => path.to_owned(),
    }
}
