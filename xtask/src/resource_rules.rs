//! `cargo xtask resource-rules`: four rules that keep the resource work from coming undone (RES-X2). They read source text, like
//! `idle-audit`, and take their exceptions from the same list: `[<rule> <file>]` with a count and a reason.

use std::path::Path;

use crate::idle_audit::{files, read_allowed, shipped, ALLOWED};

/// What a rule found: the line, and the text that broke it.
type Found = (usize, String);

/// The lines of the shipped text that contain `call`.
fn lines_with(text: &str, call: &str) -> Vec<Found> {
    let lines = shipped(text);
    let lines = lines.lines().enumerate();
    lines
        .filter(|(_, line)| line.contains(call))
        .map(|(at, line)| (at + 1, line.trim().to_owned()))
        .collect()
}

/// An immediate repaint needs a reason: one in every frame would never let the window rest.
fn no_bare_repaint(text: &str) -> Vec<Found> {
    lines_with(text, "request_repaint()")
}

/// A thread without a name cannot be told from the others in a list of threads.
fn no_unnamed_thread(text: &str) -> Vec<Found> {
    lines_with(text, "thread::spawn(")
}

/// A cache in a feature needs a limit with a name (`MAX_…` or `…_LIMIT`) in its own file.
fn bounded_caches(text: &str) -> Vec<Found> {
    let shipped = shipped(text);
    let named = |line: &str| {
        let name = line.split_once("const ").map_or("", |(_, rest)| rest);
        let name = name.split(':').next().unwrap_or_default();
        name.starts_with("MAX_") || name.ends_with("_LIMIT")
    };
    if shipped.lines().any(named) {
        return Vec::new();
    }
    // A field: `name: type,` with a list or a table in its type.
    let is_cache = |line: &str| {
        let Some((name, kind)) = line.trim().split_once(": ") else {
            return false;
        };
        let grows = ["Map<", "Vec<", "Set<", "VecDeque<"]
            .iter()
            .any(|t| kind.contains(t));
        name.contains("cache")
            && !name.contains(['(', ' '])
            && kind.ends_with(',')
            && !kind.contains('&')
            && grows
    };
    let lines = shipped.lines().enumerate();
    lines
        .filter(|(_, line)| is_cache(line.trim().trim_start_matches("pub ")))
        .map(|(at, line)| (at + 1, line.trim().to_owned()))
        .collect()
}

/// `egui_extras` may not read files, load from the network or bring its own picture decoders.
fn no_egui_extras_io(manifest: &str) -> Vec<Found> {
    let lines = manifest.lines().enumerate();
    lines
        .filter(|(_, line)| line.starts_with("egui_extras"))
        .filter(|(_, line)| {
            let extra = ["\"file\"", "\"http\"", "\"image\"", "\"all_loaders\""];
            extra.iter().any(|f| line.contains(f)) || !line.contains("default-features = false")
        })
        .map(|(at, line)| (at + 1, line.to_owned()))
        .collect()
}

/// `file:line text` of what no reason covers; an entry of the list that explains more than there is, is an error.
fn offenders(rule: &str, found: &[(String, Vec<Found>)], allowed: &str) -> Result<Vec<String>, String> {
    let allowed = read_allowed(allowed, rule)?;
    let count = |file: &str| {
        found
            .iter()
            .find(|(f, _)| f == file)
            .map_or(0, |(_, all)| all.len())
    };
    if let Some((file, n)) = allowed.iter().find(|(file, n)| count(file) < **n) {
        return Err(format!(
            "{ALLOWED}: [{rule} {file}] explains {n}, there are {}",
            count(file)
        ));
    }
    let left = found
        .iter()
        .filter(|(file, all)| all.len() > allowed.get(file).copied().unwrap_or(0));
    Ok(left
        .flat_map(|(file, all)| {
            all.iter()
                .map(move |(line, text)| format!("{file}:{line} {text}"))
        })
        .collect())
}

fn manifests(dir: &Path, out: &mut Vec<String>) {
    for path in std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
    {
        if path.is_dir() && !path.ends_with("target") {
            manifests(&path, out);
        } else if path.ends_with("Cargo.toml") {
            // `/` on every OS: the allow list is written that way.
            out.push(path.to_string_lossy().replace('\\', "/"));
        }
    }
}

pub fn run() -> bool {
    // 1. The files each rule looks at.
    let (mut sources, mut tomls) = (Vec::new(), Vec::new());
    for root in ["crates", "libs", "features", "apps/gitext"] {
        files(Path::new(root), &mut sources);
        manifests(Path::new(root), &mut tomls);
    }
    let features: Vec<String> = sources
        .iter()
        .filter(|f| f.starts_with("features/"))
        .cloned()
        .collect();
    type Rule<'a> = (&'a str, fn(&str) -> Vec<Found>, &'a [String]);
    let rules: [Rule<'_>; 4] = [
        ("no-bare-repaint", no_bare_repaint, &sources),
        ("no-unnamed-thread", no_unnamed_thread, &sources),
        ("bounded-caches", bounded_caches, &features),
        ("no-egui-extras-io", no_egui_extras_io, &tomls),
    ];
    let allowed = std::fs::read_to_string(ALLOWED).unwrap_or_default();
    // 2. Each rule with how much it looked at: a look at nothing has checked nothing.
    let mut ok = true;
    for (rule, check, names) in rules {
        let read = |name: &String| {
            (
                name.clone(),
                check(&std::fs::read_to_string(name).unwrap_or_default()),
            )
        };
        let found: Vec<(String, Vec<Found>)> = names.iter().map(read).collect();
        let all: usize = found.iter().map(|(_, all)| all.len()).sum();
        match offenders(rule, &found, &allowed) {
            Ok(left) => {
                left.iter().for_each(|line| eprintln!("{line}"));
                eprintln!(
                    "{rule}: {} files, {all} found, {} offenders",
                    names.len(),
                    left.len()
                );
                ok &= left.is_empty() && !names.is_empty();
            }
            Err(message) => {
                eprintln!("{rule}: {message}");
                ok = false;
            }
        }
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: [usize; 0] = [];

    fn at(found: Vec<Found>) -> Vec<usize> {
        found.into_iter().map(|(line, _)| line).collect()
    }

    #[test]
    fn a_bare_repaint_is_found_and_a_delayed_one_is_not() {
        assert_eq!(
            at(no_bare_repaint("fn f() {\n    ctx.request_repaint();\n}\n")),
            [2]
        );
        let fine = "// ctx.request_repaint();\nctx.request_repaint_after(d);\n#[cfg(test)]\nmod tests {\n    ctx.request_repaint();\n}\n";
        assert_eq!(at(no_bare_repaint(fine)), NONE);
    }

    #[test]
    fn a_thread_without_a_name_is_found_and_a_named_one_is_not() {
        assert_eq!(at(no_unnamed_thread("std::thread::spawn(move || run());\n")), [1]);
        let named = "std::thread::Builder::new().name(\"log\".to_owned()).spawn(run)\n";
        assert_eq!(at(no_unnamed_thread(named)), NONE);
    }

    #[test]
    fn a_cache_without_a_named_limit_is_found() {
        let cache = "struct S {\n    pub commit_cache: HashMap<String, Commit>,\n}\n";
        assert_eq!(at(bounded_caches(cache)), [2]);
        assert_eq!(
            at(bounded_caches(&format!("const MAX_COMMITS: usize = 5;\n{cache}"))),
            NONE
        );
        assert_eq!(
            at(bounded_caches(&format!(
                "pub const COMMIT_LIMIT: usize = 5;\n{cache}"
            ))),
            NONE
        );
        // Not a list, and not a field.
        assert_eq!(
            at(bounded_caches(
                "struct S {\n    cache_key: u64,\n}\nfn f(cache: &mut Vec<u8>,\n"
            )),
            NONE
        );
    }

    #[test]
    fn egui_extras_with_file_or_network_loaders_is_found() {
        let line = |features| {
            format!("[dependencies]\negui_extras = {{ version = \"0.31\", default-features = false, features = [{features}] }}\n")
        };
        assert_eq!(at(no_egui_extras_io(&line("\"svg\""))), NONE);
        for extra in ["\"svg\", \"http\"", "\"file\"", "\"image\"", "\"all_loaders\""] {
            assert_eq!(at(no_egui_extras_io(&line(extra))), [2], "{extra}");
        }
        assert_eq!(at(no_egui_extras_io("egui_extras = \"0.31\"\n")), [1]);
    }

    #[test]
    fn a_reason_covers_its_own_rule_and_count_only() {
        let found = |n: usize| {
            [(
                "a.rs".to_owned(),
                (1..=n).map(|at| (at, "x".to_owned())).collect::<Vec<_>>(),
            )]
        };
        let list = "[a.rs]\ncount = 5\nreason = \"a wait\"\n[no-bare-repaint a.rs]\ncount = 1\nreason = \"after a click\"\n";
        assert_eq!(offenders("no-bare-repaint", &found(1), list), Ok(vec![]));
        assert_eq!(
            offenders("no-bare-repaint", &found(2), list).map(|o| o.len()),
            Ok(2)
        );
        assert_eq!(
            offenders("no-unnamed-thread", &found(1), list).map(|o| o.len()),
            Ok(1)
        );
        assert!(offenders("no-bare-repaint", &found(0), list).is_err());
    }
}
