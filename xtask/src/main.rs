//! `cargo xtask <task>`: project tasks (ARCHITECTURE Appendix A `xtask/`).
//! Tasks: `ci` (fmt, clippy, layers, tests, release check) and `layers` (dependency rules §5).

mod layers;

use std::process::{exit, Command};

// Why: one place that runs a command, echoes it and reports its exit status.
fn run(label: &str, program: &str, args: &[&str]) -> bool {
    // 1. Echo the step so CI logs show which check failed.
    eprintln!("==> {label}: {program} {}", args.join(" "));
    // 2. Run it with inherited output; a spawn failure counts as a failed step.
    match Command::new(program).args(args).status() {
        Ok(status) => status.success(),
        Err(err) => {
            eprintln!("cannot start {program}: {err}");
            false
        }
    }
}

// Why: the e2e control channel must not exist in release builds (ARCHITECTURE §17.3).
fn release_has_no_control() -> bool {
    // 1. Ask cargo for the dependency tree of the shipped binary with default features.
    let out = Command::new("cargo")
        .args(["tree", "-p", "gitext", "-e", "normal,build", "--prefix", "none"])
        .output();
    // 2. Fail when cargo fails or when `gx-control` is reachable.
    match out {
        Ok(o) if o.status.success() => {
            let tree = String::from_utf8_lossy(&o.stdout);
            let found = tree.lines().any(|l| l.starts_with("gx-control "));
            if found {
                eprintln!("release dependency tree contains gx-control");
            }
            !found
        }
        _ => false,
    }
}

// Why: `ci` runs every gate in order and stops at the first failure.
fn ci() -> bool {
    run("fmt", "cargo", &["fmt", "--all", "--", "--check"])
        && run(
            "clippy",
            "cargo",
            &["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
        )
        && layers::run_layers()
        && run("tests", "cargo", &["test", "--workspace", "--no-fail-fast"])
        && release_has_no_control()
}

fn main() {
    // 1. First argument selects the task.
    let task = std::env::args().nth(1).unwrap_or_default();
    // 2. Dispatch; an unknown task prints usage and fails.
    let ok = match task.as_str() {
        "ci" => ci(),
        "layers" => layers::run_layers(),
        _ => {
            eprintln!("usage: cargo xtask <ci|layers>");
            false
        }
    };
    exit(if ok { 0 } else { 1 });
}
