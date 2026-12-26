//! `cargo xtask layers`: enforces the dependency rules of ARCHITECTURE §5.1-§5.3.

use std::collections::BTreeMap;
use std::process::Command;

/// One workspace crate as read from `cargo metadata`.
pub struct Pkg {
    pub name: String,
    /// Path relative to the workspace root, with `/` separators (e.g. `libs/git-model`).
    pub dir: String,
    /// Names of all normal and build dependencies (workspace or external).
    pub deps: Vec<String>,
}

/// UI and windowing crates the headless core must never reach (§5.2 rule 1).
const UI_CRATES: &[&str] = &["egui", "eframe", "winit", "wgpu", "muda"];

/// Libraries and what each may depend on (§5.3 table); everything else is forbidden.
fn lib_allowed(name: &str) -> Option<&'static [&'static str]> {
    // Why: `diff-model` also needs the parsers; `menu-model` also needs the hotkeys model.
    Some(match name {
        "gx-git-model" | "gx-redact" | "gx-settings-model" => &[],
        "gx-git-commands" | "gx-git-parsers" | "gx-graph" | "gx-revision-filter" | "gx-hotkeys-model"
        | "gx-scripts-model" | "gx-search" | "gx-repo-model" | "gx-links" => &["gx-git-model"],
        // Why: the engine's tests run against `FakeGitRunner` / `TempRepo` from the `gx-test-support` test crate.
        "gx-git-engine" => &[
            "gx-git-model",
            "gx-git-commands",
            "gx-git-parsers",
            "gx-redact",
            "gx-contracts",
            "gx-test-support",
        ],
        // Why: the patch tests check built patches with the real `git apply` in a `TempRepo` from `gx-test-support`.
        "gx-diff-model" => &["gx-git-model", "gx-git-parsers", "gx-test-support"],
        // Why: `os-integration` takes the dock-badge mode and `window-chrome` the interface style, both defined by the settings registry.
        "gx-desktop-model" => &["gx-git-model", "gx-settings-model"],
        // Why: menu entries carry `AppCommand`s, which live in the L0 contracts crate.
        "gx-menu-model" => &["gx-git-model", "gx-hotkeys-model", "gx-contracts"],
        _ => return None,
    })
}

/// Level of a crate from its directory (§5.1); `None` for xtask and unknown paths.
fn level(dir: &str) -> Option<u8> {
    if dir == "crates/contracts" {
        Some(0)
    } else if dir.starts_with("libs/") || dir == "crates/platform" {
        Some(1)
    } else if dir == "crates/kernel" {
        Some(2)
    } else if dir.starts_with("features/") {
        Some(3)
    } else if matches!(
        dir,
        "crates/ui-kit" | "crates/shell" | "crates/control" | "crates/screens"
    ) {
        Some(4)
    } else if dir.starts_with("apps/") {
        Some(5)
    } else {
        None
    }
}

// Why: pure function so the rules are unit-tested without cargo.
pub fn check(pkgs: &[Pkg]) -> Vec<String> {
    let mut errors = Vec::new();
    // 1. Index crates by name to look up the level of each dependency.
    let by_name: BTreeMap<&str, &Pkg> = pkgs.iter().map(|p| (p.name.as_str(), p)).collect();
    for p in pkgs {
        let Some(lvl) = level(&p.dir) else { continue };
        for dep in &p.deps {
            // 2. L0-L3 never depend on UI or windowing crates.
            if lvl <= 3 && UI_CRATES.contains(&dep.as_str()) {
                errors.push(format!("{} (L{lvl}) depends on UI crate {dep}", p.name));
            }
            // 3. A feature never depends on another feature crate.
            if p.dir.starts_with("features/")
                && p.name != "gx-feature-catalog"
                && dep.starts_with("gx-feature-")
            {
                errors.push(format!("{} depends on feature {dep}", p.name));
            }
            // 4. Libraries may only use the libraries of their row in §5.3.
            if p.dir.starts_with("libs/") && dep.starts_with("gx-") {
                let ok = lib_allowed(&p.name).is_some_and(|allowed| allowed.contains(&dep.as_str()));
                if !ok {
                    errors.push(format!("library {} may not depend on {dep}", p.name));
                }
            }
            // 5. No crate depends on a higher level (test crates are exempt).
            if let Some(dp) = by_name.get(dep.as_str()) {
                if let Some(dl) = level(&dp.dir) {
                    if dl > lvl {
                        errors.push(format!(
                            "{} (L{lvl}) depends on higher level {dep} (L{dl})",
                            p.name
                        ));
                    }
                }
            }
        }
    }
    errors
}

// Why: the OS-code rule (§5.2) is about source text, so scan files of crates that may not use it.
fn scan_os_code(pkgs: &[Pkg], root: &str) -> Vec<String> {
    let mut errors = Vec::new();
    // 1. Patterns allowed only in crates/platform and apps/gitext.
    let banned = [
        "std::process",
        "cfg(target_os",
        "unsafe {",
        "unsafe fn",
        "use notify",
        "use keyring",
        "use objc2",
        "use nix",
    ];
    for p in pkgs {
        // 2. Skip the crates that own OS code, test crates (they run real git) and xtask (a build tool).
        if matches!(
            p.dir.as_str(),
            "crates/platform" | "crates/test-support" | "crates/e2e-client" | "xtask"
        ) || p.dir.starts_with("apps/gitext")
        {
            continue;
        }
        // 3. Read every .rs file under src/ and report the first banned pattern per file.
        let mut stack = vec![format!("{root}/{}/src", p.dir)];
        while let Some(dir) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            for entry in rd.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path.to_string_lossy().into_owned());
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    // 4. Comment lines do not count.
                    if let Some(pat) = banned.iter().find(|b| {
                        text.lines()
                            .any(|l| !l.trim_start().starts_with("//") && l.contains(**b))
                    }) {
                        errors.push(format!("{} uses `{pat}` outside platform", path.display()));
                    }
                }
            }
        }
    }
    errors
}

// Why: read the real workspace graph from cargo so the check cannot drift from Cargo.toml files.
fn load() -> Option<(Vec<Pkg>, String)> {
    // 1. `--no-deps` lists only workspace members but keeps their dependency names.
    let out = Command::new("cargo")
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .ok()?;
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    // Why: Windows reports `\`; the rules below are written with `/`.
    let root = json["workspace_root"].as_str()?.replace('\\', "/");
    let mut pkgs = Vec::new();
    // 2. Map each member to (name, relative dir, normal + build dependency names).
    for p in json["packages"].as_array()? {
        let manifest = p["manifest_path"].as_str()?.replace('\\', "/");
        let dir = manifest
            .strip_prefix(&format!("{root}/"))?
            .trim_end_matches("/Cargo.toml")
            .to_string();
        let deps = p["dependencies"]
            .as_array()?
            .iter()
            .filter(|d| d["kind"].is_null() || d["kind"] == "build")
            .filter_map(|d| d["name"].as_str().map(String::from))
            .collect();
        pkgs.push(Pkg {
            name: p["name"].as_str()?.to_string(),
            dir,
            deps,
        });
    }
    Some((pkgs, root))
}

pub fn run_layers() -> bool {
    // 1. Load the graph; failure to read it fails the gate.
    let Some((pkgs, root)) = load() else {
        eprintln!("layers: cannot read cargo metadata");
        return false;
    };
    // 2. Collect dependency and source-text violations.
    let mut errors = check(&pkgs);
    errors.extend(scan_os_code(&pkgs, &root));
    // 3. Print each violation; zero means PASS.
    for e in &errors {
        eprintln!("layers: {e}");
    }
    eprintln!(
        "layers: {} crates checked, {} violations",
        pkgs.len(),
        errors.len()
    );
    errors.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pkg(name: &str, dir: &str, deps: &[&str]) -> Pkg {
        Pkg {
            name: name.into(),
            dir: dir.into(),
            deps: deps.iter().map(|d| d.to_string()).collect(),
        }
    }

    #[test]
    fn model_depending_on_egui_is_rejected() {
        // Red check of P0-01: the edge gx-git-model -> egui must fail.
        let errs = check(&[pkg("gx-git-model", "libs/git-model", &["egui"])]);
        assert!(errs.iter().any(|e| e.contains("UI crate egui")), "{errs:?}");
    }

    #[test]
    fn feature_depending_on_feature_is_rejected() {
        let errs = check(&[
            pkg(
                "gx-feature-commit",
                "features/domain/commit",
                &["gx-feature-refs"],
            ),
            pkg("gx-feature-refs", "features/domain/refs", &[]),
        ]);
        assert!(errs.iter().any(|e| e.contains("depends on feature")), "{errs:?}");
    }

    #[test]
    fn library_using_kernel_is_rejected() {
        let errs = check(&[
            pkg("gx-search", "libs/search", &["gx-kernel"]),
            pkg("gx-kernel", "crates/kernel", &[]),
        ]);
        assert!(errs.iter().any(|e| e.contains("may not depend")), "{errs:?}");
    }

    #[test]
    fn allowed_edges_pass() {
        let errs = check(&[
            pkg("gx-git-parsers", "libs/git-parsers", &["gx-git-model"]),
            pkg("gx-git-model", "libs/git-model", &[]),
            pkg("gx-shell", "crates/shell", &["egui"]),
        ]);
        assert!(errs.is_empty(), "{errs:?}");
    }

    #[test]
    fn lower_level_may_not_use_higher_level() {
        let errs = check(&[
            pkg("gx-contracts", "crates/contracts", &["gx-kernel"]),
            pkg("gx-kernel", "crates/kernel", &[]),
        ]);
        assert!(errs.iter().any(|e| e.contains("higher level")), "{errs:?}");
    }
}
