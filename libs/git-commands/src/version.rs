//! Parses and compares `git --version` output (Original: `GitVersion`). Ported: $SRC packages/core/src/git/version.ts.
//! The minimum supported version is a Contract (convention §11.3): 2.43.0.

use std::cmp::Ordering;

/// A parsed git version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    pub build: u32,
    /// The trimmed input this was parsed from, e.g. `2.43.0.windows.1`, for display and logging.
    pub raw: String,
}

const VERSION_PREFIX: &str = "git version";

/// JS `Number.parseInt(part, 10)`: optional leading whitespace and sign, then the digits it can read; `None` for NaN.
fn parse_int_prefix(part: &str) -> Option<u32> {
    let s = part.trim_start();
    let s = s.strip_prefix(['+', '-']).unwrap_or(s);
    let digits: String = s.chars().take_while(char::is_ascii_digit).collect();
    // Why: saturate instead of overflowing on absurd inputs.
    digits
        .parse::<u32>()
        .ok()
        .or_else(|| (!digits.is_empty()).then_some(u32::MAX))
}

/// Parses raw `git --version` stdout (or a bare version string).
pub fn parse_git_version(output: &str) -> GitVersion {
    // 1. Strip the "git version " prefix when present; some builds (e.g. MinGW) omit it.
    let trimmed = match output.strip_prefix(VERSION_PREFIX) {
        Some(rest) => rest.trim(),
        None => output.trim(),
    };
    // 2. Split on '.', keep the parts that start with a number (non-numeric parts such as `windows` are skipped).
    let numbers: Vec<u32> = trimmed.split('.').filter_map(parse_int_prefix).collect();
    let at = |i: usize| numbers.get(i).copied().unwrap_or(0);
    GitVersion {
        major: at(0),
        minor: at(1),
        patch: at(2),
        build: at(3),
        raw: trimmed.to_string(),
    }
}

/// `0.0.0.0`: returned when git's version could not be determined.
pub fn unknown_git_version() -> GitVersion {
    GitVersion {
        major: 0,
        minor: 0,
        patch: 0,
        build: 0,
        raw: String::new(),
    }
}

/// The oldest version GitExt reliably supports (convention §11.3). Older is a hard error.
pub fn last_supported_git_version() -> GitVersion {
    parse_git_version("2.43.0")
}

/// The recommended version: green in the settings checklist.
pub fn last_recommended_git_version() -> GitVersion {
    parse_git_version("2.53.0")
}

/// Orders two versions numerically by major, minor, patch, build (Original: GitVersion.Compare).
pub fn compare_git_version(a: &GitVersion, b: &GitVersion) -> Ordering {
    (a.major, a.minor, a.patch, a.build).cmp(&(b.major, b.minor, b.patch, b.build))
}

/// True when `version` is at least `minimum`.
pub fn is_git_version_at_least(version: &GitVersion, minimum: &GitVersion) -> bool {
    compare_git_version(version, minimum) != Ordering::Less
}

/// True when `version` fails to meet the Contract minimum.
pub fn is_unsupported_git_version(version: &GitVersion) -> bool {
    !is_git_version_at_least(version, &last_supported_git_version())
}

/// Features gated by a git release (Original: GitVersion.Support* booleans).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitFeature {
    AmendCommits,
    GuiMergeTool,
    LsFilesFormat,
    NewGitConfigSyntax,
    RangeDiffPath,
    RangeDiffTool,
    RebaseMerges,
    StashStaged,
    UpdateRefs,
    WorktreeZ,
}

/// The release that introduced each feature. Add new gates here, never as an ad hoc version check elsewhere.
fn feature_minimum(feature: GitFeature) -> GitVersion {
    parse_git_version(match feature {
        GitFeature::AmendCommits => "2.32.0",
        GitFeature::GuiMergeTool => "2.20.0",
        GitFeature::LsFilesFormat => "2.42.0",
        GitFeature::NewGitConfigSyntax => "2.46.0",
        GitFeature::RangeDiffPath => "2.38.0",
        GitFeature::RangeDiffTool => "2.19.0",
        GitFeature::RebaseMerges => "2.19.0",
        GitFeature::StashStaged => "2.35.0",
        GitFeature::UpdateRefs => "2.38.0",
        GitFeature::WorktreeZ => "2.36.0",
    })
}

/// True when `version` supports `feature`.
pub fn supports_git_feature(version: &GitVersion, feature: GitFeature) -> bool {
    is_git_version_at_least(version, &feature_minimum(feature))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> GitVersion {
        parse_git_version(s)
    }

    // Ported: $SRC test/git/version.test.ts
    #[test]
    fn strips_the_prefix() {
        let p = v("git version 2.43.0");
        assert_eq!((p.major, p.minor, p.patch, p.build), (2, 43, 0, 0));
    }

    #[test]
    fn windows_suffix_numeric_parts_only() {
        let p = v("2.43.0.windows.1");
        assert_eq!((p.major, p.minor, p.patch, p.build), (2, 43, 0, 1));
        assert_eq!(p.raw, "2.43.0.windows.1");
    }

    #[test]
    fn bare_version_without_prefix() {
        let p = v("2.53.0");
        assert_eq!((p.major, p.minor, p.patch), (2, 53, 0));
    }

    #[test]
    fn orders_by_major_minor_patch() {
        assert_eq!(compare_git_version(&v("2.44.0"), &v("2.43.0")), Ordering::Greater);
        assert_eq!(compare_git_version(&v("2.43.1"), &v("2.43.0")), Ordering::Greater);
        assert_eq!(compare_git_version(&v("2.43.0"), &v("2.43.0")), Ordering::Equal);
    }

    #[test]
    fn at_least_is_inclusive() {
        let min = last_supported_git_version();
        assert!(is_git_version_at_least(&min, &min));
    }

    #[test]
    fn flags_versions_below_the_contract_minimum() {
        assert!(is_unsupported_git_version(&v("2.30.0")));
        assert!(!is_unsupported_git_version(&v("2.43.0")));
        assert!(!is_unsupported_git_version(&v("2.53.0")));
    }

    #[test]
    fn gates_a_feature_by_introduction_version() {
        assert!(supports_git_feature(&v("2.32.0"), GitFeature::AmendCommits));
        assert!(!supports_git_feature(&v("2.31.0"), GitFeature::AmendCommits));
    }

    // Edge: empty and garbage output give 0.0.0.0, a "-rc1" suffix keeps its number, a huge number saturates.
    #[test]
    fn edge_empty_garbage_rc_and_overflow() {
        assert_eq!(
            v(""),
            GitVersion {
                raw: String::new(),
                ..unknown_git_version()
            }
        );
        assert_eq!(v("not a version").major, 0);
        assert_eq!(v("git version 2.44.0-rc1").minor, 44);
        assert_eq!(v("99999999999.1.1").major, u32::MAX);
        assert!(is_unsupported_git_version(&unknown_git_version()));
    }
}
