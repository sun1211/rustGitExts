//! The command log (Ported: `$SRC` `apps/desktop/src/main/command-log.ts` `CommandLog`): a ring of the last 1,000 git
//! processes with redacted command line, duration, exit code and bounded output, plus a change feed for views.

use std::collections::VecDeque;
use std::sync::Arc;

use gx_redact::{redact_argv, redact_urls_in_text};
use serde::Serialize;

use crate::capture::{CapturedOutput, MAX_OUTPUT_CHARS};

/// The most entries kept.
pub const MAX_ENTRIES: usize = 1000;
/// The most output characters the whole log keeps, over every entry (the long-run resource issue of `$SRC`).
pub const MAX_STORED_OUTPUT_CHARS: usize = 1_000_000;
/// What an entry shows in place of output dropped to keep the log within `MAX_STORED_OUTPUT_CHARS`.
pub const OUTPUT_DROPPED_MARKER: &str =
    "… (output no longer kept: the log keeps the output of the latest commands only)";
/// Appended to an output that was cut.
pub const TRUNCATION_MARKER: &str = "\n… (output truncated)";

/// One git process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandLogEntry {
    /// Counts up from 1.
    pub id: u64,
    /// Start time, milliseconds since the Unix epoch.
    pub started_at: i64,
    /// `None` while the process runs.
    pub duration_ms: Option<i64>,
    /// `git` plus the redacted, quoted argv.
    pub command: Arc<str>,
    /// Working directory.
    pub working_dir: Arc<str>,
    /// `None` while the process runs.
    pub exit_code: Option<i32>,
    /// Redacted, bounded standard output.
    pub stdout: Arc<str>,
    /// Redacted, bounded standard error.
    pub stderr: Arc<str>,
}

/// What changed since a revision a view already holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandLogChanges {
    /// The log's revision now: pass it back as `since_revision` next time.
    pub revision: u64,
    /// True when the log was cleared after `since_revision`: the view replaces its whole list.
    pub cleared: bool,
    /// Entries started or finished after `since_revision`, oldest first.
    pub entries: Vec<CommandLogEntry>,
}

#[derive(Debug, Clone)]
struct StoredEntry {
    entry: CommandLogEntry,
    /// The log revision at which this entry last changed (started, or finished).
    revision: u64,
}

/// The ring buffer.
#[derive(Debug, Default)]
pub struct CommandLog {
    entries: VecDeque<StoredEntry>,
    next_id: u64,
    /// Bumped by `start`, `finish` and `clear`; an entry changes after it was added, so "id above N" would miss updates.
    revision: u64,
    cleared_at_revision: u64,
    /// Output characters held over every entry (stdout + stderr).
    stored_chars: usize,
}

/// Quotes a token containing whitespace, quotes or a backslash so the logged line can be pasted into a shell.
fn quote_if_needed(token: &str) -> String {
    // 1. Plain tokens stay as they are.
    let needs = token.is_empty()
        || token
            .chars()
            .any(|c| c.is_whitespace() || c == '"' || c == '\'' || c == '\\');
    if !needs {
        return token.to_owned();
    }
    // 2. Others are wrapped in double quotes with inner double quotes escaped.
    format!("\"{}\"", token.replace('"', "\\\""))
}

/// Removes a URL authority that the cut left unfinished at the very end (`[a-z]...://` followed by no `@`, `/`
/// or whitespace): its userinfo may continue past the cut, so none of it is shown.
fn drop_unfinished_url(text: &str) -> &str {
    // 1. Only the last `://` can qualify: any earlier one is followed by a later `/`.
    let Some(sep) = text.rfind("://") else {
        return text;
    };
    // 2. Whatever follows it must hold no whitespace, `/` or `@`.
    if text[sep + 3..]
        .chars()
        .any(|c| c.is_whitespace() || c == '/' || c == '@')
    {
        return text;
    }
    // 3. The scheme: letters, digits, `+`, `.`, `-` right before it, starting with a letter at a word boundary.
    let is_scheme_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-');
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let head = &text[..sep];
    let run_start = head
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_scheme_char(*c))
        .last()
        .map_or(sep, |(i, _)| i);
    // 4. The leftmost start the pattern allows wins (as a regular expression would pick).
    for (offset, c) in head[run_start..].char_indices() {
        let start = run_start + offset;
        let boundary = head[..start]
            .chars()
            .next_back()
            .is_none_or(|prev| !is_word(prev));
        if c.is_ascii_alphabetic() && boundary {
            return &text[..start];
        }
    }
    text
}

/// Redacts first, truncates second.
fn to_stored_text(captured: &CapturedOutput) -> String {
    let redacted = redact_urls_in_text(&captured.text);
    // 1. Short and complete: stored as is.
    if redacted.chars().count() <= MAX_OUTPUT_CHARS && !captured.was_truncated {
        return redacted;
    }
    // 2. Cut at the limit, drop an unfinished URL, add the marker.
    let cut: String = redacted.chars().take(MAX_OUTPUT_CHARS).collect();
    format!("{}{TRUNCATION_MARKER}", drop_unfinished_url(&cut))
}

/// Output characters an entry holds (its two streams); the dropped-output marker counts as none.
fn output_length(entry: &CommandLogEntry) -> usize {
    if &*entry.stdout == OUTPUT_DROPPED_MARKER {
        return 0;
    }
    entry.stdout.chars().count() + entry.stderr.chars().count()
}

impl CommandLog {
    /// An empty log.
    pub fn new() -> Self {
        Self {
            next_id: 1,
            ..Self::default()
        }
    }

    /// `text`, taken from an entry that already holds the same one: the app runs the same few commands all day, mostly with the same answer.
    fn shared(&self, text: &str) -> Arc<str> {
        let known = self.entries.iter().rev().find_map(|s| {
            let e = &s.entry;
            [&e.command, &e.working_dir, &e.stdout, &e.stderr]
                .into_iter()
                .find(|t| &***t == text)
        });
        known.map_or_else(|| Arc::from(text), Arc::clone)
    }

    /// Output characters the log holds right now.
    pub fn stored_output_chars(&self) -> usize {
        self.stored_chars
    }

    /// Records a process start; returns its id.
    pub fn start(&mut self, argv: &[String], cwd: &str, now_ms: i64) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.revision += 1;
        // 1. Redact the argv, quote each token, prefix `git`.
        let mut parts = vec!["git".to_owned()];
        parts.extend(redact_argv(argv).iter().map(|t| quote_if_needed(t)));
        let (command, working_dir) = (self.shared(&parts.join(" ")), self.shared(cwd));
        let nothing = self.shared("");
        self.entries.push_back(StoredEntry {
            revision: self.revision,
            entry: CommandLogEntry {
                id,
                started_at: now_ms,
                duration_ms: None,
                command,
                working_dir,
                exit_code: None,
                stdout: Arc::clone(&nothing),
                stderr: nothing,
            },
        });
        // 2. Past the cap the oldest entry goes, with whatever output it still held.
        if self.entries.len() > MAX_ENTRIES {
            if let Some(dropped) = self.entries.pop_front() {
                self.stored_chars = self.stored_chars.saturating_sub(output_length(&dropped.entry));
            }
        }
        id
    }

    /// Records a process end. An id that is not in the log (dropped by the cap, or cleared) is ignored.
    pub fn finish(
        &mut self,
        id: u64,
        exit_code: i32,
        stdout: &CapturedOutput,
        stderr: &CapturedOutput,
        now_ms: i64,
    ) {
        let Some(index) = self.index_of(id) else {
            return;
        };
        self.revision += 1;
        let revision = self.revision;
        let stored_text = (
            self.shared(&to_stored_text(stdout)),
            self.shared(&to_stored_text(stderr)),
        );
        let Some(stored) = self.entries.get_mut(index) else {
            return;
        };
        stored.entry.duration_ms = Some(now_ms - stored.entry.started_at);
        stored.entry.exit_code = Some(exit_code);
        stored.entry.stdout = stored_text.0;
        stored.entry.stderr = stored_text.1;
        stored.revision = revision;
        let held = output_length(&stored.entry);
        self.stored_chars += held;
        self.trim_to_budget();
    }

    /// Drops the output of the oldest entries until the log is within `MAX_STORED_OUTPUT_CHARS`. The entries keep their
    /// revision: a view that already shows the output keeps it until it reloads.
    fn trim_to_budget(&mut self) {
        if self.stored_chars <= MAX_STORED_OUTPUT_CHARS {
            return;
        }
        let (marker, nothing) = (self.shared(OUTPUT_DROPPED_MARKER), self.shared(""));
        let mut index = 0;
        while index < self.entries.len() && self.stored_chars > MAX_STORED_OUTPUT_CHARS {
            if let Some(stored) = self.entries.get_mut(index) {
                let held = output_length(&stored.entry);
                // A running entry has no output yet and a trimmed one has only the marker: pass them over.
                if held > 0 {
                    stored.entry.stdout = Arc::clone(&marker);
                    stored.entry.stderr = Arc::clone(&nothing);
                    self.stored_chars = self.stored_chars.saturating_sub(held);
                }
            }
            index += 1;
        }
    }

    /// Entries newer than `after_id` (all with 0), oldest first.
    pub fn list(&self, after_id: u64) -> Vec<CommandLogEntry> {
        self.entries
            .iter()
            .filter(|s| s.entry.id > after_id)
            .map(|s| s.entry.clone())
            .collect()
    }

    /// What a view that holds the log as of `since_revision` is missing (everything with 0).
    pub fn list_changes(&self, since_revision: u64) -> CommandLogChanges {
        CommandLogChanges {
            revision: self.revision,
            cleared: self.cleared_at_revision > since_revision,
            entries: self
                .entries
                .iter()
                .filter(|s| s.revision > since_revision)
                .map(|s| s.entry.clone())
                .collect(),
        }
    }

    /// Empties the log.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.stored_chars = 0;
        self.revision += 1;
        // A view holding an older revision must drop its list: the entries it has no longer exist.
        self.cleared_at_revision = self.revision;
    }

    /// Entries are appended in id order and removed only from the front or all at once, so an entry sits at
    /// `id - first_id`: no scan for every finished process.
    fn index_of(&self, id: u64) -> Option<usize> {
        let first = self.entries.front()?.entry.id;
        let index = usize::try_from(id.checked_sub(first)?).ok()?;
        (self.entries.get(index)?.entry.id == id).then_some(index)
    }
}

/// The revision argument of a change request from outside: a non-negative integer, or 0 (everything) for anything else.
pub fn to_since_revision(value: &serde_json::Value) -> u64 {
    value.as_u64().unwrap_or(0)
}
