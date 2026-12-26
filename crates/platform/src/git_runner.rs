//! `StdGitRunner` (ARCHITECTURE 7.4): spawns `git` through `std::process`, never with a shell (convention 11.3), streams
//! stdout/stderr bytes, and on cancel kills the whole process tree (a process group on Unix).
//!
//! Ported: `$SRC` `packages/node/src/node-git-runner.ts`. Unlike the Node runner, which killed only the immediate
//! child, a cancel here also ends grandchildren (a credential helper, an alias shell, `ssh`).

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use gx_contracts::{
    CancelToken, ExitStatus, GitChunk, GitOutput, GitRequest, GitRunError, GitRunner, GitRunnerInfo,
    GitStream,
};

/// Where a folder list is joined in `PATH`.
#[cfg(windows)]
const PATH_DELIMITER: &str = ";";
#[cfg(not(windows))]
const PATH_DELIMITER: &str = ":";

/// How often a waiting run looks at its cancel token.
const CANCEL_POLL: Duration = Duration::from_millis(20);
/// How long git gets to clean up after the polite stop (SIGTERM) before the group is killed outright.
#[cfg(unix)]
const STOP_GRACE: Duration = Duration::from_secs(2);

/// Runs one real git binary.
#[derive(Debug, Clone)]
pub struct StdGitRunner {
    git_path: PathBuf,
    git_version: String,
    path_prepend: Vec<String>,
}

impl StdGitRunner {
    /// `git_path` is the executable from discovery, `git_version` its `--version` text, `path_prepend` the folders put in
    /// front of the child's `PATH` (see `DiscoveredGit::path_prepend`).
    pub fn new(
        git_path: impl Into<PathBuf>,
        git_version: impl Into<String>,
        path_prepend: Vec<String>,
    ) -> Self {
        Self {
            git_path: git_path.into(),
            git_version: git_version.into(),
            path_prepend,
        }
    }

    /// The environment the child gets: the inherited one, the request's, and the variables git must always see.
    fn child_env(&self, request: &GitRequest) -> Vec<(OsString, OsString)> {
        // 1. Inherited variables, then the request's on top (a later entry with the same name wins)
        let mut env: Vec<(OsString, OsString)> = std::env::vars_os().collect();
        for (key, value) in &request.env {
            set_env(&mut env, key, value.clone());
        }
        // 2. LC_ALL=C / LANGUAGE= (convention 11.2): reads are never localized, so parsers can rely on fixed output.
        //    GIT_TERMINAL_PROMPT=0: never block on a terminal prompt nobody can answer.
        set_env(&mut env, OsStr::new("LC_ALL"), OsString::from("C"));
        set_env(&mut env, OsStr::new("LANGUAGE"), OsString::new());
        set_env(&mut env, OsStr::new("GIT_TERMINAL_PROMPT"), OsString::from("0"));
        // 3. No terminal exists to run an editor in: `true` accepts git's default message for merge, revert and
        //    cherry-pick instead of hanging on `vi`; a caller that really wants an editor passes its own GIT_EDITOR
        let editor = request
            .env
            .iter()
            .rev()
            .find(|(key, _)| key == "GIT_EDITOR")
            .map(|(_, value)| value.clone())
            .unwrap_or_else(|| OsString::from("true"));
        set_env(&mut env, OsStr::new("GIT_EDITOR"), editor);
        // 4. Only when git was resolved past a launcher that adds these folders itself: otherwise untouched
        if !self.path_prepend.is_empty() {
            prepend_path(&mut env, &self.path_prepend);
        }
        env
    }

    /// One spawn path for `run` and `stream`: chunks arrive over a channel so the cancel token can be polled.
    fn spawn_and_pump(
        &self,
        request: &GitRequest,
        cancel: &CancelToken,
        sink: GitStream<'_>,
    ) -> Result<ExitStatus, GitRunError> {
        // 1. Already cancelled: do not even start
        if cancel.is_cancelled() {
            return Err(GitRunError::Cancelled);
        }
        // 2. argv only, working directory, our own environment, piped output
        let mut command = Command::new(&self.git_path);
        command
            .args(&request.argv)
            .current_dir(&request.cwd)
            .env_clear()
            .envs(self.child_env(request));
        command
            .stdin(if request.stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // 3. Its own process group, so a cancel can end git AND everything it started
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        crate::process::hide_console(&mut command);
        let mut child = command
            .spawn()
            .map_err(|error| GitRunError::Spawn(error.to_string()))?;
        // 3a. Windows has no process groups to signal: a job holds git and everything it starts
        #[cfg(windows)]
        let job = crate::native::windows_job::Job::of(&child);
        // 4. Feed stdin on its own thread so a full pipe cannot deadlock
        if let (Some(data), Some(mut stdin)) = (request.stdin.clone(), child.stdin.take()) {
            std::thread::spawn(move || {
                // The child may exit without reading everything (a broken pipe is fine)
                let _ = stdin.write_all(&data);
            });
        }
        // 5. One reader thread per stream sends chunks to the channel
        //    A full channel makes the reader wait, then git itself: output nobody takes does not pile up here.
        let (sender, receiver) = mpsc::sync_channel::<GitChunk>(CHUNKS_AHEAD);
        let mut readers = Vec::new();
        if let Some(mut stdout) = child.stdout.take() {
            let sender = sender.clone();
            readers.push(std::thread::spawn(move || pump(&mut stdout, &sender, false)));
        }
        if let Some(mut stderr) = child.stderr.take() {
            let sender = sender.clone();
            readers.push(std::thread::spawn(move || pump(&mut stderr, &sender, true)));
        }
        drop(sender);
        // 6. Deliver chunks until both readers end; look at the cancel token between chunks
        loop {
            if cancel.is_cancelled() {
                #[cfg(windows)]
                if let Some(job) = &job {
                    job.terminate();
                }
                kill_tree(&mut child);
                // The readers end by themselves once the killed processes close their pipes
                return Err(GitRunError::Cancelled);
            }
            match receiver.recv_timeout(CANCEL_POLL) {
                Ok(chunk) => sink(chunk),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        for reader in readers {
            // A reader only ends at end-of-file, so this does not wait on a live process
            let _ = reader.join();
        }
        // 7. A signal-killed process has no exit code: -1, like `$SRC`
        let status = child.wait().map_err(|error| GitRunError::Io(error.to_string()))?;
        Ok(ExitStatus {
            code: status.code().unwrap_or(-1),
        })
    }
}

/// Sets `key` in `env`, replacing an entry with the same name.
fn set_env(env: &mut Vec<(OsString, OsString)>, key: &OsStr, value: OsString) {
    match env.iter_mut().find(|(existing, _)| existing == key) {
        Some(entry) => entry.1 = value,
        None => env.push((key.to_owned(), value)),
    }
}

/// `env` with `folders` in front of its PATH. The variable is found case-insensitively: on Windows the inherited name is
/// usually `Path`, and adding a second `PATH` key would leave git with whichever the OS picks.
fn prepend_path(env: &mut Vec<(OsString, OsString)>, folders: &[String]) {
    // 1. The existing PATH variable, whatever its spelling, or a new `PATH`
    let position = env
        .iter()
        .position(|(key, _)| key.to_string_lossy().eq_ignore_ascii_case("PATH"));
    let (key, current) = match position {
        Some(index) => env[index].clone(),
        None => (OsString::from("PATH"), OsString::new()),
    };
    // 2. `<folders>:<current>`; an empty current PATH adds no trailing delimiter
    let mut parts: Vec<String> = folders.to_vec();
    if !current.is_empty() {
        parts.push(current.to_string_lossy().into_owned());
    }
    set_env(env, &key, OsString::from(parts.join(PATH_DELIMITER)));
}

/// How many pieces of output may wait for the sink.
const CHUNKS_AHEAD: usize = 2;

/// Copies a pipe into the channel in 64 KiB pieces until end-of-file.
fn pump(reader: &mut dyn Read, sender: &mpsc::SyncSender<GitChunk>, is_stderr: bool) {
    let mut buffer = vec![0_u8; 64 * 1024];
    while let Ok(count) = reader.read(&mut buffer) {
        if count == 0 {
            break;
        }
        let bytes = buffer[..count].to_vec();
        let chunk = if is_stderr {
            GitChunk::Stderr(bytes)
        } else {
            GitChunk::Stdout(bytes)
        };
        // The receiver is gone when the run was cancelled
        if sender.send(chunk).is_err() {
            break;
        }
    }
}

/// Ends `child` and every process in its group, then reaps `child`.
fn kill_tree(child: &mut Child) {
    #[cfg(unix)]
    {
        use nix::sys::signal::{killpg, Signal};
        use nix::unistd::Pid;
        // The child leads its own group (`process_group(0)`), so its pid is the group id
        if let Ok(pid) = i32::try_from(child.id()) {
            let group = Pid::from_raw(pid);
            // 1. Politely first, as the original's `child.kill()` (SIGTERM) does: git then removes the folder a half-made clone
            //    started and the `.lock` files it holds; a SIGKILL would leave both behind.
            let _ = killpg(group, Signal::SIGTERM);
            // 2. Give the leader a moment to finish that cleanup and exit.
            let deadline = std::time::Instant::now() + STOP_GRACE;
            while std::time::Instant::now() < deadline && matches!(child.try_wait(), Ok(None)) {
                std::thread::sleep(Duration::from_millis(10));
            }
            // 3. Then the group is ended outright: whatever ignored the polite stop, and anything the leader left running.
            let _ = killpg(group, Signal::SIGKILL);
        }
    }
    // Windows: the caller ended the job already; this covers a job that could not be made, and reaps the child
    let _ = child.kill();
    let _ = child.wait();
}

impl GitRunner for StdGitRunner {
    fn run(&self, request: &GitRequest, cancel: &CancelToken) -> Result<GitOutput, GitRunError> {
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        let status = self.spawn_and_pump(request, cancel, &mut |chunk| match chunk {
            GitChunk::Stdout(bytes) => stdout.extend(bytes),
            GitChunk::Stderr(bytes) => stderr.extend(bytes),
        })?;
        Ok(GitOutput {
            stdout,
            stderr,
            status,
        })
    }

    fn stream(
        &self,
        request: &GitRequest,
        cancel: &CancelToken,
        sink: GitStream<'_>,
    ) -> Result<ExitStatus, GitRunError> {
        self.spawn_and_pump(request, cancel, sink)
    }

    fn info(&self) -> GitRunnerInfo {
        GitRunnerInfo {
            git_version: self.git_version.clone(),
        }
    }
}

/// Process environment as a map (for discovery callers that want `GITEXT_DIRECT_GIT`).
pub fn process_env() -> HashMap<String, String> {
    std::env::vars().collect()
}
