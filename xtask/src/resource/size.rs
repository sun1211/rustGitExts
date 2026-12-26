//! The size of the program: file, sections, compressed, and code by crate (RES-Z1).

use std::collections::BTreeMap;
use std::path::Path;

use super::sample;
use super::scenario::{Numbers, Setup};

/// How many crates `--by-crate` prints; the file beside the run has them all.
const SHOWN: usize = 25;

/// The sections of `size -m`: `__TEXT.__text` and its bytes.
pub fn sections(text: &str) -> Vec<(String, u64)> {
    let mut segment = "";
    let mut all = Vec::new();
    for line in text.lines() {
        // `Segment __TEXT: 19529728`, then `<tab>Section __text: 13089528` for each of its sections.
        if let Some(rest) = line.strip_prefix("Segment ") {
            segment = rest.split(':').next().unwrap_or_default();
        } else if let Some((name, bytes)) = line
            .trim_start()
            .strip_prefix("Section ")
            .and_then(|r| r.split_once(": "))
        {
            // "(zerofill)" may follow: such a section takes no room in the file.
            if let Ok(bytes) = bytes.trim().parse() {
                all.push((format!("{segment}.{name}"), bytes));
            }
        }
    }
    all
}

/// The crate that defines a symbol. Rust's v0 names spell a crate `Cs<base 62>_<length><name>`, and the first one is where the function's
/// path starts; a generic function counts for the crate that wrote it, not for the one that uses it.
fn crate_of(symbol: &str) -> Option<&str> {
    let path = symbol.strip_prefix("__R")?;
    path.match_indices("Cs").find_map(|(at, _)| {
        let (hash, rest) = path[at + 2..].split_once('_')?;
        let digits = rest.find(|c: char| !c.is_ascii_digit())?;
        let length: usize = rest[..digits].parse().ok()?;
        // A name that starts with a digit or `_` has one more `_` before it.
        let name = rest[digits..].strip_prefix('_').unwrap_or(&rest[digits..]);
        hash.chars().all(|c| c.is_ascii_alphanumeric()).then_some(())?;
        name.get(..length)
    })
}

/// Bytes of code of each crate, largest first, from `nm -n`: a function ends where the next one starts, the last one where the code ends.
pub fn by_crate(symbols: &str, code_bytes: u64) -> Vec<(String, u64)> {
    // 1. `<address> <t or T> <name>`: the code symbols in the order of their addresses. The image header has one too, before the code.
    let code: Vec<(u64, &str)> = symbols
        .lines()
        .filter_map(|line| {
            let mut words = line.splitn(3, ' ');
            let address = u64::from_str_radix(words.next()?, 16).ok()?;
            matches!(words.next()?, "t" | "T").then_some((address, words.next()?))
        })
        .filter(|(_, name)| *name != "__mh_execute_header")
        .collect();
    let Some((start, _)) = code.first() else {
        return Vec::new();
    };
    let end = start + code_bytes;
    // 2. What lies between two symbols belongs to the first.
    let mut sizes: BTreeMap<&str, u64> = BTreeMap::new();
    for (at, (address, name)) in code.iter().enumerate() {
        let next = code.get(at + 1).map_or(end, |(next, _)| *next);
        *sizes.entry(crate_of(name).unwrap_or("(not Rust)")).or_default() += next.saturating_sub(*address);
    }
    let mut all: Vec<(String, u64)> = sizes.into_iter().map(|(n, b)| (n.to_owned(), b)).collect();
    all.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
    all
}

/// Size of the program, stripped and compressed, with its sections; with `--by-crate` also the code of each crate.
pub fn run(setup: &Setup, dir: &Path) -> Result<Numbers, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let from = setup.binary.to_string_lossy().into_owned();
    let to = dir.join("stripped").to_string_lossy().into_owned();
    let bytes = |path: &str| {
        std::fs::metadata(path)
            .map(|m| m.len() as f64)
            .map_err(|e| format!("{path}: {e}"))
    };
    // 1. The file as built and without its symbols.
    let mut numbers = Numbers::from([("binary_bytes".to_owned(), bytes(&from)?)]);
    sample::tool("strip", &["-o", &to, &from])?;
    numbers.insert("stripped_bytes".to_owned(), bytes(&to)?);
    // 2. Compressed. `-k` keeps the stripped file for the second tool.
    for (tool, level, end) in [("gzip", "-9", "gz"), ("xz", "-9e", "xz")] {
        match sample::tool(tool, &["-k", "-f", level, &to]) {
            Ok(_) => {
                numbers.insert(format!("{end}_bytes"), bytes(&format!("{to}.{end}"))?);
            }
            // A Mac has no `xz` of its own.
            Err(e) if e.starts_with("cannot start") => println!("  {tool}: not measured ({e})"),
            Err(e) => return Err(e),
        }
    }
    // 3. The sections. The two steps below read macOS's program format.
    if !cfg!(target_os = "macos") {
        return Ok(numbers);
    }
    let sections = sections(&sample::tool("size", &["-m", &to])?);
    let code = sections
        .iter()
        .find(|(name, _)| name == "__TEXT.__text")
        .map_or(0, |s| s.1);
    numbers.extend(sections.into_iter().map(|(name, bytes)| (name, bytes as f64)));
    // 4. The crates, from the symbols of the file as built.
    if setup.by_crate {
        let crates = by_crate(&sample::tool("nm", &["-n", &from])?, code);
        // Without symbols everything would count as one block.
        if crates.len() < 2 {
            return Err(format!(
                "{from} has no symbols: --by-crate needs a build that is not stripped"
            ));
        }
        let lines: Vec<String> = crates.iter().map(|(name, b)| format!("{b:>10} {name}")).collect();
        std::fs::write(dir.join("crates.txt"), lines.join("\n") + "\n").map_err(|e| e.to_string())?;
        println!("  code by crate: {} crates, {code} bytes", crates.len());
        for line in lines.iter().take(SHOWN) {
            println!("  {line}");
        }
    }
    Ok(numbers)
}
