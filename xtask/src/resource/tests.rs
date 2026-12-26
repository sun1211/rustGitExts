//! RES-M1 tests. The tool outputs are copied from real runs on macOS 27.3 (2026-12-25), shortened.

use super::fixtures::{build, Fixture};
use super::report::{broken, median, parse_budgets, with_ratchet, Break};
use super::sample::{
    cpu_ms, parse_footprint, parse_linux_cpu_ms, parse_linux_memory, parse_linux_switches, parse_top,
    TopSample,
};
use super::scenario::idle_matrix;
#[cfg(target_os = "macos")]
use super::size::{by_crate, sections};

const FOOTPRINT: &str = "\
======================================================================
sleep [3516]: 64-bit    Footprint: 960 KB (16384 bytes per page)
======================================================================

  Dirty      Clean  Reclaimable    Regions    Category
    ---        ---          ---        ---    ---
 368 KB        0 B          0 B          9    Malloc Metadata
  48 KB        0 B          0 B          3    Malloc Small
 8630 B        0 B          0 B         32    __DATA
    0 B      16 KB          0 B         83    __TEXT
    ---        ---          ---        ---    ---
 960 KB      48 KB          0 B        502    TOTAL

Auxiliary data:
    phys_footprint: 960 KB
    phys_footprint_peak: 1984 KB
";

const TOP: &str = "\
Processes: 548 total, 9 running, 539 sleeping, 3377 threads 
2026/12/25 06:58:01

PID   %CPU IDLEW POWER #TH #PORTS CSW
3516  0.0  83    0.0   1   11     3876  
Processes: 551 total, 10 running, 541 sleeping, 3443 threads 
2026/12/25 06:58:06

PID   %CPU IDLEW POWER #TH #PORTS CSW
3516  1.5  102   2.5   12/1 311+   3912+ 
";

#[test]
fn reads_the_footprint_and_categories_from_footprint_output() {
    let read = parse_footprint(FOOTPRINT).unwrap();
    assert_eq!(read.bytes, 960 * 1024);
    assert_eq!(read.peak_bytes, 1984 * 1024);
    // Dirty bytes per category, the total line left out.
    let expected = [
        ("Malloc Metadata", 368 * 1024),
        ("Malloc Small", 48 * 1024),
        ("__DATA", 8630),
        ("__TEXT", 0),
    ];
    let got: Vec<(&str, u64)> = read.dirty.iter().map(|(n, b)| (n.as_str(), *b)).collect();
    assert_eq!(got, expected);
    assert!(parse_footprint("no such process").is_err());
}

#[test]
fn reads_cpu_wakeups_threads_from_a_top_window() {
    // Wake-ups are the growth between the two samples; the other columns are those of the second sample.
    let expected = TopSample {
        cpu_percent: 1.5,
        wakeups: 19,
        threads: 12,
        ports: 311,
        switches: 36,
    };
    assert_eq!(parse_top(TOP, 3516).unwrap(), expected);
    assert!(parse_top(TOP, 99).is_err());
    // `ps -o time=`: minutes, seconds, hundredths; hours when there are any.
    assert_eq!(cpu_ms("   0:01.25\n"), Some(1_250));
    assert_eq!(cpu_ms("1:02:03.50"), Some(3_723_500));
}

#[test]
fn check_names_the_metric_that_breaks_a_hard_gate() {
    let budgets = |hard: &str| parse_budgets(&format!("# MB\n[T1a]\nhard = {hard}\ngoal = 30\n")).unwrap();
    let measured = [("T1a".to_owned(), 47.0)];
    let hard = |id: &str| Break {
        id: id.to_owned(),
        rule: "hard",
        limit: 40.0,
        value: 47.0,
    };
    assert_eq!(broken(&budgets("40"), &measured), vec![hard("T1a")]);
    // Over the goal only: a warning, not a break.
    assert_eq!(broken(&budgets("50"), &measured), vec![]);
    // The ratchet breaks although the hard gate holds.
    let ratchet = parse_budgets("[T4a]\nhard = 100\nratchet = 40\n").unwrap();
    let found = broken(&ratchet, &[("T4a".to_owned(), 41.0)]);
    assert_eq!(found[0].rule, "ratchet");
    assert_eq!(median(&[5.0, 1.0, 3.0]), 3.0);
}

#[test]
fn idle_matrix_runs_each_flag_combination_exactly_once() {
    let mut runs: Vec<(bool, bool)> = idle_matrix().iter().map(|c| (c.nap_off, c.hidden)).collect();
    runs.sort();
    assert_eq!(runs, [(false, false), (false, true), (true, false), (true, true)]);
}

#[test]
fn fixtures_make_exactly_the_commit_and_file_counts_they_name() {
    let dir = std::env::temp_dir().join(format!("gx-fixtures-{}", std::process::id()));
    let git = |path: &std::path::Path, args: &[&str]| {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(path)
            .args(args)
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap()
    };
    let linear = build(Fixture::Linear(10_000), &dir).unwrap();
    assert_eq!(git(&linear, &["rev-list", "--count", "HEAD"]).trim(), "10000");
    // Real merges, and nothing to commit.
    assert_eq!(
        git(&linear, &["rev-list", "--count", "--merges", "HEAD"]).trim(),
        "200"
    );
    assert_eq!(git(&linear, &["status", "--porcelain"]), "");
    let wide = build(Fixture::Wide(10_000), &dir).unwrap();
    assert_eq!(git(&wide, &["ls-files"]).lines().count(), 10_000);
    let big = build(Fixture::BigDiff, &dir).unwrap();
    let bytes = git(&big, &["diff", "HEAD~1", "HEAD"]).len();
    assert!((5_000_000..5_500_000).contains(&bytes), "{bytes}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The kernel's documented formats (`proc(5)`), with a program name that holds a space and a bracket.
#[test]
fn reads_memory_time_and_switches_from_proc() {
    let rollup = "55d0-7ffc ---p 00000000 00:00 0   [rollup]\nRss:   90000 kB\nPss:   70000 kB\nPrivate_Clean:   9000 kB\nPrivate_Dirty:   50000 kB\nSwap:   1000 kB\nSwapPss:   7 kB\n";
    let status = "Name:\tgitext\nVmHWM:\t   95000 kB\nvoluntary_ctxt_switches:\t150\nnonvoluntary_ctxt_switches:\t545\n";
    let read = parse_linux_memory(rollup, status).unwrap();
    assert_eq!((read.bytes, read.peak_bytes), (51_000 << 10, 95_000 << 10));
    assert!(parse_linux_memory("", status).is_err());
    assert_eq!(parse_linux_switches(status), Some((150, 545)));
    // Fields 14 and 15 of the line: user and system time.
    let stat = "42 (a b) c) S 1 42 42 0 -1 4194304 100 200 3 4 123 45 6 7 20 0 9 0 555 1000 200";
    assert_eq!(parse_linux_cpu_ms(stat), Some(1680));
    assert_eq!(parse_linux_cpu_ms("nothing"), None);
}

// Why: the tools read Mach-O files.
#[cfg(target_os = "macos")]
/// A program of two crates whose code size is set by the source: each holds one block of that many bytes.
#[test]
fn sections_and_crate_attribution_from_a_fixture() {
    let dir = std::env::temp_dir().join(format!("gx-size-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rustc = |file: &str, source: &str, more: &[&str]| {
        std::fs::write(dir.join(file), source).unwrap();
        let out = std::process::Command::new("rustc")
            .current_dir(&dir)
            .args(["-O", "--edition", "2021", "-L", ".", file])
            .args(more)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    };
    let block = |bytes: u32| {
        format!("#[inline(never)] pub fn block() {{ unsafe {{ std::arch::asm!(\".space {bytes}\") }} }}")
    };
    rustc("first_part.rs", &block(400_000), &["--crate-type", "rlib"]);
    rustc("second.rs", &block(100_000), &["--crate-type", "rlib"]);
    // The program is only read, never started.
    let main = "fn main() { first_part::block(); second::block(); }";
    rustc(
        "both.rs",
        main,
        &[
            "--extern",
            "first_part=libfirst_part.rlib",
            "--extern",
            "second=libsecond.rlib",
        ],
    );
    let program = dir.join("both").to_string_lossy().into_owned();
    let tool = |name: &str, flag: &str| super::sample::tool(name, &[flag, &program]).unwrap();
    let sections = sections(&tool("size", "-m"));
    let code = sections
        .iter()
        .find(|(name, _)| name == "__TEXT.__text")
        .unwrap()
        .1;
    assert!(code > 500_000, "{code}");
    let crates = by_crate(&tool("nm", "-n"), code);
    std::fs::remove_dir_all(&dir).unwrap();
    for (name, bytes) in [("first_part", 400_000.0), ("second", 100_000.0)] {
        let found = crates.iter().find(|(n, _)| n == name).unwrap().1 as f64;
        assert!((found - bytes).abs() <= bytes * 0.1, "{name}: {found}");
    }
    // Largest first, and nothing is lost or counted twice.
    assert_eq!(crates[0].0, "first_part");
    assert_eq!(crates.iter().map(|(_, bytes)| bytes).sum::<u64>(), code);
}

#[test]
fn the_ratchet_rejects_growth_and_accepts_shrinking() {
    let budgets = parse_budgets("[T4a]\nratchet = 20000000\nslack = 100000\n").unwrap();
    let breaks = |bytes: f64| broken(&budgets, &[("T4a".to_owned(), bytes)]);
    // Smaller, the same, and up to 100 KB more.
    for bytes in [15_000_000.0, 20_000_000.0, 20_100_000.0] {
        assert_eq!(breaks(bytes), vec![], "{bytes}");
    }
    let found = breaks(20_100_001.0);
    assert_eq!((found[0].rule, found[0].limit), ("ratchet", 20_100_000.0));
    // A person accepts a new size: only that line changes, whether or not there was one.
    let text = "[T1a]\nratchet = 1\n\n[T4a] # bytes\nratchet = 2\nslack = 3\n";
    let accepted = "[T1a]\nratchet = 1\n\n[T4a] # bytes\nratchet = 9\nslack = 3\n";
    assert_eq!(with_ratchet(text, "T4a", 9.0).unwrap(), accepted);
    assert_eq!(
        with_ratchet(&text.replace("ratchet = 2\n", ""), "T4a", 9.0).unwrap(),
        accepted
    );
    assert!(with_ratchet(text, "T9", 9.0).is_err());
}

// Spec (RES-X1): CI enforces only what does not depend on the machine's speed.
#[test]
fn a_ci_scope_row_fails_the_job_and_a_local_scope_row_only_warns() {
    let text = "[size]\nscope = \"ci\"\nhard = 10\n[time]\nscope = \"local\"\nhard = 10\n[old]\nhard = 10\n";
    let budgets = super::report::parse_budgets(text).unwrap();
    let measured = ["size", "time", "old"].map(|id| (id.to_owned(), 11.0));
    let broken = super::report::broken(&budgets, &measured);
    let ids = |in_ci| {
        let failing = super::report::failing(&budgets, &broken, in_ci);
        failing.iter().map(|b| b.id.clone()).collect::<Vec<_>>()
    };
    assert_eq!(ids(true), ["size"]);
    assert_eq!(ids(false), ["size", "time", "old"]);
    // A scope nobody knows is a typing mistake.
    assert!(super::report::parse_budgets("[size]\nscope = \"cl\"\n").is_err());
}
