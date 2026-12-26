//! `cargo xtask resource`: memory, CPU, wake-ups, start-up time and size of a built app (`resource/PLAN.md` §5, RES-M1).
//!
//! `fixtures` makes the repositories; `--scenario a,b [--runs N] [--bin PATH] [--e2e-bin PATH] [--window SECONDS]` measures and writes
//! `target/resource/<scenario>.json`: `scenario, commit, os, machine, load, runs[]` (numbers by name) and `median`, `p50`, `p95` of each;
//! `--by-crate` adds the code of each crate to `size`; `--update-ratchet` is for a person who accepts the size measured last;
//! `--check` compares what is there with `xtask/budgets/resource.toml` and fails, naming the gate, when a limit is broken; the table is also in
//! `target/resource/report.md`.
//!
//! Columns of `top -l 2 -s 5 -stats pid,cpu,idlew,power,threads,ports,csw` (macOS 27.3): `%CPU` of one core during the window (second
//! sample); `IDLEW` wake-ups since the process started, so a window is the difference of its two samples. It counts only wake-ups of a
//! resting processor: on a busy machine it stands still for every program (seen: Finder at 16 % CPU, no growth), so a 0 proves nothing
//! there. `CSW` context switches since the start, which grow under any load. `POWER` a relative number without a unit, not used; `#TH`
//! threads, "/n" those running; `#PORTS` Mach ports, "+" and "-" mark a change.

mod driven;
mod fixtures;
mod report;
mod sample;
mod scenario;
mod size;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use scenario::Setup;

const OUT: &str = "target/resource";

pub fn run(args: &[String]) -> Result<(), String> {
    // 1. Read the arguments.
    let mut setup = Setup {
        binary: PathBuf::from("target/release/gitext"),
        e2e_binary: PathBuf::from("target/release/gitext-e2e"),
        fixtures: PathBuf::from(OUT).join("fixtures"),
        window: 300,
        by_crate: false,
    };
    let (mut names, mut runs, mut check, mut fixtures) = (Vec::new(), None, false, false);
    let mut update_ratchet = false;
    let mut in_ci = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = || rest.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "fixtures" => fixtures = true,
            "--check" => check = true,
            "--ci" => in_ci = true,
            "--by-crate" => setup.by_crate = true,
            "--update-ratchet" => update_ratchet = true,
            "--scenario" => names.extend(value()?.split(',').map(str::to_owned)),
            "--bin" => setup.binary = PathBuf::from(value()?),
            "--e2e-bin" => setup.e2e_binary = PathBuf::from(value()?),
            "--runs" => runs = Some(value()?.parse::<usize>().map_err(|e| e.to_string())?),
            "--window" => setup.window = value()?.parse::<u64>().map_err(|e| e.to_string())?.max(1),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    // 2. The app gets its path as an argument, so it must not depend on this folder.
    std::fs::create_dir_all(&setup.fixtures).map_err(|e| e.to_string())?;
    setup.fixtures = setup.fixtures.canonicalize().map_err(|e| e.to_string())?;
    // Windows' `canonicalize` answers `\\?\C:\...`, which git refuses.
    #[cfg(windows)]
    if let Some(rest) = setup
        .fixtures
        .to_str()
        .and_then(|path| path.strip_prefix(r"\\?\"))
    {
        setup.fixtures = PathBuf::from(rest);
    }
    if fixtures {
        for fixture in fixtures::Fixture::all() {
            let path = fixtures::build(fixture, &setup.fixtures)?;
            println!("{}", fixtures::describe(&path)?);
        }
    }
    for name in &names {
        measure(name, runs, &setup)?;
    }
    let budgets = Path::new("xtask/budgets/resource.toml");
    // 3. A person accepts the size that was measured last.
    if update_ratchet {
        accept_size(Path::new(OUT), budgets)?;
    }
    match check {
        true => check_budgets(Path::new(OUT), budgets, in_ci),
        false if names.is_empty() && !fixtures && !update_ratchet => {
            Err("nothing to do: fixtures, --scenario or --check".to_owned())
        }
        false => Ok(()),
    }
}

/// Runs one scenario and writes its file.
fn measure(name: &str, runs: Option<usize>, setup: &Setup) -> Result<(), String> {
    let usual = scenario::NAMES.iter().find(|(known, _)| *known == name);
    let (_, usual) = usual.ok_or_else(|| format!("unknown scenario {name}"))?;
    let runs = runs.unwrap_or(*usual).max(1);
    // 1. The runs, one after the other. The app gets a full path, so the folder is made first.
    let folder = Path::new(OUT).join("runs").join(name);
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let folder = folder.canonicalize().map_err(|e| e.to_string())?;
    let load = sample::tool("uptime", &[])?;
    let mut all = Vec::new();
    for run in 1..=runs {
        eprintln!("==> {name}: run {run}/{runs}");
        all.push(scenario::run(name, setup, &folder.join(run.to_string()))?);
    }
    // 2. Median, spread and p95 of every number.
    let mut summary = serde_json::Map::new();
    println!(
        "{name} ({runs} runs, load{})",
        load.split("load average")
            .nth(1)
            .unwrap_or_default()
            .trim_start_matches(['s', ':'])
            .trim_end()
    );
    for key in all[0].keys() {
        let values: Vec<f64> = all.iter().filter_map(|run| run.get(key).copied()).collect();
        let at = |share| report::percentile(&values, share);
        println!(
            "  {key:<44} median {:>12.3}  min {:>12.3}  max {:>12.3}",
            report::median(&values),
            at(0.0),
            at(1.0)
        );
        summary.insert(
            key.clone(),
            json!({ "median": report::median(&values), "p50": at(0.5), "p95": at(0.95), "min": at(0.0), "max": at(1.0) }),
        );
    }
    // 3. The file later steps and `--check` read.
    let text = |program: &str, args: &[&str]| sample::tool(program, args).map(|t| t.trim().to_owned());
    let (os, machine) = sample::machine()?;
    let file = json!({
        "scenario": name,
        "commit": text("git", &["rev-parse", "HEAD"])?,
        "binary": setup.binary,
        "os": os,
        "machine": machine,
        "load": load.trim(),
        "window_s": setup.window,
        "runs": all,
        "summary": summary,
    });
    let path = Path::new(OUT).join(format!("{name}.json"));
    let pretty = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    std::fs::write(&path, pretty).map_err(|e| format!("{}: {e}", path.display()))
}

/// The gates of PLAN.md §1.2 that the files in `folder` can answer.
fn gates(folder: &Path) -> Vec<(String, f64)> {
    let read = |scenario: &str, key: &str, which: &str| -> Option<f64> {
        let text = std::fs::read_to_string(folder.join(format!("{scenario}.json"))).ok()?;
        let file: Value = serde_json::from_str(&text).ok()?;
        file["summary"][key][which].as_f64()
    };
    let median = |scenario: &str, key: &str| read(scenario, key, "median");
    // The worse of the two idle states a gate names.
    let worse = |key: &str| match (median("idle-dashboard", key), median("idle-linear-10k", key)) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    };
    let minus = |a: Option<f64>, b: Option<f64>| Some(a? - b?);
    let s0 = median("idle-dashboard", "footprint_mb");
    // Bytes for each commit that scrolling loaded. (An idle window holds only the first page, whatever the length of the history.)
    let grown = minus(
        median("scroll-100k", "after_mb"),
        median("scroll-100k", "before_mb"),
    );
    let per_commit = grown
        .zip(median("scroll-100k", "rows"))
        .map(|(mb, rows)| mb * 1024.0 * 1024.0 / rows.max(1.0));
    let rows = [
        ("T1a", s0),
        ("T1b", minus(median("idle-demo", "footprint_mb"), s0)),
        ("T1c", per_commit),
        ("T1d", median("session-soak", "drift_percent")),
        ("T1e-growth", median("open-close-50", "growth_mb")),
        ("T1e-closed", median("open-close-50", "over_s0_mb")),
        ("T2a", worse("cpu_percent")),
        ("T2b", worse("wakeups_per_s")),
        ("T2d-s0", median("idle-dashboard", "threads")),
        ("T2d-s1", median("idle-linear-10k", "threads")),
        ("T3a-p50", median("start-window", "first_frame_ms")),
        ("T3a-p95", read("start-window", "first_frame_ms", "p95")),
        (
            "T3b",
            minus(
                median("start-repo", "first_rows_ms"),
                median("start-repo", "repo_opened_ms"),
            ),
        ),
        (
            "T3c",
            minus(
                median("start-wide", "status_ready_ms"),
                median("start-wide", "repo_opened_ms"),
            ),
        ),
        ("T3d", median("diff-5mb", "diff_ms")),
        ("T3f", median("scroll-100k", "frame_time_ms_p95")),
        ("T3e", median("wake-open", "open_ms")),
        ("T3g", median("start-window", "cpu_ms")),
        ("T4a", median("size", "stripped_bytes")),
        ("T4b-gzip", median("size", "gz_bytes")),
        ("T4b-xz", median("size", "xz_bytes")),
    ];
    rows.into_iter()
        .filter_map(|(id, value)| Some((id.to_owned(), value?)))
        .collect()
}

/// Stores the last measured size as the one later sizes are compared with.
fn accept_size(folder: &Path, budgets: &Path) -> Result<(), String> {
    let measured = gates(folder);
    let size = measured.iter().find(|(id, _)| id == "T4a");
    let (_, size) = size.ok_or("measure the size first: --scenario size")?;
    let text = std::fs::read_to_string(budgets).map_err(|e| e.to_string())?;
    let text = report::with_ratchet(&text, "T4a", *size)?;
    std::fs::write(budgets, text).map_err(|e| e.to_string())?;
    println!("T4a: {size} bytes accepted");
    Ok(())
}

fn check_budgets(folder: &Path, budgets: &Path, in_ci: bool) -> Result<(), String> {
    let text = std::fs::read_to_string(budgets).map_err(|e| format!("{}: {e}", budgets.display()))?;
    let budgets = report::parse_budgets(&text)?;
    let measured = gates(folder);
    // 1. Every gate with its verdict; one without a number says so.
    let mut table = String::from("| Gate | Measured | Hard | Goal | Verdict |\n|---|---|---|---|---|\n");
    for budget in &budgets {
        let value = measured
            .iter()
            .find(|(id, _)| *id == budget.id)
            .map(|(_, value)| *value);
        let verdict = match value {
            None => "NOT MEASURED",
            Some(v) if budget.hard.is_some_and(|limit| v > limit) => "FAIL",
            Some(v) if budget.goal.is_some_and(|limit| v > limit) => "PASS (goal missed)",
            Some(_) if budget.hard.is_none() && budget.ratchet.is_none() => "NO LIMIT YET",
            Some(_) => "PASS",
        };
        let shown = value.map_or("-".to_owned(), |v| format!("{v:.3}"));
        let limit = |limit: Option<f64>| limit.map_or("-".to_owned(), |l| l.to_string());
        let (hard, goal) = (limit(budget.hard), limit(budget.goal));
        println!(
            "{:<11} {shown:>14}  hard {hard:<6} goal {goal:<6} {verdict}",
            budget.id
        );
        table += &format!("| {} | {shown} | {hard} | {goal} | {verdict} |\n", budget.id);
    }
    let report = folder.join("report.md");
    std::fs::write(&report, table).map_err(|e| format!("{}: {e}", report.display()))?;
    // 2. A check that looked at nothing has not passed.
    println!("{} of {} gates measured", measured.len(), budgets.len());
    if measured.is_empty() {
        return Err("nothing was measured".to_owned());
    }
    let broken = report::broken(&budgets, &measured);
    let failing = report::failing(&budgets, &broken, in_ci);
    let text = |b: &report::Break| {
        format!(
            "{} is {:.3}, over its {} limit {}",
            b.id, b.value, b.rule, b.limit
        )
    };
    // 3. In CI a number that depends on the machine warns and does not fail the job.
    for b in broken
        .iter()
        .filter(|b| !failing.iter().any(|f| std::ptr::eq(*f, *b)))
    {
        println!("warning: {}", text(b));
    }
    if failing.is_empty() {
        return Ok(());
    }
    let names: Vec<String> = failing.into_iter().map(text).collect();
    Err(names.join("; "))
}
