//! RES-M1 tests. The tool outputs are copied from real runs on macOS 27.3 (2026-12-25), shortened.

use super::fixtures::{build, Fixture};
use super::report::{broken, median, parse_budgets, Break};
use super::sample::{cpu_ms, parse_footprint, parse_top, TopSample};
use super::scenario::idle_matrix;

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
