//! The repositories the scenarios open, made by `git fast-import` with fixed names and dates.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fixture {
    /// The 8-commit repository of the parity pictures.
    Demo,
    /// So many commits; every 50th is a merge of a one-commit branch.
    Linear(usize),
    /// One commit with so many files, 100 in a folder.
    Wide(usize),
    /// A second commit that adds one file of about 5 MB.
    BigDiff,
}

impl Fixture {
    pub fn all() -> [Fixture; 5] {
        [
            Self::Demo,
            Self::Linear(10_000),
            Self::Linear(100_000),
            Self::Wide(10_000),
            Self::BigDiff,
        ]
    }

    pub fn name(self) -> String {
        match self {
            Self::Demo => "demo".to_owned(),
            Self::Linear(n) => format!("linear-{}k", n / 1000),
            Self::Wide(n) => format!("wide-{}k-files", n / 1000),
            Self::BigDiff => "big-diff-5mb".to_owned(),
        }
    }
}

/// `git <args>` in a folder, away from the person's own git settings.
fn git(dir: &Path, args: &[&str], input: &[u8]) -> Result<String, String> {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start git: {e}"))?;
    // Closing the pipe tells git that the input ends.
    if let Some(mut pipe) = child.stdin.take() {
        pipe.write_all(input).map_err(|e| e.to_string())?;
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    match out.status.success() {
        true => Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned()),
        false => Err(format!("git {} failed", args.join(" "))),
    }
}

/// The header of commit `n` on `branch`, up to its file changes. Marks are the commit numbers.
fn commit(n: usize, branch: &str, parents: &[usize]) -> String {
    let subject = format!("Commit {n}");
    let mut text = format!("commit refs/heads/{branch}\nmark :{n}\n");
    text += &format!(
        "committer Fixture <fixture@example.com> {} +0000\n",
        1_600_000_000 + n * 60
    );
    text += &format!("data {}\n{subject}\n", subject.len());
    // The first parent continues the branch, the second makes a merge.
    for (at, parent) in parents.iter().enumerate() {
        text += &format!("{} :{parent}\n", if at == 0 { "from" } else { "merge" });
    }
    text
}

fn file(path: &str, content: &str) -> String {
    format!("M 644 inline {path}\ndata {}\n{content}\n", content.len())
}

fn linear(count: usize) -> String {
    let mut script = String::new();
    // The newest commit of the main branch so far.
    let mut tip = 0;
    for n in 1..=count {
        let change = file(&format!("src/file{}.txt", n % 100), &format!("{n}\n"));
        let on_main: Vec<usize> = (tip > 0).then_some(tip).into_iter().collect();
        script += &match n % 50 {
            // The commit before a merge stands on its own branch.
            49 if n < count => commit(n, "side", &on_main),
            0 => commit(n, "main", &[tip, n - 1]),
            _ => commit(n, "main", &on_main),
        };
        script += &change;
        if n % 50 != 49 || n == count {
            tip = n;
        }
    }
    script
}

/// Copies the repository of the parity pictures, uncommitted files and stash included.
fn demo(path: &Path) -> Result<PathBuf, String> {
    let (repo, _remote) = gx_test_support::TempRepo::demo()?;
    // `cp -R <from>/.` fills the folder that exists already.
    let from = repo.path().join(".");
    super::sample::tool("cp", &["-R", &from.to_string_lossy(), &path.to_string_lossy()])?;
    std::fs::write(path.join(".git/fixture-complete"), "").map_err(|e| e.to_string())?;
    Ok(path.to_owned())
}

/// Makes the fixture in `root`, or finds it there, and says where it is.
pub fn build(fixture: Fixture, root: &Path) -> Result<PathBuf, String> {
    let path = root.join(fixture.name());
    // 1. The mark is written last: a fixture whose making was cut short is made again.
    let done = path.join(".git/fixture-complete");
    if done.exists() {
        return Ok(path);
    }
    let io = |e: std::io::Error| format!("{}: {e}", path.display());
    if path.exists() {
        std::fs::remove_dir_all(&path).map_err(io)?;
    }
    std::fs::create_dir_all(&path).map_err(io)?;
    // 2. Import all commits in one git process, then write the files out so that nothing is uncommitted.
    let script = match fixture {
        Fixture::Demo => return demo(&path),
        Fixture::Linear(count) => linear(count),
        Fixture::Wide(count) => (0..count).fold(commit(1, "main", &[]), |script, n| {
            script + &file(&format!("dir{:03}/file{n}.txt", n / 100), &format!("{n}\n"))
        }),
        Fixture::BigDiff => {
            let line = "a line of the large file, as long as a usual line of code is\n";
            let large = line.repeat(5_000_000 / (line.len() + 1) + 1);
            commit(1, "main", &[])
                + &file("a.txt", "1\n")
                + &commit(2, "main", &[1])
                + &file("large.txt", &large)
        }
    };
    git(&path, &["init", "-q", "-b", "main"], b"")?;
    git(&path, &["fast-import", "--quiet"], script.as_bytes())?;
    git(&path, &["checkout", "-q", "-f", "main"], b"")?;
    std::fs::write(&done, "").map_err(io)?;
    Ok(path)
}

/// What a fixture holds, for the line `cargo xtask resource fixtures` prints.
pub fn describe(path: &Path) -> Result<String, String> {
    let commits = git(path, &["rev-list", "--count", "HEAD"], b"")?;
    let files = git(path, &["ls-files"], b"")?.lines().count();
    Ok(format!("{}: {commits} commits, {files} files", path.display()))
}
