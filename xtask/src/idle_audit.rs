//! `cargo xtask idle-audit [--enforce]`: lists every wait shorter than a second in shipped code (RES-C1, invariant I15).
//! A program that waits in short steps while nothing happens keeps the processor awake. Each such wait needs a reason in
//! `xtask/resource-allow.toml`. Alone it warns (exit 0); `ci` runs it with `--enforce`.
//!
//! It reads source text: a wait whose length is computed (`deadline - now`) is not listed, and a constant is looked up in its own file.

use std::collections::BTreeMap;
use std::path::Path;

pub const ALLOWED: &str = "xtask/resource-allow.toml";
const CALLS: [&str; 6] = [
    "sleep",
    "recv_timeout",
    "park_timeout",
    "wait_timeout",
    "wait_timeout_while",
    "request_repaint_after",
];
/// Constructors of `Duration` and how many of their unit make a second.
const UNITS: [(&str, f64); 6] = [
    ("from_nanos", 1e9),
    ("from_micros", 1e6),
    ("from_millis", 1e3),
    ("from_secs", 1.0),
    ("from_secs_f32", 1.0),
    ("from_secs_f64", 1.0),
];

/// A short wait in the source.
#[derive(Debug, PartialEq)]
pub struct Found {
    pub line: usize,
    pub call: &'static str,
}

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The text without comments and without the test module at its end; line breaks stay, so line numbers do too.
pub fn shipped(text: &str) -> String {
    let mut out = String::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        // A test module closes a file by convention: nothing after it ships.
        let next = lines.peek().map_or("", |l| l.trim());
        if line.trim() == "#[cfg(test)]" && next.starts_with("mod ") && !next.ends_with(';') {
            break;
        }
        out += line.split("//").next().unwrap_or_default();
        out.push('\n');
    }
    out
}

/// What stands between the brackets that open at `open`.
fn arguments(text: &str, open: usize) -> &str {
    let mut depth = 0;
    for (at, c) in text[open..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return &text[open + 1..open + at];
        }
    }
    &text[open + 1..]
}

/// The shortest length in seconds written in `text`, with the file's own constants filled in.
fn seconds(text: &str, constants: &BTreeMap<String, f64>) -> Option<f64> {
    let number = |word: &str| -> Option<f64> {
        let word = word.trim();
        let plain = word.replace('_', "");
        plain.parse().ok().or_else(|| constants.get(word).copied())
    };
    let written = UNITS.iter().flat_map(|(unit, per_second)| {
        let unit = format!("{unit}(");
        let starts: Vec<usize> = text
            .match_indices(&unit)
            .map(|(at, _)| at + unit.len() - 1)
            .collect();
        starts
            .into_iter()
            .filter_map(move |open| Some(number(arguments(text, open))? / per_second))
    });
    let named = text
        .split(|c| !is_name(c))
        .filter_map(|word| constants.get(word).copied());
    written.chain(named).min_by(f64::total_cmp)
}

/// `const NAME: … = value;` of this file, durations and plain numbers alike, in seconds.
fn constants(text: &str) -> BTreeMap<String, f64> {
    let mut all = BTreeMap::new();
    for line in text.lines() {
        let Some((head, value)) = line.split_once(" = ") else {
            continue;
        };
        let Some((_, name)) = head.split_once("const ") else {
            continue;
        };
        let name = name.split(':').next().unwrap_or_default().trim();
        let value = value.trim_end_matches(';');
        // Only a number that is a time counts: a name ending in `_S` or a float; other constants never reach a wait.
        if let Some(length) = seconds(value, &all).or_else(|| value.trim().parse().ok()) {
            all.insert(name.to_owned(), length);
        }
    }
    all
}

/// Every wait shorter than a second.
pub fn scan(text: &str) -> Vec<Found> {
    let text = shipped(text);
    let constants = constants(&text);
    let mut found = Vec::new();
    for call in CALLS {
        for (at, _) in text.match_indices(&format!("{call}(")) {
            // Part of a longer name, or the definition of a function with that name.
            let before = &text[..at];
            if before.ends_with(is_name) || before.ends_with("fn ") {
                continue;
            }
            if seconds(arguments(&text, at + call.len()), &constants).is_some_and(|s| s < 1.0) {
                found.push(Found {
                    line: before.matches('\n').count() + 1,
                    call,
                });
            }
        }
    }
    found.sort_by_key(|f| f.line);
    found
}

/// How many exceptions from `rule` each file may have. An entry without a reason is an error. The short waits have no rule name (`""`).
pub fn read_allowed(text: &str, rule: &str) -> Result<BTreeMap<String, usize>, String> {
    let mut all: Vec<(String, Option<usize>, bool)> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(file) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            all.push((file.to_owned(), None, false));
            continue;
        }
        let entry = all.last_mut().ok_or_else(|| format!("{ALLOWED}: {line}"))?;
        match line.split_once(" = ") {
            Some(("count", n)) => entry.1 = n.parse().ok(),
            Some(("reason", why)) => entry.2 = why.len() > 2,
            _ => return Err(format!("{ALLOWED}: {line}")),
        }
    }
    all.into_iter()
        .filter_map(|(entry, count, reason)| {
            let (of, file) = entry.split_once(' ').unwrap_or(("", &entry));
            (of == rule).then(|| (file.to_owned(), count, reason))
        })
        .map(|(file, count, reason)| match count.filter(|_| reason) {
            Some(count) => Ok((file, count)),
            None => Err(format!("{ALLOWED}: {file} needs a count and a reason")),
        })
        .collect()
}

/// `file:line call` of each wait that no reason covers. A file with more waits than its entry explains is listed whole.
pub fn offenders(found: &[(String, Found)], allowed: &str) -> Result<Vec<String>, String> {
    let allowed = read_allowed(allowed, "")?;
    let count = |file: &str| found.iter().filter(|(f, _)| f == file).count();
    // An entry for waits that are gone would hide the next one.
    if let Some((file, n)) = allowed.iter().find(|(file, n)| count(file) < **n) {
        return Err(format!(
            "{ALLOWED}: {file} has {} short waits, not {n}",
            count(file)
        ));
    }
    Ok(found
        .iter()
        .filter(|(file, _)| count(file) > allowed.get(file).copied().unwrap_or(0))
        .map(|(file, f)| format!("{file}:{} {}", f.line, f.call))
        .collect())
}

/// The source files of the shipped crates; test crates, test folders and the e2e hooks are left out.
pub fn files(dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.flatten().map(|e| e.path()) {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if path.is_dir() {
            let skipped = [
                "tests",
                "testing",
                "target",
                "test-support",
                "e2e-client",
                "control",
                "benches",
            ];
            if !skipped.contains(&name.as_str()) {
                files(&path, out);
            }
        } else if name.ends_with(".rs") && !["tests.rs", "e2e.rs", "counters.rs"].contains(&name.as_str()) {
            // `/` on every OS: the allow list is written that way.
            out.push(path.to_string_lossy().replace('\\', "/"));
        }
    }
}

pub fn run(args: &[String]) -> bool {
    let enforce = args.iter().any(|a| a == "--enforce");
    // 1. Every shipped source file.
    let mut names = Vec::new();
    for root in ["crates", "libs", "features", "apps/gitext/src"] {
        files(Path::new(root), &mut names);
    }
    names.sort();
    let mut found = Vec::new();
    for name in &names {
        let text = std::fs::read_to_string(name).unwrap_or_default();
        found.extend(scan(&text).into_iter().map(|f| (name.clone(), f)));
    }
    // 2. What no reason covers.
    let allowed = std::fs::read_to_string(ALLOWED).unwrap_or_default();
    let offenders = match offenders(&found, &allowed) {
        Ok(offenders) => offenders,
        Err(message) => {
            eprintln!("idle-audit: {message}");
            return false;
        }
    };
    for line in &offenders {
        eprintln!("{line}");
    }
    let mode = if enforce { "enforced" } else { "warning only" };
    eprintln!(
        "idle-audit: {} files, {} short waits, {} with a reason, {} offenders ({mode})",
        names.len(),
        found.len(),
        found.len() - offenders.len(),
        offenders.len()
    );
    // A look at no file at all has checked nothing.
    !names.is_empty() && (offenders.is_empty() || !enforce)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calls(text: &str) -> Vec<(usize, &'static str)> {
        scan(text).into_iter().map(|f| (f.line, f.call)).collect()
    }

    #[test]
    fn idle_audit_finds_each_kind_of_short_wait() {
        for (line, call) in [
            ("std::thread::sleep(Duration::from_millis(20));", "sleep"),
            ("rx.recv_timeout(Duration::from_millis(999))", "recv_timeout"),
            ("thread::park_timeout(Duration::from_micros(5));", "park_timeout"),
            (
                "condvar.wait_timeout(guard, Duration::from_millis(100))",
                "wait_timeout",
            ),
            (
                "condvar.wait_timeout_while(guard, Duration::from_millis(100), |x| !*x)",
                "wait_timeout_while",
            ),
            (
                "ctx.request_repaint_after(Duration::from_secs_f64(0.5));",
                "request_repaint_after",
            ),
        ] {
            assert_eq!(
                calls(&format!("fn f() {{\n    {line}\n}}\n")),
                [(2, call)],
                "{line}"
            );
        }
    }

    #[test]
    fn idle_audit_reads_named_constants_and_calls_over_several_lines() {
        let text = "const POLL: Duration = Duration::from_millis(50);\nconst BEAT_S: f64 = 0.5;\nfn f() {\n    ctx.request_repaint_after(POLL);\n    \
                    ctx.request_repaint_after(Duration::from_secs_f64(BEAT_S));\n    pair\n        .wait_timeout(\n            guard,\n            POLL,\n        );\n}\n";
        assert_eq!(
            calls(text),
            [
                (4, "request_repaint_after"),
                (5, "request_repaint_after"),
                (7, "wait_timeout")
            ]
        );
    }

    #[test]
    fn idle_audit_leaves_long_and_computed_waits_comments_and_tests_alone() {
        let text = "const POLL: Duration = Duration::from_secs(2);\nfn f() {\n    // thread::sleep(Duration::from_millis(5));\n    \
                    thread::sleep(Duration::from_secs(1));\n    rx.recv_timeout(deadline - now);\n    thread::sleep(POLL);\n}\n\
                    #[cfg(test)]\nmod tests {\n    fn g() { thread::sleep(Duration::from_millis(5)); }\n}\n";
        assert_eq!(calls(text), []);
    }

    #[test]
    fn idle_audit_names_the_file_and_line_that_no_reason_covers() {
        let at = |line| ("crates/a/src/lib.rs".to_owned(), Found { line, call: "sleep" });
        let allowed = "# why\n[crates/a/src/lib.rs]\ncount = 1\nreason = \"shutdown wait\"\n";
        assert_eq!(offenders(&[at(7)], allowed).unwrap(), Vec::<String>::new());
        // One more wait in the same file than the list explains.
        assert_eq!(
            offenders(&[at(7), at(9)], allowed).unwrap(),
            ["crates/a/src/lib.rs:7 sleep", "crates/a/src/lib.rs:9 sleep"]
        );
        assert_eq!(offenders(&[at(7)], "").unwrap(), ["crates/a/src/lib.rs:7 sleep"]);
        // A reason is required, and an entry for waits that are gone is out of date.
        assert!(offenders(&[at(7)], "[crates/a/src/lib.rs]\ncount = 1\n").is_err());
        assert!(offenders(&[], allowed).is_err());
    }
}
