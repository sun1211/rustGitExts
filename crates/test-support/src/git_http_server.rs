//! A minimal smart-HTTP git server for tests: `git http-backend` run as CGI behind a std TCP listener that gates every
//! request on HTTP Basic auth. This is what forces `git fetch/push/clone` through the askpass bridge in an offline,
//! deterministic test. Ported: `$SRC` `apps/desktop/e2e/support/git-http-server.ts`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

/// A running server; dropping it stops it.
pub struct GitHttpServer {
    url: String,
    port: u16,
    stop: Arc<AtomicBool>,
    unauthorized: Arc<AtomicUsize>,
    served: Arc<AtomicUsize>,
    thread: Option<JoinHandle<()>>,
}

impl GitHttpServer {
    /// Serves the bare repositories under `root` at `http://127.0.0.1:<port>/<name>.git`, for one user.
    pub fn start(root: &Path, username: &str, password: &str) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let unauthorized = Arc::new(AtomicUsize::new(0));
        let served = Arc::new(AtomicUsize::new(0));
        let expected = format!("Basic {}", base64(format!("{username}:{password}").as_bytes()));
        let (root, user) = (root.to_path_buf(), username.to_owned());
        let (flag, denied, ok) = (Arc::clone(&stop), Arc::clone(&unauthorized), Arc::clone(&served));
        let thread = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if flag.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(stream) = stream else { continue };
                let (root, user, expected) = (root.clone(), user.clone(), expected.clone());
                let (denied, ok) = (Arc::clone(&denied), Arc::clone(&ok));
                std::thread::spawn(move || {
                    let _ = serve(stream, &root, &user, &expected, &denied, &ok);
                });
            }
        });
        Ok(Self {
            url: format!("http://127.0.0.1:{port}"),
            port,
            stop,
            unauthorized,
            served,
            thread: Some(thread),
        })
    }

    /// `http://127.0.0.1:<port>`.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Requests answered 401 so far.
    pub fn unauthorized(&self) -> usize {
        self.unauthorized.load(Ordering::SeqCst)
    }

    /// Requests that passed authentication so far.
    pub fn served(&self) -> usize {
        self.served.load(Ordering::SeqCst)
    }
}

impl Drop for GitHttpServer {
    fn drop(&mut self) {
        // Wake the blocking `accept` so the thread sees the flag.
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |acc, (i, b)| acc | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(TABLE[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn serve(
    stream: TcpStream,
    root: &Path,
    user: &str,
    expected: &str,
    denied: &AtomicUsize,
    ok: &AtomicUsize,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut stream = stream;
    // 1. Request line and headers.
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (method, target) = (
        parts.next().unwrap_or("GET").to_owned(),
        parts.next().unwrap_or("/").to_owned(),
    );
    let (mut length, mut ctype, mut auth, mut chunked) = (0usize, String::new(), String::new(), false);
    // Protocol v2 clients (`Git-Protocol: version=2`) need the header passed on to the CGI.
    let mut protocol = String::new();
    loop {
        let mut header = String::new();
        reader.read_line(&mut header)?;
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            let value = value.trim();
            match name.to_ascii_lowercase().as_str() {
                "content-length" => length = value.parse().unwrap_or(0),
                "content-type" => ctype = value.to_owned(),
                "authorization" => auth = value.to_owned(),
                "git-protocol" => protocol = value.to_owned(),
                "transfer-encoding" => chunked = value.eq_ignore_ascii_case("chunked"),
                _ => {}
            }
        }
    }
    // 2. The body (content-length or chunked).
    let mut body = vec![0u8; length];
    if chunked {
        body.clear();
        loop {
            let mut size = String::new();
            reader.read_line(&mut size)?;
            let n = usize::from_str_radix(size.trim(), 16).unwrap_or(0);
            if n == 0 {
                let mut end = String::new();
                reader.read_line(&mut end)?;
                break;
            }
            let mut chunk = vec![0u8; n];
            reader.read_exact(&mut chunk)?;
            body.extend_from_slice(&chunk);
            let mut crlf = [0u8; 2];
            reader.read_exact(&mut crlf)?;
        }
    } else {
        reader.read_exact(&mut body)?;
    }
    // 3. Basic auth gates every request.
    if auth != expected {
        denied.fetch_add(1, Ordering::SeqCst);
        stream.write_all(
            b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"gitext-test\"\r\nContent-Length: 22\r\nConnection: close\r\n\r\nAuthorization required",
        )?;
        return Ok(());
    }
    ok.fetch_add(1, Ordering::SeqCst);
    // 4. Run the CGI.
    let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
    let exec = Command::new("git").arg("--exec-path").output()?;
    let backend = format!(
        "{}/git-http-backend",
        String::from_utf8_lossy(&exec.stdout).trim()
    );
    let mut child = Command::new(backend)
        .env("GIT_PROJECT_ROOT", root)
        .env("GIT_HTTP_EXPORT_ALL", "1")
        .env("PATH_INFO", path)
        .env("QUERY_STRING", query)
        .env("REQUEST_METHOD", method)
        .env("CONTENT_TYPE", ctype)
        .env("CONTENT_LENGTH", body.len().to_string())
        .env("GIT_PROTOCOL", protocol)
        .env("REMOTE_USER", user)
        .env("REMOTE_ADDR", "127.0.0.1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(&body);
    }
    let output = child.wait_with_output()?.stdout;
    // 5. CGI headers -> HTTP response.
    let split = output
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or(output.len());
    let head = String::from_utf8_lossy(&output[..split]).into_owned();
    let payload = output.get(split + 4..).unwrap_or(&[]);
    let mut status = "200 OK".to_owned();
    let mut response = String::new();
    for header in head.split("\r\n") {
        if let Some(rest) = header.strip_prefix("Status:") {
            rest.trim().clone_into(&mut status);
        } else if !header.is_empty() {
            response.push_str(header);
            response.push_str("\r\n");
        }
    }
    stream.write_all(
        format!(
            "HTTP/1.1 {status}\r\n{response}Content-Length: {}\r\nConnection: close\r\n\r\n",
            payload.len()
        )
        .as_bytes(),
    )?;
    stream.write_all(payload)?;
    Ok(())
}
