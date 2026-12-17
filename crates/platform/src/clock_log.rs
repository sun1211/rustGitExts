//! `Clock` and the file `LogSink`.
//!
//! Ported: `$SRC` `packages/node/src/node-clock-and-log.ts`. The redacting `tracing` layer (ARCHITECTURE section 15)
//! sits in front of every sink; this sink writes what it is given.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;

/// Time source (`Date.now()` equivalent), replaceable in tests.
pub trait Clock: Send + Sync {
    /// Milliseconds since the Unix epoch.
    fn now_ms(&self) -> i64;
}

/// The wall clock.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        // 1. A clock set before 1970 reports 0 rather than failing; saturate instead of wrapping on overflow.
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
    }
}

/// Log severity (`$SRC` `LogLevel`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    /// Developer detail.
    Debug,
    /// Normal events.
    Info,
    /// Recoverable problems.
    Warn,
    /// Failures.
    Error,
}

/// One log record (`$SRC` `LogEntry`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LogEntry {
    /// Severity.
    pub level: LogLevel,
    /// Text.
    pub message: String,
    /// Optional structured context; omitted from the line when absent (as `JSON.stringify` drops `undefined`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<Value>,
    /// Milliseconds since the Unix epoch.
    pub timestamp: i64,
}

/// A destination for log entries.
pub trait LogSink: Send + Sync {
    /// Records one entry; a sink never fails the caller (a lost log line is not worth a crash).
    fn write(&self, entry: &LogEntry);
}

/// Appends one JSON line per entry.
#[derive(Debug)]
pub struct FileLogSink {
    path: PathBuf,
    // Serialises appends from several threads so lines never interleave.
    guard: Mutex<()>,
}

impl FileLogSink {
    /// Creates the sink and its folder.
    pub fn new(path: impl Into<PathBuf>) -> io::Result<Self> {
        let path = path.into();
        // 1. The folder is created up front, like the `$SRC` constructor, so the first write cannot fail on it.
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        Ok(Self {
            path,
            guard: Mutex::new(()),
        })
    }
}

impl LogSink for FileLogSink {
    fn write(&self, entry: &LogEntry) {
        // 1. Serialise first; a failure here is impossible for these types but is not allowed to panic.
        let Ok(mut line) = serde_json::to_string(entry) else {
            return;
        };
        line.push('\n');
        // 2. One `write_all` of the whole line in append mode keeps lines whole even across processes.
        let _lock = self
            .guard
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&self.path) {
            let _ = file.write_all(line.as_bytes());
        }
    }
}
