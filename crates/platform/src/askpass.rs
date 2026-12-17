//! The askpass bridge: answers `GIT_ASKPASS` / `SSH_ASKPASS` prompts raised by a running git (or ssh) process by relaying
//! them to the app and writing the answer back.
//!
//! Ported: `$SRC` `packages/node/src/askpass-bridge.ts`. Differences (ARCHITECTURE section 7.4, decision G4): there is
//! no helper script; git runs the `gitext` executable itself as `GIT_ASKPASS`, which finds the session in its
//! environment (`GITEXT_ASKPASS_PORT`, `GITEXT_ASKPASS_TOKEN`) and calls [`run_askpass_client`]. Every session has a
//! random token, and a connection that does not present it is refused without ever asking the user.
//!
//! Wire format (loopback TCP, one prompt per connection, text lines so a shell test helper can speak it):
//! client sends `<token>\n<prompt>\n`; the server answers `<answer>\n`, or closes without data when the user
//! cancelled (the client then exits non-zero and git reports an ordinary authentication failure instead of hanging).

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

/// Environment variable holding the loopback port of the session.
pub const ENV_PORT: &str = "GITEXT_ASKPASS_PORT";
/// Environment variable holding the session token.
pub const ENV_TOKEN: &str = "GITEXT_ASKPASS_TOKEN";

/// How long a client may take to send its two lines before the server drops it (a stuck local process must not pin a thread).
const READ_TIMEOUT: Duration = Duration::from_secs(5);

/// Longest prompt or token line accepted; git prompts are one short line.
const MAX_LINE: u64 = 8 * 1024;

/// Asks the user; `None` means they cancelled. Called on a connection thread and may block until the user answers.
pub type OnPrompt = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// A running session: the environment to give git, and the means to stop it.
pub struct AskpassSession {
    env: Vec<(String, String)>,
    port: u16,
    stopped: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
}

impl AskpassSession {
    /// Environment variables to merge into the git process's environment.
    pub fn env(&self) -> &[(String, String)] {
        &self.env
    }

    /// The loopback port the server listens on.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Stops accepting and waits for the accept thread. Safe to call once the git process exits, whether it asked or not.
    /// A prompt already handed to the callback keeps its own thread until the callback returns.
    pub fn close(&mut self) {
        // 1. Tell the accept loop to stop, then wake it: `accept` blocks, so a throwaway connection ends the wait.
        self.stopped.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(
            &SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)),
            Duration::from_secs(1),
        );
        if let Some(handle) = self.accept.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for AskpassSession {
    fn drop(&mut self) {
        self.close();
    }
}

/// A fresh unguessable token: 32 random bytes as hex.
fn new_token() -> io::Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Compares in time that does not depend on where the first difference is.
fn tokens_equal(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Reads one `\n`-terminated line of at most [`MAX_LINE`] bytes; `None` when the stream ended first or the line is too long.
fn read_line<R: BufRead>(reader: &mut R) -> Option<String> {
    let mut line = String::new();
    let read = reader.by_ref().take(MAX_LINE + 1).read_line(&mut line).ok()?;
    if read == 0 || !line.ends_with('\n') || line.len() as u64 > MAX_LINE {
        return None;
    }
    line.pop();
    // A client on Windows may end lines with `\r\n`.
    if line.ends_with('\r') {
        line.pop();
    }
    Some(line)
}

/// Serves one connection.
fn serve(stream: TcpStream, token: &str, on_prompt: &OnPrompt, read_timeout: Duration) {
    // 1. A client that stalls is dropped.
    if stream.set_read_timeout(Some(read_timeout)).is_err() {
        return;
    }
    let Ok(read_half) = stream.try_clone() else { return };
    let mut reader = BufReader::new(read_half);
    // 2. The token first: a wrong or missing token is refused WITHOUT calling the callback (nothing reaches the user).
    let Some(presented) = read_line(&mut reader) else {
        return;
    };
    if !tokens_equal(&presented, token) {
        return;
    }
    let Some(prompt) = read_line(&mut reader) else {
        return;
    };
    // 3. The user's answer, or nothing at all when they cancelled.
    let mut stream = stream;
    if let Some(answer) = on_prompt(&prompt) {
        let _ = stream.write_all(answer.as_bytes());
        let _ = stream.write_all(b"\n");
    }
}

/// Starts the bridge for one git invocation. `executable` is what git runs as `GIT_ASKPASS` (the `gitext` binary).
/// Callers need this only when a credential prompt hook is set; skipping it avoids a socket on every command.
pub fn start_askpass_session(executable: &Path, on_prompt: OnPrompt) -> io::Result<AskpassSession> {
    start_askpass_session_with_timeout(executable, on_prompt, READ_TIMEOUT)
}

/// Like [`start_askpass_session`] with a chosen limit for how long a client may take to send its two lines.
pub fn start_askpass_session_with_timeout(
    executable: &Path,
    on_prompt: OnPrompt,
    read_timeout: Duration,
) -> io::Result<AskpassSession> {
    // 1. Loopback only, port chosen by the OS.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let port = listener.local_addr()?.port();
    let token = new_token()?;
    let stopped = Arc::new(AtomicBool::new(false));
    let accept_stopped = Arc::clone(&stopped);
    let accept_token = token.clone();
    // 2. One accept thread; every connection is served on its own thread because the callback may wait for the user
    //    and git may ask again (username, then password) on a new connection.
    let accept = std::thread::spawn(move || {
        for stream in listener.incoming() {
            if accept_stopped.load(Ordering::SeqCst) {
                return;
            }
            let Ok(stream) = stream else { continue };
            let token = accept_token.clone();
            let on_prompt = Arc::clone(&on_prompt);
            std::thread::spawn(move || serve(stream, &token, &on_prompt, read_timeout));
        }
    });
    // 3. `SSH_ASKPASS_REQUIRE=force` makes ssh use the helper even without a display or a terminal.
    let exe = executable.to_string_lossy().into_owned();
    let env = vec![
        ("GIT_ASKPASS".to_owned(), exe.clone()),
        ("SSH_ASKPASS".to_owned(), exe),
        ("SSH_ASKPASS_REQUIRE".to_owned(), "force".to_owned()),
        (ENV_PORT.to_owned(), port.to_string()),
        (ENV_TOKEN.to_owned(), token),
    ];
    Ok(AskpassSession {
        env,
        port,
        stopped,
        accept: Some(accept),
    })
}

/// The `gitext` side, run when git invokes the executable as `GIT_ASKPASS` with the prompt as its argument.
/// Returns the answer to print, or `None` for "exit non-zero" (cancelled, refused, or no session).
pub fn run_askpass_client(port: &str, token: &str, prompt: &str) -> Option<String> {
    let port: u16 = port.parse().ok()?;
    let mut stream = TcpStream::connect_timeout(
        &SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
        Duration::from_secs(5),
    )
    .ok()?;
    // No read timeout: the user may take minutes to type a password.
    // A prompt is one line; newlines are folded so the line protocol cannot be confused.
    let one_line = prompt.replace(['\r', '\n'], " ");
    stream
        .write_all(format!("{token}\n{one_line}\n").as_bytes())
        .ok()?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).ok()?;
    if answer.is_empty() {
        return None;
    }
    // The server adds one `\n`; the answer itself is kept as typed.
    Some(answer.strip_suffix('\n').unwrap_or(&answer).to_owned())
}
