//! Finds the system `git` executable (ARCHITECTURE 7.4 `GitDiscovery`). Tries PATH first, then the well-known per-OS
//! install locations, running `--version` at each candidate to confirm it is really git.
//!
//! Ported: `$SRC` `packages/node/src/git-discovery.ts`.

use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::js_path::{posix, win32};

/// A git found on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredGit {
    /// What the runner spawns: after [`resolve_direct_git`], the real binary rather than a launcher.
    pub path: String,
    pub version: String,
    /// What discovery found before it looked for the real binary (for diagnostics and the About dialog).
    pub launcher_path: Option<String>,
    /// Folders to put at the front of the child's `PATH` (Windows only, behind `GITEXT_DIRECT_GIT=1`): the `cmd\git.exe`
    /// launcher adds them for ssh and credential helpers, and spawning the inner binary directly skips the launcher.
    pub path_prepend: Vec<String>,
}

/// The systems git discovery knows the install locations of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscoveryPlatform {
    Mac,
    Windows,
    Linux,
}

/// What discovery needs from the system, injectable for tests.
pub trait DiscoveryDeps {
    /// Runs `<git_path> <args>`; the trimmed stdout, or `None` when it cannot start or exits non-zero.
    fn run(&self, git_path: &str, args: &[&str]) -> Option<String>;
    /// Whether `path` names an executable file.
    fn is_executable(&self, path: &str) -> bool;
}

/// The real system: spawns processes and looks at the file system.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemDiscoveryDeps;

impl DiscoveryDeps for SystemDiscoveryDeps {
    fn run(&self, git_path: &str, args: &[&str]) -> Option<String> {
        // 1. argv only, no shell; stdin closed so nothing can wait for input
        let mut command = Command::new(git_path);
        command.args(args).stdin(Stdio::null()).stderr(Stdio::null());
        crate::process::hide_console(&mut command);
        let output = command.output().ok()?;
        // 2. A non-zero exit means "not usable"
        if !output.status.success() {
            return None;
        }
        // 3. Decode as UTF-8 (lossy) and trim like JS `trim()`
        Some(
            String::from_utf8_lossy(&output.stdout)
                .trim_matches(is_js_space)
                .to_owned(),
        )
    }

    fn is_executable(&self, path: &str) -> bool {
        is_executable_file(Path::new(path))
    }
}

/// ECMAScript white space (Rust's `trim` differs on U+0085 and U+FEFF).
fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\u{9}'..='\u{d}' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// Whether `path` is a regular file the current user may execute (`access(X_OK)` in `$SRC`).
fn is_executable_file(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Any execute bit; the owner/group distinction is not worth a `getuid` here
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Where each OS usually installs git, in the order `$SRC` tries them.
fn well_known_paths(platform: DiscoveryPlatform) -> &'static [&'static str] {
    match platform {
        DiscoveryPlatform::Mac => &["/opt/homebrew/bin/git", "/usr/local/bin/git", "/usr/bin/git"],
        DiscoveryPlatform::Windows => &[
            "C:\\Program Files\\Git\\cmd\\git.exe",
            "C:\\Program Files (x86)\\Git\\cmd\\git.exe",
        ],
        DiscoveryPlatform::Linux => &["/usr/bin/git", "/usr/local/bin/git"],
    }
}

/// `GITEXT_DIRECT_GIT`: `0` turns the direct binary off everywhere; `1` turns it on for Windows too, where it is off by default.
pub const DIRECT_GIT_ENV: &str = "GITEXT_DIRECT_GIT";

/// The folders Git for Windows' `cmd\git.exe` launcher puts on `PATH` before it starts `mingw64\bin\git.exe`:
/// `<root>\mingw64\bin` and `<root>\usr\bin` (ssh, the credential helpers, sh). Derived from the exec-path
/// (`<root>\mingw64\libexec\git-core`), so it follows wherever Git was installed.
pub fn windows_path_prepend_for(exec_path: &str) -> Vec<String> {
    // 1. Two levels up from `libexec\git-core` is the mingw64 folder
    let mingw_root = win32::dirname(&win32::dirname(exec_path));
    // 2. `<mingw64>\bin`, and `<git root>\usr\bin` one level above mingw64
    vec![
        win32::join(&[&mingw_root, "bin"]),
        win32::join(&[&win32::dirname(&mingw_root), "usr", "bin"]),
    ]
}

/// Looks behind a launcher for the real git binary, so every later process skips the launcher's extra hop.
///
/// On macOS an app started from Finder gets launchd's minimal `PATH`, where `git` is the `xcode-select` shim that runs
/// `xcrun` and only then the real git (about 7 ms per process). It runs `<found> --exec-path` and takes
/// `<exec-path>/git`. The candidate is accepted ONLY when it is executable and answers `--version` and `--exec-path`
/// exactly as the launcher does: same version means the same git, same exec-path means it finds the same helpers.
/// Anything else, and the original path stays. Windows is off by default (`cmd\git.exe` also sets up `PATH`); the
/// `GITEXT_DIRECT_GIT=1` environment variable opts in.
pub fn resolve_direct_git(
    found: DiscoveredGit,
    platform: DiscoveryPlatform,
    deps: &dyn DiscoveryDeps,
    env: &HashMap<String, String>,
) -> DiscoveredGit {
    let flag = env.get(DIRECT_GIT_ENV).map(String::as_str);
    let windows = platform == DiscoveryPlatform::Windows;
    // 1. Switched off: explicitly, or Windows without the opt-in
    if flag == Some("0") || (windows && flag != Some("1")) {
        return found;
    }
    // 2. Ask the launcher where git's own programs live; nothing printed means nothing to try
    let Some(exec_path) = deps
        .run(&found.path, &["--exec-path"])
        .filter(|text| !text.is_empty())
    else {
        return found;
    };
    // 3. The candidate is `<exec-path>/git` (`git.exe` on Windows), joined with that OS's path rules
    let candidate = if windows {
        win32::join(&[&exec_path, "git.exe"])
    } else {
        posix::join(&[&exec_path, "git"])
    };
    // 4. The path may be relative to the launcher or not exist (a git built without a libexec copy)
    let absolute = if windows {
        win32::is_absolute(&candidate)
    } else {
        posix::is_absolute(&candidate)
    };
    if !absolute || !deps.is_executable(&candidate) {
        return found;
    }
    // 5. Same version AND same exec-path, or it is not provably the same git
    let version = deps.run(&candidate, &["--version"]);
    let candidate_exec_path = deps.run(&candidate, &["--exec-path"]);
    if version.as_deref() != Some(found.version.as_str())
        || candidate_exec_path.as_deref() != Some(exec_path.as_str())
    {
        return found;
    }
    DiscoveredGit {
        path: candidate,
        version: found.version.clone(),
        launcher_path: Some(found.path),
        path_prepend: if windows {
            windows_path_prepend_for(&exec_path)
        } else {
            Vec::new()
        },
    }
}

/// First `git` that answers `--version`: the one on `PATH`, then the well-known per-OS install paths.
fn find_git(platform: DiscoveryPlatform, deps: &dyn DiscoveryDeps) -> Option<DiscoveredGit> {
    // 1. `PATH` first: spawning the bare name makes the OS search it (works on every OS)
    if let Some(version) = deps.run("git", &["--version"]) {
        return Some(DiscoveredGit {
            path: "git".to_owned(),
            version,
            launcher_path: None,
            path_prepend: Vec::new(),
        });
    }
    // 2. Then each well-known location that exists and answers
    for candidate in well_known_paths(platform) {
        if !deps.is_executable(candidate) {
            continue;
        }
        if let Some(version) = deps.run(candidate, &["--version"]) {
            return Some(DiscoveredGit {
                path: (*candidate).to_owned(),
                version,
                launcher_path: None,
                path_prepend: Vec::new(),
            });
        }
    }
    None
}

/// Finds git: `PATH` first, then the well-known per-OS install paths; `None` if none work. A launcher is replaced by the
/// real binary when that is provably the same git ([`resolve_direct_git`]).
pub fn discover_git(
    platform: DiscoveryPlatform,
    deps: &dyn DiscoveryDeps,
    env: &HashMap<String, String>,
) -> Option<DiscoveredGit> {
    find_git(platform, deps).map(|found| resolve_direct_git(found, platform, deps, env))
}

/// The platform this build runs on (anything that is not macOS or Windows counts as Linux, like `$SRC`'s fallback).
pub fn current_platform() -> DiscoveryPlatform {
    if cfg!(target_os = "macos") {
        DiscoveryPlatform::Mac
    } else if cfg!(target_os = "windows") {
        DiscoveryPlatform::Windows
    } else {
        DiscoveryPlatform::Linux
    }
}

/// [`discover_git`] on the real system and process environment.
pub fn discover_system_git() -> Option<DiscoveredGit> {
    let env: HashMap<String, String> = std::env::vars().collect();
    discover_git(current_platform(), &SystemDiscoveryDeps, &env)
}
