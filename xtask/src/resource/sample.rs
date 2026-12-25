//! Reads the operating system's own tools (argv, never a shell) and turns their text into numbers.

use std::process::Command;

/// `footprint -p <pid>`: what the system charges the process for, and the dirty bytes of each category.
#[derive(Debug, Clone, PartialEq)]
pub struct Footprint {
    pub bytes: u64,
    pub peak_bytes: u64,
    pub dirty: Vec<(String, u64)>,
}

/// One window of `top -l 2`.
#[derive(Debug, Clone, PartialEq)]
pub struct TopSample {
    pub cpu_percent: f64,
    /// Growth of `IDLEW` between the two samples: the column counts since the process started.
    pub wakeups: u64,
    pub threads: u32,
    pub ports: u32,
    /// Growth of `CSW`, the context switches. Every wake-up needs one, so it is an upper limit that also holds on a busy machine.
    pub switches: u64,
}

/// "368 KB" → bytes. The tool's units are powers of 1024.
fn bytes(number: &str, unit: &str) -> Option<u64> {
    let scale: u64 = match unit {
        "B" => 1,
        "KB" => 1 << 10,
        "MB" => 1 << 20,
        "GB" => 1 << 30,
        _ => return None,
    };
    Some((number.parse::<f64>().ok()? * scale as f64) as u64)
}

pub fn parse_footprint(text: &str) -> Result<Footprint, String> {
    // 1. The two totals at the end of the output.
    let total = |name: &str| {
        let line = text.lines().find_map(|l| l.trim().strip_prefix(name))?;
        let mut words = line.split_whitespace();
        bytes(words.next()?, words.next()?)
    };
    let missing = |what: &str| format!("footprint: no {what} in the output");
    let now = total("phys_footprint:").ok_or_else(|| missing("phys_footprint"))?;
    let peak = total("phys_footprint_peak:").ok_or_else(|| missing("phys_footprint_peak"))?;
    // 2. Category lines: dirty, clean and reclaimable (number and unit each), the region count, the name.
    let dirty = text.lines().filter_map(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let size = bytes(words.first()?, words.get(1)?)?;
        words.get(6)?.parse::<u64>().ok()?;
        let name = words.get(7..)?.join(" ");
        (!name.is_empty() && name != "TOTAL").then_some((name, size))
    });
    Ok(Footprint {
        bytes: now,
        peak_bytes: peak,
        dirty: dirty.collect(),
    })
}

pub fn parse_top(text: &str, pid: u32) -> Result<TopSample, String> {
    // 1. The lines of this process; the first of the two samples only gives the start of the wake-up counter.
    let pid = pid.to_string();
    let rows: Vec<Vec<&str>> = text
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>())
        .filter(|w| w.len() == 7 && w[0] == pid)
        .collect();
    let [first, last] = rows.as_slice() else {
        return Err(format!(
            "top: {} samples of process {pid} instead of 2",
            rows.len()
        ));
    };
    // 2. Counts carry marks: "12/1" is all threads / running ones, "+" and "-" say that the number changed.
    let count = |word: &str| -> Result<u64, String> {
        let digits: String = word.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().map_err(|_| format!("top: {word} is not a count"))
    };
    Ok(TopSample {
        cpu_percent: last[1]
            .parse()
            .map_err(|_| format!("top: {} is not a percentage", last[1]))?,
        wakeups: count(last[2])?.saturating_sub(count(first[2])?),
        threads: count(last[4])? as u32,
        ports: count(last[5])? as u32,
        switches: count(last[6])?.saturating_sub(count(first[6])?),
    })
}

/// `ps -o time=` ("M:SS.cc" or "H:MM:SS.cc") in milliseconds.
pub fn cpu_ms(text: &str) -> Option<u64> {
    let seconds = text
        .trim()
        .split(':')
        .try_fold(0.0, |sum, part| Some(sum * 60.0 + part.parse::<f64>().ok()?))?;
    Some((seconds * 1000.0).round() as u64)
}

/// Runs a tool and gives its standard output; a failure carries what the tool said.
pub fn tool(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| format!("cannot start {program}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "{program} {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn footprint(pid: u32) -> Result<Footprint, String> {
    parse_footprint(&tool("footprint", &["-p", &pid.to_string()])?)
}

/// CPU time used since the process started.
pub fn cpu_time_ms(pid: u32) -> Result<u64, String> {
    let text = tool("ps", &["-o", "time=", "-p", &pid.to_string()])?;
    cpu_ms(&text).ok_or_else(|| format!("ps: {text} is not a time"))
}

/// Watches the process for `seconds` and samples nothing else meanwhile.
pub fn top_window(pid: u32, seconds: u64) -> Result<TopSample, String> {
    let (seconds, pid_arg) = (seconds.to_string(), pid.to_string());
    let stats = "pid,cpu,idlew,power,threads,ports,csw";
    let text = tool(
        "top",
        &["-l", "2", "-s", &seconds, "-pid", &pid_arg, "-stats", stats],
    )?;
    parse_top(&text, pid)
}
