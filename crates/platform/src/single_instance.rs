//! `SingleInstance` (ARCHITECTURE 7.4): only one GitExt per data folder; a second launch hands its command line to the
//! first and exits (Electron `requestSingleInstanceLock` + `second-instance`).
//!
//! The first instance holds an exclusive lock on `instance.lock` (the OS drops it when the process dies, however it dies,
//! so a crash never leaves a stale lock), listens on a loopback port and publishes `port` and a random `token` in
//! `instance.port`. A second instance reads that file, connects and sends `<token>\n<JSON array of args>\n`; a connection
//! with a wrong token is ignored. Arguments arrive as data for the inbox; this layer never acts on them.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// File that carries the lock.
pub const LOCK_FILE: &str = "instance.lock";
/// File that publishes the listening port and token of the first instance.
pub const PORT_FILE: &str = "instance.port";

/// Longest argument list line accepted (a command line is short; this stops a runaway sender).
const MAX_LINE: u64 = 1024 * 1024;
/// How long a sender may take to deliver its two lines.
const READ_TIMEOUT: Duration = Duration::from_secs(5);

/// Called with the arguments of a later launch, on the listener's own thread.
pub type OnSecondInstance = Arc<dyn Fn(Vec<String>) + Send + Sync>;

/// The first instance: holds the lock and the listener until dropped.
pub struct PrimaryInstance {
    // Held for its lifetime: dropping the file releases the lock.
    _lock: File,
    port_file: PathBuf,
    port: u16,
    stopped: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
}

impl PrimaryInstance {
    /// The loopback port later launches connect to.
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for PrimaryInstance {
    fn drop(&mut self) {
        // 1. Stop the accept loop (a throwaway connection wakes the blocking `accept`), then wait for it.
        self.stopped.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(
            &SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)),
            Duration::from_secs(1),
        );
        if let Some(handle) = self.accept.take() {
            let _ = handle.join();
        }
        // 2. Take the published port away so nobody connects to a dead listener; the lock goes with `_lock`.
        let _ = fs::remove_file(&self.port_file);
    }
}

/// What starting up found.
pub enum Acquired {
    /// This is the first instance.
    Primary(PrimaryInstance),
    /// Another instance holds the lock; send it the arguments with [`forward_to_primary`] and exit.
    Secondary,
}

fn new_token() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn read_line<R: BufRead>(reader: &mut R) -> Option<String> {
    let mut line = String::new();
    let read = reader.by_ref().take(MAX_LINE + 1).read_line(&mut line).ok()?;
    if read == 0 || !line.ends_with('\n') || line.len() as u64 > MAX_LINE {
        return None;
    }
    line.pop();
    Some(line)
}

fn serve(stream: TcpStream, token: &str, on_second: &OnSecondInstance, read_timeout: Duration) {
    if stream.set_read_timeout(Some(read_timeout)).is_err() {
        return;
    }
    let mut reader = BufReader::new(stream);
    let Some(presented) = read_line(&mut reader) else {
        return;
    };
    // A wrong token is ignored: nothing from an unknown sender reaches the app.
    if presented != token {
        return;
    }
    let Some(line) = read_line(&mut reader) else {
        return;
    };
    if let Ok(args) = serde_json::from_str::<Vec<String>>(&line) {
        on_second(args);
    }
}

/// Tries to become the first instance for `data_dir` (created when missing).
pub fn acquire(data_dir: &Path, on_second: OnSecondInstance) -> io::Result<Acquired> {
    acquire_with_read_timeout(data_dir, on_second, READ_TIMEOUT)
}

/// Like [`acquire`] with a chosen limit for how long a sender may take to deliver its two lines.
pub fn acquire_with_read_timeout(
    data_dir: &Path,
    on_second: OnSecondInstance,
    read_timeout: Duration,
) -> io::Result<Acquired> {
    fs::create_dir_all(data_dir)?;
    // 1. The lock decides who is first; `try_lock` never waits.
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(data_dir.join(LOCK_FILE))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(Acquired::Secondary),
        Err(TryLockError::Error(error)) => return Err(error),
    }
    // 2. Listen on loopback only, port chosen by the OS, and publish it with a fresh token.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let port = listener.local_addr()?.port();
    let token = new_token()?;
    let port_file = data_dir.join(PORT_FILE);
    fs::write(&port_file, format!("{port}\n{token}\n"))?;
    // 3. One thread accepts; each message is read on its own thread so a slow sender cannot block the next launch.
    let stopped = Arc::new(AtomicBool::new(false));
    let accept_stopped = Arc::clone(&stopped);
    let accept = std::thread::spawn(move || {
        for stream in listener.incoming() {
            if accept_stopped.load(Ordering::SeqCst) {
                return;
            }
            let Ok(stream) = stream else { continue };
            let token = token.clone();
            let on_second = Arc::clone(&on_second);
            std::thread::spawn(move || serve(stream, &token, &on_second, read_timeout));
        }
    });
    Ok(Acquired::Primary(PrimaryInstance {
        _lock: lock,
        port_file,
        port,
        stopped,
        accept: Some(accept),
    }))
}

/// Sends `args` to the first instance of `data_dir`. Retries for up to `wait` while the first instance is still starting
/// (it holds the lock a moment before it publishes its port).
pub fn forward_to_primary(data_dir: &Path, args: &[String], wait: Duration) -> io::Result<()> {
    let deadline = Instant::now() + wait;
    loop {
        match try_forward(data_dir, args) {
            Ok(()) => return Ok(()),
            Err(error) if Instant::now() >= deadline => return Err(error),
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

fn try_forward(data_dir: &Path, args: &[String]) -> io::Result<()> {
    // 1. The published port and token; a missing or malformed file means "not ready" (or a stale leftover).
    let text = fs::read_to_string(data_dir.join(PORT_FILE))?;
    let mut lines = text.lines();
    let port: u16 = lines
        .next()
        .and_then(|l| l.trim().parse().ok())
        .ok_or_else(|| io::Error::other("bad port file"))?;
    let token = lines.next().ok_or_else(|| io::Error::other("bad port file"))?;
    // 2. Connect and deliver; a stale file (the first instance died) fails here with "connection refused".
    let mut stream = TcpStream::connect_timeout(
        &SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
        Duration::from_secs(2),
    )?;
    let json = serde_json::to_string(args).map_err(io::Error::other)?;
    stream.write_all(format!("{token}\n{json}\n").as_bytes())?;
    stream.flush()
}
