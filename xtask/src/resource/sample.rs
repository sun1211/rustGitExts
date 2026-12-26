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

/// Linux: `/proc/<pid>/smaps_rollup` and `/proc/<pid>/status`. What only this process holds in memory and cannot be read back from a
/// file (private dirty pages and swap) is the nearest to macOS's footprint. The peak is the kernel's highest resident size, which also
/// counts shared and clean pages: it is not comparable with the first number.
pub fn parse_linux_memory(rollup: &str, status: &str) -> Result<Footprint, String> {
    let kb = |text: &str, name: &str| {
        text.lines()
            .find_map(|l| {
                l.strip_prefix(name)?
                    .split_whitespace()
                    .next()?
                    .parse::<u64>()
                    .ok()
            })
            .map(|kb| kb << 10)
            .ok_or_else(|| format!("/proc: no {name} in the text"))
    };
    let dirty = ["Private_Dirty:", "Swap:", "Rss:", "Pss:"]
        .iter()
        .map(|name| Ok((name.trim_end_matches(':').to_owned(), kb(rollup, name)?)))
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Footprint {
        bytes: dirty[0].1 + dirty[1].1,
        peak_bytes: kb(status, "VmHWM:")?,
        dirty,
    })
}

/// Linux: the processor time in `/proc/<pid>/stat`, in milliseconds, with the threads that ended meanwhile. The unit there is 1/100 s.
pub fn parse_linux_cpu_ms(stat: &str) -> Option<u64> {
    // The program's name is in brackets and may hold spaces; the fields are counted from behind it (state is the first).
    let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    Some((fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?) * 10)
}

/// Linux: one thread's `/proc/<pid>/task/<tid>/status`: how often it went to sleep by itself, and how often it was put aside.
pub fn parse_linux_switches(status: &str) -> Option<(u64, u64)> {
    let count = |name: &str| {
        status
            .lines()
            .find_map(|l| l.strip_prefix(name)?.trim().parse::<u64>().ok())
    };
    Some((
        count("voluntary_ctxt_switches:")?,
        count("nonvoluntary_ctxt_switches:")?,
    ))
}

fn proc_file(pid: u32, name: &str) -> Result<String, String> {
    std::fs::read_to_string(format!("/proc/{pid}/{name}")).map_err(|e| format!("/proc/{pid}/{name}: {e}"))
}

/// The switches of each thread there is now, with the thread's name.
fn linux_threads(pid: u32) -> Result<Vec<(String, u64, u64)>, String> {
    let tasks = std::fs::read_dir(format!("/proc/{pid}/task")).map_err(|e| e.to_string())?;
    // A thread that ends while the list is read has no files any more.
    Ok(tasks
        .flatten()
        .filter_map(|task| {
            let (own, aside) =
                parse_linux_switches(&std::fs::read_to_string(task.path().join("status")).ok()?)?;
            let name = std::fs::read_to_string(task.path().join("comm")).ok()?;
            Some((name.trim().to_owned(), own, aside))
        })
        .collect())
}

/// How many threads belong to Mesa's software drawing: there is none of them with a graphics card.
pub fn software_drawing_threads(pid: u32) -> Result<usize, String> {
    Ok(linux_threads(pid)?
        .iter()
        .filter(|(name, ..)| name.contains("llvmpipe"))
        .count())
}

fn linux_window(pid: u32, seconds: u64) -> Result<TopSample, String> {
    let sum = |threads: &[(String, u64, u64)]| {
        threads
            .iter()
            .fold((0, 0), |(own, aside), t| (own + t.1, aside + t.2))
    };
    // Nothing is read in between: the two looks are the only disturbance.
    let (cpu, first) = (cpu_time_ms(pid)?, sum(&linux_threads(pid)?));
    std::thread::sleep(std::time::Duration::from_secs(seconds));
    let threads = linux_threads(pid)?;
    let last = sum(&threads);
    let open = std::fs::read_dir(format!("/proc/{pid}/fd")).map_err(|e| e.to_string())?;
    Ok(TopSample {
        cpu_percent: (cpu_time_ms(pid)? - cpu) as f64 / (seconds as f64 * 10.0),
        // Each time a thread went to sleep by itself it had been woken.
        wakeups: last.0.saturating_sub(first.0),
        threads: threads.len() as u32,
        // Linux has no ports; open files are what can leak in their place.
        ports: open.count() as u32,
        switches: (last.0 + last.1).saturating_sub(first.0 + first.1),
    })
}

/// The memory by region, as text for the file beside the numbers.
pub fn memory_map(pid: u32) -> Result<String, String> {
    if cfg!(target_os = "linux") {
        return proc_file(pid, "smaps");
    }
    tool("vmmap", &["-summary", &pid.to_string()])
}

/// The system's name and version, and the machine.
pub fn machine() -> Result<(String, String), String> {
    let first = |text: String, name: &str| {
        text.lines()
            .find_map(|l| {
                Some(
                    l.strip_prefix(name)?
                        .trim_matches(['=', ':', '"', ' ', '\t'])
                        .to_owned(),
                )
            })
            .unwrap_or_default()
    };
    if cfg!(target_os = "linux") {
        let read = |path: &str| std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"));
        return Ok((
            first(read("/etc/os-release")?, "PRETTY_NAME"),
            first(read("/proc/cpuinfo")?, "model name"),
        ));
    }
    let text = |program: &str, args: &[&str]| tool(program, args).map(|t| t.trim().to_owned());
    Ok((
        text("sw_vers", &["-productVersion"])?,
        text("sysctl", &["-n", "hw.model"])?,
    ))
}

pub fn footprint(pid: u32) -> Result<Footprint, String> {
    if cfg!(target_os = "linux") {
        return parse_linux_memory(&proc_file(pid, "smaps_rollup")?, &proc_file(pid, "status")?);
    }
    parse_footprint(&tool("footprint", &["-p", &pid.to_string()])?)
}

/// CPU time used since the process started.
pub fn cpu_time_ms(pid: u32) -> Result<u64, String> {
    // Linux's `ps` counts whole seconds only.
    if cfg!(target_os = "linux") {
        let stat = proc_file(pid, "stat")?;
        return parse_linux_cpu_ms(&stat).ok_or_else(|| format!("/proc: {stat} has no processor time"));
    }
    let text = tool("ps", &["-o", "time=", "-p", &pid.to_string()])?;
    cpu_ms(&text).ok_or_else(|| format!("ps: {text} is not a time"))
}

/// Watches the process for `seconds` and samples nothing else meanwhile.
pub fn top_window(pid: u32, seconds: u64) -> Result<TopSample, String> {
    if cfg!(target_os = "linux") {
        return linux_window(pid, seconds);
    }
    let (seconds, pid_arg) = (seconds.to_string(), pid.to_string());
    let stats = "pid,cpu,idlew,power,threads,ports,csw";
    let text = tool(
        "top",
        &["-l", "2", "-s", &seconds, "-pid", &pid_arg, "-stats", stats],
    )?;
    parse_top(&text, pid)
}
