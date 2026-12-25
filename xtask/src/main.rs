//! `cargo xtask <task>`: project tasks (ARCHITECTURE Appendix A `xtask/`).
//! Tasks: `ci` (fmt, clippy, layers, tests, release check), `layers` (dependency rules §5), `idle-audit`, `resource-rules`, `e2e`, `parity` and `resource`.

mod idle_audit;
mod layers;
mod parity;
mod parity_image;
mod resource;
mod resource_rules;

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
        && run(
            "clippy-e2e",
            "cargo",
            &[
                "clippy",
                "-p",
                "gitext",
                "--features",
                "e2e",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
        )
        && layers::run_layers()
        && idle_audit::run(&["--enforce".to_owned()])
        && resource_rules::run()
        && run("tests", "cargo", &["test", "--workspace", "--no-fail-fast"])
        && release_has_no_control()
}

// Why: `cargo xtask e2e --suite NAME [--repeat N]` builds the e2e binary and runs one suite on a display.
fn e2e(args: &[String]) -> bool {
    // 1. Parse the two flags; the suite name maps to its test target.
    let mut suite = String::from("harness");
    let mut repeat = 1usize;
    let mut release = false;
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        match flag.as_str() {
            "--suite" => suite = it.next().cloned().unwrap_or_default(),
            // The optimised program: what the timing and memory suites run on.
            "--release" => release = true,
            "--repeat" => repeat = it.next().and_then(|v| v.parse().ok()).unwrap_or(1),
            other => {
                eprintln!("unknown e2e flag {other}");
                return false;
            }
        }
    }
    let target = format!("e2e_{suite}");
    // 2. Without a display (CI, containers) the suite runs under xvfb-run.
    let has_display = std::env::var_os("DISPLAY").is_some() || cfg!(not(target_os = "linux"));
    let mut passed = 0;
    for run_no in 1..=repeat {
        eprintln!("==> e2e {suite}: run {run_no}/{repeat}");
        let mut test = vec![
            "cargo",
            "test",
            "-p",
            "gitext",
            "--features",
            "e2e",
            "--test",
            target.as_str(),
            "--",
            "--test-threads=1",
        ];
        if release {
            // After `cargo test`, before the `--` of the test program.
            test.insert(2, "--release");
        }
        let ok = if has_display {
            run("e2e", test[0], &test[1..])
        } else {
            run("e2e", "xvfb-run", &[&["-a"][..], &test[..]].concat())
        };
        if ok {
            passed += 1;
        }
    }
    // 3. The result line is what the report quotes.
    eprintln!("e2e {suite}: {passed}/{repeat} runs passed");
    passed == repeat
}

fn main() {
    // 1. First argument selects the task.
    let task = std::env::args().nth(1).unwrap_or_default();
    // 2. Dispatch; an unknown task prints usage and fails.
    let ok = match task.as_str() {
        "ci" => ci(),
        "layers" => layers::run_layers(),
        "resource-rules" => resource_rules::run(),
        "idle-audit" => idle_audit::run(&std::env::args().skip(2).collect::<Vec<_>>()),
        "e2e" => e2e(&std::env::args().skip(2).collect::<Vec<_>>()),
        "parity" => match parity::run(&std::env::args().skip(2).collect::<Vec<_>>()) {
            Ok(()) => true,
            Err(message) => {
                eprintln!("parity: {message}");
                false
            }
        },
        "resource" => match resource::run(&std::env::args().skip(2).collect::<Vec<_>>()) {
            Ok(()) => true,
            Err(message) => {
                eprintln!("resource: {message}");
                false
            }
        },
        _ => {
            eprintln!("usage: cargo xtask <ci|layers|idle-audit|resource-rules|e2e|parity|resource>");
            false
        }
    };
    exit(if ok { 0 } else { 1 });
}
