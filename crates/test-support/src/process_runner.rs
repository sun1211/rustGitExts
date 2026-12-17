//! `ProcessGitRunner`: a plain `std::process` runner for tests that need REAL git (contract suites).
//! The production runner is `StdGitRunner` in `gx-platform` (process-tree kill); this one only kills the child.

use gx_contracts::{
    CancelToken, ExitStatus, GitChunk, GitOutput, GitRequest, GitRunError, GitRunner, GitRunnerInfo,
    GitStream,
};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// Runs the system `git` with argv only (never a shell).
#[derive(Default)]
pub struct ProcessGitRunner;

impl ProcessGitRunner {
    // Why: a single spawn path for run and stream; chunks arrive over a channel so cancel can be polled.
    fn spawn_and_pump(
        &self,
        req: &GitRequest,
        cancel: &CancelToken,
        sink: GitStream<'_>,
    ) -> Result<ExitStatus, GitRunError> {
        // 1. Build the command: argv only, working dir, extra env, piped output.
        let mut cmd = Command::new("git");
        cmd.args(&req.argv)
            .current_dir(&req.cwd)
            .stdin(if req.stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            });
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        for (k, v) in &req.env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().map_err(|e| GitRunError::Spawn(e.to_string()))?;
        // 2. Feed stdin on its own thread so a full pipe cannot deadlock.
        if let (Some(data), Some(mut stdin)) = (req.stdin.clone(), child.stdin.take()) {
            std::thread::spawn(move || {
                let _ = stdin.write_all(&data);
            });
        }
        // 3. One reader thread per stream sends chunks to the channel.
        let (tx, rx) = mpsc::channel::<GitChunk>();
        let mut handles = Vec::new();
        if let Some(mut out) = child.stdout.take() {
            let tx = tx.clone();
            handles.push(std::thread::spawn(move || pump(&mut out, &tx, false)));
        }
        if let Some(mut err) = child.stderr.take() {
            let tx = tx.clone();
            handles.push(std::thread::spawn(move || pump(&mut err, &tx, true)));
        }
        drop(tx);
        // 4. Deliver chunks until both readers end; poll the cancel token between chunks.
        loop {
            if cancel.is_cancelled() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(GitRunError::Cancelled);
            }
            match rx.recv_timeout(Duration::from_millis(20)) {
                Ok(chunk) => sink(chunk),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        for h in handles {
            let _ = h.join();
        }
        let status = child.wait().map_err(|e| GitRunError::Io(e.to_string()))?;
        Ok(ExitStatus {
            code: status.code().unwrap_or(-1),
        })
    }
}

// Why: copies a pipe into the channel in 64 KiB pieces until EOF.
fn pump(reader: &mut dyn Read, tx: &mpsc::Sender<GitChunk>, is_stderr: bool) {
    let mut buf = vec![0u8; 64 * 1024];
    while let Ok(n) = reader.read(&mut buf) {
        if n == 0 {
            break;
        }
        let bytes = buf[..n].to_vec();
        let chunk = if is_stderr {
            GitChunk::Stderr(bytes)
        } else {
            GitChunk::Stdout(bytes)
        };
        if tx.send(chunk).is_err() {
            break;
        }
    }
}

impl GitRunner for ProcessGitRunner {
    fn run(&self, req: &GitRequest, cancel: &CancelToken) -> Result<GitOutput, GitRunError> {
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        let status = self.spawn_and_pump(req, cancel, &mut |chunk| match chunk {
            GitChunk::Stdout(b) => stdout.extend(b),
            GitChunk::Stderr(b) => stderr.extend(b),
        })?;
        Ok(GitOutput {
            stdout,
            stderr,
            status,
        })
    }

    fn stream(
        &self,
        req: &GitRequest,
        cancel: &CancelToken,
        sink: GitStream<'_>,
    ) -> Result<ExitStatus, GitRunError> {
        self.spawn_and_pump(req, cancel, sink)
    }

    fn info(&self) -> GitRunnerInfo {
        let version = Command::new("git")
            .arg("--version")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
        GitRunnerInfo {
            git_version: version.unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn req(args: &[&str]) -> GitRequest {
        GitRequest {
            argv: args.iter().map(Into::into).collect(),
            cwd: PathBuf::from("."),
            ..Default::default()
        }
    }

    #[test]
    fn collects_stdout_and_exit_code_of_real_git() {
        let out = ProcessGitRunner
            .run(&req(&["--version"]), &CancelToken::new())
            .unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).starts_with("git version"));
        assert_eq!(out.status.code, 0);
    }

    // Edge: a git failure is an exit code, not an error; a missing cwd is a spawn error; cancel kills.
    #[test]
    fn failure_is_exit_code_and_bad_cwd_is_spawn_error() {
        let out = ProcessGitRunner
            .run(&req(&["no-such-subcommand"]), &CancelToken::new())
            .unwrap();
        assert_eq!(out.status.code, 1);
        let bad = GitRequest {
            cwd: PathBuf::from("/definitely/not/here"),
            ..req(&["status"])
        };
        assert!(matches!(
            ProcessGitRunner.run(&bad, &CancelToken::new()),
            Err(GitRunError::Spawn(_))
        ));
        let c = CancelToken::new();
        c.cancel();
        assert_eq!(
            ProcessGitRunner.run(&req(&["--version"]), &c),
            Err(GitRunError::Cancelled)
        );
    }

    #[test]
    fn stdin_reaches_git() {
        let r = GitRequest {
            stdin: Some(b"hello\n".to_vec().into()),
            ..req(&["hash-object", "--stdin"])
        };
        let out = ProcessGitRunner.run(&r, &CancelToken::new()).unwrap();
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            "ce013625030ba8dba906f756967f9e9ca394464a"
        );
    }
}
