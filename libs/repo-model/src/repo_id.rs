//! Comparing repository ids. An id is the working directory as the app first spelled it; two spellings of one folder
//! reliably differ only by a trailing separator. Symlinks are NOT resolved (that needs the file system).

/// `id` without trailing path separators (a bare root such as `/` or `C:\` is kept as it is).
pub fn normalize_repo_id(id: &str) -> &str {
    let mut rest = id;
    // 1. Strip one trailing "/" or "\" at a time (both are one byte, so slicing one byte off is safe)
    while rest.ends_with(['/', '\\']) {
        // 2. Never strip the last remaining unit: "/" stays "/" ("$SRC" loops while `end > 1`, counted in UTF-16 units)
        let units = rest.encode_utf16().count();
        if units <= 1 {
            break;
        }
        // 3. Never strip the separator of a drive root: exactly three units with a colon in the middle ("C:\")
        if units == 3 && rest.chars().nth(1) == Some(':') {
            break;
        }
        rest = &rest[..rest.len() - 1];
    }
    rest
}

/// True when both ids name the same repository (ignoring a trailing separator).
pub fn is_same_repo_id(a: &str, b: &str) -> bool {
    normalize_repo_id(a) == normalize_repo_id(b)
}
