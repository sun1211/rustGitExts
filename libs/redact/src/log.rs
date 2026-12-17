//! The log facade every layer uses instead of printing. Ported: $SRC packages/core/src/log/index.ts.
//! Core code takes a `Log` through its constructor; there is no module-level singleton.

use crate::LogContext;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// Severity of a log entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

/// One log record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogEntry {
    pub level: LogLevel,
    pub message: String,
    pub context: Option<LogContext>,
    /// Milliseconds since the Unix epoch.
    pub timestamp_ms: u64,
}

/// A destination for log entries (dev console, rotating file, crash breadcrumbs).
pub trait LogSink: Send + Sync {
    fn write(&self, entry: &LogEntry);
}

/// Fans every entry out to its sinks, stamping level, message, context and time.
#[derive(Clone, Default)]
pub struct Log {
    sinks: Vec<Arc<dyn LogSink>>,
}

impl Log {
    /// Builds a log writing to `sinks`.
    pub fn new(sinks: Vec<Arc<dyn LogSink>>) -> Self {
        Self { sinks }
    }

    /// A log that discards everything (`NULL_LOG`): the default for tests that do not assert on logging.
    pub fn null() -> Self {
        Self::default()
    }

    fn write(&self, level: LogLevel, message: &str, context: Option<LogContext>) {
        // 1. Stamp the entry once; a clock before the epoch counts as 0.
        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        let entry = LogEntry {
            level,
            message: message.to_string(),
            context,
            timestamp_ms,
        };
        // 2. Every sink sees the same entry.
        for sink in &self.sinks {
            sink.write(&entry);
        }
    }

    pub fn debug(&self, message: &str, context: Option<LogContext>) {
        self.write(LogLevel::Debug, message, context);
    }
    pub fn info(&self, message: &str, context: Option<LogContext>) {
        self.write(LogLevel::Info, message, context);
    }
    pub fn warn(&self, message: &str, context: Option<LogContext>) {
        self.write(LogLevel::Warn, message, context);
    }
    pub fn error(&self, message: &str, context: Option<LogContext>) {
        self.write(LogLevel::Error, message, context);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Memory(Mutex<Vec<LogEntry>>);
    impl LogSink for Memory {
        fn write(&self, entry: &LogEntry) {
            if let Ok(mut v) = self.0.lock() {
                v.push(entry.clone());
            }
        }
    }

    #[test]
    fn fans_out_to_every_sink_with_level_and_context() {
        let (a, b) = (Arc::new(Memory::default()), Arc::new(Memory::default()));
        let log = Log::new(vec![a.clone(), b.clone()]);
        log.warn(
            "slow",
            Some(LogContext {
                duration_ms: Some(5),
                ..Default::default()
            }),
        );
        for sink in [&a, &b] {
            let v = sink.0.lock().unwrap();
            assert_eq!(v.len(), 1);
            assert_eq!(v[0].level, LogLevel::Warn);
            assert_eq!(v[0].message, "slow");
            assert_eq!(v[0].context.as_ref().and_then(|c| c.duration_ms), Some(5));
        }
    }

    // Edge: the null log accepts calls and has no sink to leak to.
    #[test]
    fn null_log_discards() {
        Log::null().error("x", None);
    }
}
