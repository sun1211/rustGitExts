//! The states the app is measured in (PLAN.md §1.1). Every scenario here starts the program as a person would and watches it from outside;
//! only processes started here are touched, by their id.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::fixtures::{build, Fixture};
use super::sample;

/// The numbers of one run, by name.
pub type Numbers = BTreeMap<String, f64>;

const MB: f64 = 1024.0 * 1024.0;

/// One combination of the idle matrix.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IdleCase {
    /// `-NSAppSleepDisabled YES`: the system may not slow the app down, the worst case.
    pub nap_off: bool,
    pub hidden: bool,
}

pub fn idle_matrix() -> Vec<IdleCase> {
    let mut cases = Vec::new();
    for nap_off in [false, true] {
        for hidden in [false, true] {
            cases.push(IdleCase { nap_off, hidden });
        }
    }
    cases
}

/// What a run needs to know.
pub struct Setup {
    pub binary: PathBuf,
    /// The release-profile build with the control channel, for the scenarios of `driven.rs`.
    pub e2e_binary: PathBuf,
    pub fixtures: PathBuf,
    /// Length of the CPU and wake-up window, in seconds.
    pub window: u64,
}

/// A started app with a settings folder of its own. It is stopped when this is dropped.
struct Running {
    child: Child,
    dir: PathBuf,
    started: Instant,
    /// The same moment as the marks count it: milliseconds of system time.
    started_ms: f64,
}

impl Running {
    fn start(setup: &Setup, dir: &Path, args: &[String]) -> Result<Self, String> {
        // 1. A fresh settings folder; the person's own settings, git settings and keychain are never read.
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let started = Instant::now();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let child = Self::command(setup, dir, args)
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", setup.binary.display()))?;
        Ok(Self {
            child,
            dir: dir.to_owned(),
            started,
            started_ms: now.as_secs_f64() * 1000.0,
        })
    }

    fn command(setup: &Setup, dir: &Path, args: &[String]) -> Command {
        let mut command = Command::new(&setup.binary);
        command
            .args(args)
            .env("GITEXT_CONFIG_DIR", dir.join("config"))
            .env("GITEXT_PERF_LOG", dir.join("perf.txt"))
            .env("GITEXT_SECURE_STORE", "memory")
            .env("HOME", dir)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .stdout(Stdio::null());
        command
    }

    fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Sleeps until so many seconds after the start; an app that ended meanwhile is an error.
    fn until(&mut self, seconds: u64) -> Result<(), String> {
        std::thread::sleep(Duration::from_secs(seconds).saturating_sub(self.started.elapsed()));
        match self.child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => Err(format!("the app ended by itself: {status}")),
            None => Ok(()),
        }
    }

    /// Milliseconds from the start to each mark of `apps/gitext/src/perf.rs`, in the order they were written.
    fn marks(&self) -> Vec<(String, f64)> {
        let text = std::fs::read_to_string(self.dir.join("perf.txt")).unwrap_or_default();
        text.lines()
            .filter_map(|line| line.split_once(' '))
            .filter_map(|(name, at)| {
                Some((name.to_owned(), at.trim().parse::<f64>().ok()? - self.started_ms))
            })
            .collect()
    }

    /// Waits for a mark and gives its time.
    fn wait_mark(&mut self, name: &str) -> Result<f64, String> {
        let deadline = Instant::now() + Duration::from_secs(30);
        while Instant::now() < deadline {
            if let Some((_, at)) = self.marks().into_iter().find(|(mark, _)| mark == name) {
                return Ok(at);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Err(format!("the mark {name} was not written in 30 s"))
    }
}

impl Drop for Running {
    // Why: a run that fails must not leave its app open on the person's screen.
    fn drop(&mut self) {
        // 1. Ask it to end (SIGTERM), as the system does; after 5 s end it.
        let _ = sample::tool("kill", &[&self.pid().to_string()]);
        for _ in 0..50 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Hides the app the way ⌘H does. The other programs are left as they are.
fn hide(pid: u32) -> Result<(), String> {
    let script =
        format!("tell application \"System Events\" to set visible of (first process whose unix id is {pid}) to false");
    sample::tool("osascript", &["-e", &script]).map(|_| ())
}

/// The state of `PLAN.md` S0, S1 or S3: the footprint while it settles, then one window without any sampling inside it.
fn idle(setup: &Setup, dir: &Path, fixture: Option<Fixture>, case: IdleCase) -> Result<Numbers, String> {
    // 1. Start on the Dashboard or on a repository.
    let mut args: Vec<String> = Vec::new();
    if let Some(fixture) = fixture {
        args.push(build(fixture, &setup.fixtures)?.to_string_lossy().into_owned());
    }
    if case.nap_off {
        args.extend(["-NSAppSleepDisabled".to_owned(), "YES".to_owned()]);
    }
    let mut app = Running::start(setup, dir, &args)?;
    let mut numbers = Numbers::new();
    if case.hidden {
        app.until(4)?;
        hide(app.pid())?;
    }
    // 2. The gate reads the highest sample from 30 s on: the memory allocator needs that long to settle.
    let mut settled: f64 = 0.0;
    for at in [5, 15, 30, 60, 90] {
        app.until(at)?;
        let mb = sample::footprint(app.pid())?.bytes as f64 / MB;
        numbers.insert(format!("footprint_mb_{at}s"), mb);
        if at >= 30 {
            settled = settled.max(mb);
        }
    }
    numbers.insert("footprint_mb".to_owned(), settled);
    // 3. The categories, kept as a file beside the numbers.
    app.until(100)?;
    let map = sample::tool("vmmap", &["-summary", &app.pid().to_string()])?;
    std::fs::write(dir.join("vmmap.txt"), map).map_err(|e| e.to_string())?;
    // 4. The quiet window.
    let before = sample::cpu_time_ms(app.pid())?;
    let top = sample::top_window(app.pid(), setup.window)?;
    let used = sample::cpu_time_ms(app.pid())?.saturating_sub(before);
    numbers.insert(
        "cpu_percent".to_owned(),
        used as f64 / (setup.window as f64 * 10.0),
    );
    numbers.insert(
        "wakeups_per_s".to_owned(),
        top.wakeups as f64 / setup.window as f64,
    );
    numbers.insert(
        "switches_per_s".to_owned(),
        top.switches as f64 / setup.window as f64,
    );
    numbers.insert("threads".to_owned(), f64::from(top.threads));
    numbers.insert("ports".to_owned(), f64::from(top.ports));
    Ok(numbers)
}

/// Start until a mark. `fixture`: open this repository.
fn start(setup: &Setup, dir: &Path, fixture: Option<Fixture>, last: &str) -> Result<Numbers, String> {
    let mut args = Vec::new();
    if let Some(fixture) = fixture {
        args.push(build(fixture, &setup.fixtures)?.to_string_lossy().into_owned());
    }
    let mut app = Running::start(setup, dir, &args)?;
    app.wait_mark(last)?;
    let mut numbers: Numbers = app
        .marks()
        .into_iter()
        .map(|(name, at)| (format!("{name}_ms"), at))
        .collect();
    numbers.insert("cpu_ms".to_owned(), sample::cpu_time_ms(app.pid())? as f64);
    Ok(numbers)
}

/// A second launch with a path while the app runs: how long until the running app shows that repository.
fn wake_open(setup: &Setup, dir: &Path) -> Result<Numbers, String> {
    let path = build(Fixture::Demo, &setup.fixtures)?
        .to_string_lossy()
        .into_owned();
    let mut app = Running::start(setup, dir, &[])?;
    app.wait_mark("first_frame")?;
    app.until(3)?;
    // The second launch hands its path over and ends.
    let status = Running::command(setup, dir, &[path])
        .env_remove("GITEXT_PERF_LOG")
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("the second launch ended with {status}"));
    }
    let opened = app.wait_mark("repo_opened")?;
    let received = app.wait_mark("launch_received")?;
    Ok(Numbers::from([("open_ms".to_owned(), opened - received)]))
}

/// Size of the program, stripped and compressed.
fn size(setup: &Setup, dir: &Path) -> Result<Numbers, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let (from, to) = (
        setup.binary.to_string_lossy(),
        dir.join("stripped").to_string_lossy().into_owned(),
    );
    let bytes = |path: &str| {
        std::fs::metadata(path)
            .map(|m| m.len() as f64)
            .map_err(|e| e.to_string())
    };
    let mut numbers = Numbers::from([("binary_bytes".to_owned(), bytes(&from)?)]);
    sample::tool("strip", &["-o", &to, &from])?;
    numbers.insert("stripped_bytes".to_owned(), bytes(&to)?);
    for (tool, level, end) in [("gzip", "-9", "gz"), ("xz", "-9e", "xz")] {
        // `-k` keeps the stripped file for the second tool.
        sample::tool(tool, &["-k", "-f", level, &to])?;
        numbers.insert(format!("{end}_bytes"), bytes(&format!("{to}.{end}"))?);
    }
    Ok(numbers)
}

/// The names `--scenario` takes, and how many runs each needs when `--runs` is not given.
pub const NAMES: [(&str, usize); 17] = [
    ("size", 1),
    ("start-window", 10),
    ("start-repo", 10),
    ("wake-open", 10),
    ("idle-dashboard", 3),
    ("idle-demo", 3),
    ("idle-linear-10k", 3),
    ("idle-linear-100k", 3),
    ("idle-wide-10k-files", 3),
    ("idle-hidden", 3),
    ("idle-matrix", 3),
    ("start-wide", 10),
    ("open-close-50", 3),
    ("session-soak", 3),
    ("git-burst", 3),
    ("scroll-100k", 3),
    ("diff-5mb", 10),
];

/// One run of a scenario. Its files stay in `dir`.
pub fn run(name: &str, setup: &Setup, dir: &Path) -> Result<Numbers, String> {
    let shown = IdleCase {
        nap_off: false,
        hidden: false,
    };
    let s1 = Fixture::Linear(10_000);
    match name {
        "size" => size(setup, dir),
        "start-window" => start(setup, dir, None, "first_frame"),
        "start-repo" => start(setup, dir, Some(Fixture::Linear(100_000)), "first_rows"),
        "start-wide" => start(setup, dir, Some(Fixture::Wide(10_000)), "status_ready"),
        "wake-open" => wake_open(setup, dir),
        "idle-dashboard" => idle(setup, dir, None, shown),
        "idle-demo" => idle(setup, dir, Some(Fixture::Demo), shown),
        "idle-linear-10k" => idle(setup, dir, Some(s1), shown),
        "idle-linear-100k" => idle(setup, dir, Some(Fixture::Linear(100_000)), shown),
        "idle-wide-10k-files" => idle(setup, dir, Some(Fixture::Wide(10_000)), shown),
        "idle-hidden" => idle(
            setup,
            dir,
            Some(s1),
            IdleCase {
                hidden: true,
                ..shown
            },
        ),
        "idle-matrix" => {
            // The four combinations one after the other, each number under the name of its combination.
            let mut all = Numbers::new();
            for case in idle_matrix() {
                let label = format!("nap_off={} hidden={}", case.nap_off, case.hidden);
                for (key, value) in idle(setup, &dir.join(&label), Some(s1), case)? {
                    all.insert(format!("{label} {key}"), value);
                }
            }
            Ok(all)
        }
        other => {
            super::driven::run(other, setup, dir).unwrap_or_else(|| Err(format!("unknown scenario {other}")))
        }
    }
}
