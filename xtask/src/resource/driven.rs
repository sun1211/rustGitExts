//! The scenarios that work with the app: they drive the release-profile e2e build over its control channel (`--e2e-bin`).
//! Repositories that a scenario changes are its own copies.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gx_e2e_client::{launch_app, App, LaunchOptions};
use gx_test_support::TempRepo;
use serde_json::{json, Value};

use super::fixtures::{build, Fixture};
use super::sample;
use super::scenario::{Numbers, Setup};

const MB: f64 = 1024.0 * 1024.0;

/// The driven app and the file of its marks.
struct Driven {
    app: App,
    marks: PathBuf,
}

/// Starts the e2e build with a settings folder in `dir`, on the Dashboard or on a repository.
fn start(
    setup: &Setup,
    dir: &Path,
    repo: Option<&Path>,
    env: Vec<(String, String)>,
) -> Result<Driven, String> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let marks = dir.join("perf.txt");
    let mut env = env;
    env.push(("GITEXT_PERF_LOG".to_owned(), marks.to_string_lossy().into_owned()));
    let app = launch_app(&LaunchOptions {
        binary: setup.e2e_binary.clone(),
        env,
        args: repo
            .map(|p| p.to_string_lossy().into_owned())
            .into_iter()
            .collect(),
        data_dir: Some(dir.to_owned()),
    })?;
    Ok(Driven { app, marks })
}

impl Driven {
    fn footprint_mb(&self) -> Result<f64, String> {
        Ok(sample::footprint(self.app.pid())?.bytes as f64 / MB)
    }

    fn metric(&mut self, name: &str) -> Result<f64, String> {
        let all = self.app.call("app.metrics", json!({}))?;
        all[name]
            .as_f64()
            .ok_or_else(|| format!("app.metrics has no {name}"))
    }

    /// Opens a repository and waits until its rows are there and nothing runs any more.
    fn open(&mut self, path: &Path) -> Result<(), String> {
        self.app
            .engine_execute("workspace.open", json!({ "path": path.to_string_lossy() }))?;
        self.app.wait_for_id("row-commit")?;
        self.app.wait_settled()
    }

    /// Runs a command on the current repository.
    fn on_repo(&mut self, id: &str, params: Value) -> Result<(), String> {
        let session = self.app.call("state.inspect", json!({}))?["current"].clone();
        self.app.call(
            "engine.execute",
            json!({ "id": id, "params": params, "repo": session }),
        )?;
        self.app.wait_settled()
    }

    fn close(&mut self) -> Result<(), String> {
        self.on_repo("workspace.close", Value::Null)
    }

    /// The time of the first mark with this name after `since`, waiting for it.
    fn mark_after(&self, name: &str, since: f64) -> Result<f64, String> {
        let limit = Instant::now() + Duration::from_secs(20);
        loop {
            let text = std::fs::read_to_string(&self.marks).unwrap_or_default();
            let times = text
                .lines()
                .filter_map(|line| line.strip_prefix(name)?.trim().parse::<f64>().ok());
            if let Some(at) = times.into_iter().find(|at| *at > since) {
                return Ok(at);
            }
            if Instant::now() > limit {
                return Err(format!("no {name} came"));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Waits until the Diff tab lists this file and nothing runs any more.
    fn file_listed(&mut self, name: &str) -> Result<(), String> {
        self.app.wait_for(name, |nodes| {
            nodes
                .iter()
                .any(|n| n.id == "diff-file-row" && n.label.as_deref() == Some(name))
        })?;
        self.app.wait_settled()
    }

    /// Shows the diff of the commit `subject`: its first file.
    fn diff(&mut self, subject: &str) -> Result<(), String> {
        self.app.click_id_with_label("row-commit", subject)?;
        // Until this commit's list has come, the rows are those of the commit before.
        self.app.wait_settled()?;
        self.app.wait_for_id("diff-file-row")?;
        self.app.click_id("diff-file-row")
    }

    /// Scrolls until the oldest commit of a `linear` fixture shows.
    fn scroll_to_the_end(&mut self) -> Result<(), String> {
        // A page holds 1,000 rows of 32 points and the next one is read when the end comes near.
        for _ in 0..400 {
            self.app.scroll_id("grid-rows", 200_000.0)?;
            if self
                .app
                .labels_of_all("row-commit")?
                .iter()
                .any(|l| l == "Commit 1")
            {
                return Ok(());
            }
        }
        Err("the oldest commit never showed".to_owned())
    }
}

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
        * 1000.0
}

fn rest(seconds: u64) {
    std::thread::sleep(Duration::from_secs(seconds));
}

/// T1e: the footprint on the Dashboard, then after opening and closing the same repository 1, 10 and 50 times.
fn open_close(setup: &Setup, dir: &Path) -> Result<Numbers, String> {
    let path = build(Fixture::Linear(10_000), &setup.fixtures)?;
    let mut d = start(setup, dir, None, Vec::new())?;
    rest(30);
    let mut numbers = Numbers::from([("s0_mb".to_owned(), d.footprint_mb()?)]);
    for cycle in 1..=50 {
        d.open(&path)?;
        d.close()?;
        if [1, 10, 50].contains(&cycle) {
            numbers.insert(format!("after_{cycle}_mb"), d.footprint_mb()?);
        }
    }
    // The promise is about memory that comes back: the last reading is taken after a minute.
    rest(60);
    numbers.insert("settled_mb".to_owned(), d.footprint_mb()?);
    for name in [
        "sessions_open",
        "watchers_running",
        "grid_rows_loaded",
        "textures_allocated",
    ] {
        numbers.insert(name.to_owned(), d.metric(name)?);
    }
    numbers.insert("over_s0_mb".to_owned(), numbers["settled_mb"] - numbers["s0_mb"]);
    numbers.insert(
        "growth_mb".to_owned(),
        numbers["after_50_mb"] - numbers["after_1_mb"],
    );
    Ok(numbers)
}

/// T3f: from the top of 100,000 commits to the oldest one.
fn scroll(setup: &Setup, dir: &Path) -> Result<Numbers, String> {
    let path = build(Fixture::Linear(100_000), &setup.fixtures)?;
    let mut d = start(setup, dir, Some(&path), Vec::new())?;
    d.app.wait_for_id("row-commit")?;
    let before = d.footprint_mb()?;
    let (cpu, began) = (sample::cpu_time_ms(d.app.pid())?, Instant::now());
    d.scroll_to_the_end()?;
    Ok(Numbers::from([
        ("seconds".to_owned(), began.elapsed().as_secs_f64()),
        (
            "cpu_ms".to_owned(),
            (sample::cpu_time_ms(d.app.pid())? - cpu) as f64,
        ),
        ("frame_time_ms_p95".to_owned(), d.metric("frame_time_ms_p95")?),
        ("rows".to_owned(), d.metric("grid_rows_loaded")?),
        ("before_mb".to_owned(), before),
        ("after_mb".to_owned(), d.footprint_mb()?),
    ]))
}

/// T3d: from the click on the 5 MB file to its diff on screen; then what the diff leaves behind when another commit is picked.
fn diff_5mb(setup: &Setup, dir: &Path) -> Result<Numbers, String> {
    let path = build(Fixture::BigDiff, &setup.fixtures)?;
    let mut d = start(setup, dir, Some(&path), Vec::new())?;
    // 1. The tab opens on the small commit: nothing has read the big file yet.
    d.app.wait_for_id("row-commit")?;
    d.app.click_id_with_label("row-commit", "Commit 1")?;
    d.app.click_id("tab-diff")?;
    d.file_listed("a.txt")?;
    let before = d.footprint_mb()?;
    // 2. The big one is listed first: a click on the list of the commit before would open the wrong file.
    d.app.click_id_with_label("row-commit", "Commit 2")?;
    d.file_listed("large.txt")?;
    // The clock starts with the click itself: the client's own click first polls until the window is settled, about 95 of 225 ms on
    // Linux, which is no part of the diff. The row is known to be there.
    let clicked = now_ms();
    d.app.call(
        "ui.clickId",
        json!({ "id": "diff-file-row", "label": "large.txt" }),
    )?;
    let shown = d.mark_after("diff_ready", clicked)?;
    // 3. The mark tells that the answer is there; the memory counts once its lines are drawn.
    d.app.wait_for_id("diff-line-0-0")?;
    let open = d.footprint_mb()?;
    let peak = sample::footprint(d.app.pid())?.peak_bytes as f64 / MB;
    d.diff("Commit 1")?;
    rest(10);
    Ok(Numbers::from([
        ("diff_ms".to_owned(), shown - clicked),
        ("frame_time_ms_p95".to_owned(), d.metric("frame_time_ms_p95")?),
        ("before_mb".to_owned(), before),
        ("open_mb".to_owned(), open),
        ("peak_mb".to_owned(), peak),
        ("closed_mb".to_owned(), d.footprint_mb()?),
    ]))
}

/// 1,000 files of a 10,000-file folder change at once: how long and how much work until the window knows.
fn burst(setup: &Setup, dir: &Path) -> Result<Numbers, String> {
    // 1. A copy of its own, because the files change.
    let from = build(Fixture::Wide(10_000), &setup.fixtures)?;
    let copy = dir.with_extension("repository");
    let _ = std::fs::remove_dir_all(&copy);
    sample::tool("cp", &["-R", &from.to_string_lossy(), &copy.to_string_lossy()])?;
    let mut d = start(setup, dir, Some(&copy), Vec::new())?;
    d.app.wait_for_id("row-commit")?;
    d.app.wait_settled()?;
    rest(5);
    let git = d.metric("git_processes_started")?;
    let (cpu, began) = (sample::cpu_time_ms(d.app.pid())?, Instant::now());
    // 2. The storm.
    for n in 0..1_000 {
        let file = copy.join(format!("dir{:03}/file{n}.txt", n / 100));
        std::fs::write(&file, "changed\n").map_err(|e| format!("{}: {e}", file.display()))?;
    }
    // 3. The row of uncommitted changes names the number of files.
    d.app.wait_for("1,000 changed files", |nodes| {
        nodes
            .iter()
            .filter_map(|n| n.label.as_deref())
            .any(|l| l.contains("1000") || l.contains("1,000"))
    })?;
    let seen = began.elapsed();
    d.app.wait_settled()?;
    Ok(Numbers::from([
        ("seen_ms".to_owned(), seen.as_secs_f64() * 1000.0),
        (
            "cpu_ms".to_owned(),
            (sample::cpu_time_ms(d.app.pid())? - cpu) as f64,
        ),
        (
            "git_processes".to_owned(),
            d.metric("git_processes_started")? - git,
        ),
        ("frame_time_ms_p95".to_owned(), d.metric("frame_time_ms_p95")?),
    ]))
}

/// T1d (S2 against S1): a working session, then the same state as before it.
fn soak(setup: &Setup, dir: &Path) -> Result<Numbers, String> {
    let fixture = |f| build(f, &setup.fixtures);
    let (home, large) = (
        fixture(Fixture::Linear(10_000))?,
        fixture(Fixture::Linear(100_000))?,
    );
    let big = fixture(Fixture::BigDiff)?;
    let (demo, _remote) = TempRepo::demo()?;
    // 1. S1: one repository open and at rest.
    let mut d = start(setup, dir, Some(&home), demo.env())?;
    d.app.wait_for_id("row-commit")?;
    rest(30);
    let s1 = d.footprint_mb()?;
    // 2. Ten repositories opened and closed.
    for path in [&large, &big, &demo.path().to_owned(), &large, &big]
        .into_iter()
        .cycle()
        .take(10)
    {
        d.open(path)?;
        d.close()?;
    }
    // 3. The large history to its end.
    d.open(&large)?;
    d.scroll_to_the_end()?;
    // The window plays a wheel turn out over some frames: what is left of it would scroll the next repository.
    rest(3);
    d.close()?;
    // 4. 200 commits picked with the arrow key, then 30 diffs, the last one of 5 MB.
    d.open(&home)?;
    d.app.click_id_with_label("row-commit", "Commit 10000")?;
    for _ in 0..200 {
        d.app.key("ArrowDown", false, false, false)?;
    }
    d.app.scroll_id("grid-rows", -400_000.0)?;
    d.diff_tab()?;
    // Commit 9999 is on the side branch; the rows from 9998 on follow each other.
    for n in 0..29 {
        d.diff(&format!("Commit {}", 9_998 - n))?;
        d.app.scroll_id("grid-rows", 32.0)?;
    }
    d.open(&big)?;
    d.diff_tab()?;
    d.diff("Commit 2")?;
    d.close()?;
    // 5. Stage, unstage, stash and fetch.
    d.open(demo.path())?;
    d.on_repo("commit.stageFiles", json!({ "paths": ["notes.txt"] }))?;
    d.on_repo("commit.unstageFiles", json!({ "paths": ["notes.txt"] }))?;
    d.on_repo("stash.save", json!({ "untracked": true, "message": "soak" }))?;
    d.on_repo("remote.fetch", json!({ "all": true }))?;
    d.close()?;
    // 6. Back to S1, at rest.
    d.open(&home)?;
    let busy = d.footprint_mb()?;
    rest(90);
    let s2 = d.footprint_mb()?;
    let mut numbers = Numbers::from([
        ("s1_mb".to_owned(), s1),
        ("busy_mb".to_owned(), busy),
        ("s2_mb".to_owned(), s2),
        ("drift_percent".to_owned(), (s2 / s1 - 1.0) * 100.0),
    ]);
    for name in [
        "sessions_open",
        "watchers_running",
        "git_processes_running",
        "textures_allocated",
    ] {
        numbers.insert(name.to_owned(), d.metric(name)?);
    }
    Ok(numbers)
}

impl Driven {
    fn diff_tab(&mut self) -> Result<(), String> {
        self.app.wait_for_id("row-commit")?;
        self.app.click_id("row-commit")?;
        self.app.click_id("tab-diff")
    }
}

/// One run of a driven scenario; `None` when the name is not one of them.
pub fn run(name: &str, setup: &Setup, dir: &Path) -> Option<Result<Numbers, String>> {
    Some(match name {
        "open-close-50" => open_close(setup, dir),
        "session-soak" => soak(setup, dir),
        "git-burst" => burst(setup, dir),
        "scroll-100k" => scroll(setup, dir),
        "diff-5mb" => diff_5mb(setup, dir),
        _ => return None,
    })
}
