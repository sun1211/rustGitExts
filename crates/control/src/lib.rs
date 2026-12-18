//! L4 control channel (e2e builds only): localhost TCP, one JSON object per line, per-run token.
//! This crate owns the protocol (auth, framing, errors); a [`Backend`] answers the methods.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::{json, Value};

/// Environment variable carrying the listening port request (`0` = pick one).
pub const ENV_PORT: &str = "GITEXT_CONTROL_PORT";
/// Environment variable carrying the per-run token.
pub const ENV_TOKEN: &str = "GITEXT_CONTROL_TOKEN";

/// Longest request line accepted (a runaway sender is cut off).
const MAX_LINE: usize = 1024 * 1024;

/// Answers every method except `auth`.
pub trait Backend: Send + Sync + 'static {
    /// Runs `method`; `Err` becomes `{"ok":false,"error":...}`.
    fn call(&self, method: &str, params: &Value) -> Result<Value, String>;
}

/// A running server; dropping it stops accepting.
pub struct ControlServer {
    port: u16,
    stopped: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
}

impl ControlServer {
    /// Listens on loopback; `port` 0 lets the OS choose. Only the holder of `token` gets answers.
    pub fn start(port: u16, token: &str, backend: Arc<dyn Backend>) -> std::io::Result<Self> {
        // 1. Loopback only: the channel must never be reachable from the network.
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let port = listener.local_addr()?.port();
        let stopped = Arc::new(AtomicBool::new(false));
        let accept_stopped = Arc::clone(&stopped);
        let token = token.to_owned();
        // 2. One accept thread; each connection gets its own thread (a test may hold several).
        let accept = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if accept_stopped.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(stream) = stream else { continue };
                let backend = Arc::clone(&backend);
                let token = token.clone();
                std::thread::spawn(move || serve(stream, &token, backend.as_ref()));
            }
        });
        Ok(Self {
            port,
            stopped,
            accept: Some(accept),
        })
    }

    /// The listening port.
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for ControlServer {
    fn drop(&mut self) {
        // 1. Flag first, then poke the accept loop with a throwaway connection so it wakes up and exits.
        self.stopped.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        if let Some(handle) = self.accept.take() {
            let _ = handle.join();
        }
    }
}

/// Reads one line without letting a sender grow it past the limit; `None` at EOF or on overflow.
fn read_line(reader: &mut BufReader<TcpStream>) -> Option<String> {
    let mut line = String::new();
    let mut limited = std::io::Read::take(std::io::Read::by_ref(reader), MAX_LINE as u64 + 1);
    match limited.read_line(&mut line) {
        Ok(0) | Err(_) => None,
        Ok(_) if line.len() > MAX_LINE => None,
        Ok(_) => Some(line),
    }
}

fn reply(stream: &mut TcpStream, id: &Value, outcome: Result<Value, String>) -> bool {
    let body = match outcome {
        Ok(result) => json!({ "id": id, "ok": true, "result": result }),
        Err(error) => json!({ "id": id, "ok": false, "error": error }),
    };
    writeln!(stream, "{body}").is_ok()
}

fn serve(stream: TcpStream, token: &str, backend: &dyn Backend) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(600)));
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    let mut authed = false;
    while let Some(line) = read_line(&mut reader) {
        // 1. Every line is one JSON request; garbage is answered, never fatal.
        let Ok(request) = serde_json::from_str::<Value>(&line) else {
            if !reply(&mut writer, &Value::Null, Err("invalid json".into())) {
                return;
            }
            continue;
        };
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        let method = request.get("method").and_then(Value::as_str).unwrap_or("");
        let params = request.get("params").cloned().unwrap_or(Value::Null);
        // 2. `auth` is the only method allowed before authentication.
        if method == "auth" {
            authed = params.get("token").and_then(Value::as_str) == Some(token);
            if !reply(
                &mut writer,
                &id,
                if authed {
                    Ok(json!(true))
                } else {
                    Err("bad token".into())
                },
            ) {
                return;
            }
            // A wrong token ends the connection.
            if !authed {
                return;
            }
            continue;
        }
        if !authed {
            let _ = reply(&mut writer, &id, Err("not authenticated".into()));
            return;
        }
        // 3. The backend answers; a missing method name is an error, not a panic.
        let outcome = if method.is_empty() {
            Err("missing method".to_owned())
        } else {
            backend.call(method, &params)
        };
        if !reply(&mut writer, &id, outcome) {
            return;
        }
    }
}
