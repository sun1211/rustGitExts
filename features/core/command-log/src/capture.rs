//! Bounded capture of one output stream (Ported: `$SRC` `apps/desktop/src/main/command-log.ts` `OutputCapture`).
//! Keeps only the start of a stream, decodes UTF-8 incrementally and counts what it skipped.
//! Deviation (documented): lengths are counted in Unicode characters, `$SRC` counts UTF-16 units; the two agree for
//! every text the original tests use, and a character is never cut in half either way.

/// What an entry keeps of one stream.
pub const MAX_OUTPUT_CHARS: usize = 20_000;
/// Extra characters captured past `MAX_OUTPUT_CHARS`, so a URL with `user:password@` that straddles the cut is still
/// seen whole by the redaction before the text is truncated.
pub const REDACT_MARGIN: usize = 512;
/// The most one stream ever holds while a process runs.
pub const CAPTURE_LIMIT: usize = MAX_OUTPUT_CHARS + REDACT_MARGIN;

/// What a finished process wrote to one stream, as far as the log keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CapturedOutput {
    /// The kept start of the stream.
    pub text: String,
    /// True when more was written than `text` holds.
    pub was_truncated: bool,
}

/// Collects the start of one stream with its own incremental decoder (stdout and stderr must not share one: a
/// character split by a chunk boundary would be corrupted by the other stream's bytes).
#[derive(Debug, Default)]
pub struct OutputCapture {
    /// Characters held so far.
    text: String,
    /// Characters held (`text.chars().count()`, kept so a push past the limit costs nothing).
    held: usize,
    /// Trailing bytes of an incomplete character, waiting for the next chunk.
    pending: Vec<u8>,
    /// True once something was dropped.
    was_truncated: bool,
    /// How many chunks were decoded (tests prove that chunks past the limit are not).
    decoded_chunks: usize,
}

impl OutputCapture {
    /// An empty capture.
    pub fn new() -> Self {
        Self::default()
    }

    /// Characters held right now (never above `CAPTURE_LIMIT`).
    pub fn kept_length(&self) -> usize {
        self.held
    }

    /// How many chunks were decoded; chunks that arrive past the limit are only counted as dropped.
    pub fn decoded_chunks(&self) -> usize {
        self.decoded_chunks
    }

    /// Adds one chunk of raw bytes.
    pub fn push(&mut self, chunk: &[u8]) {
        // 1. Past the limit: skip the decode entirely and remember that something was dropped.
        if self.held >= CAPTURE_LIMIT {
            self.was_truncated = true;
            return;
        }
        self.decoded_chunks += 1;
        // 2. Join the bytes left over from the previous chunk with this one.
        let mut bytes = std::mem::take(&mut self.pending);
        bytes.extend_from_slice(chunk);
        let mut rest: &[u8] = &bytes;
        // 3. Decode the valid prefix; an invalid byte becomes U+FFFD (as `TextDecoder` does); an incomplete tail waits.
        while !rest.is_empty() {
            match std::str::from_utf8(rest) {
                Ok(valid) => {
                    self.append(valid);
                    rest = &[];
                }
                Err(error) => {
                    let (valid, after) = rest.split_at(error.valid_up_to());
                    // Safe: `valid_up_to` marks the end of valid UTF-8, so this cannot fail; if it ever did, nothing is added.
                    self.append(std::str::from_utf8(valid).unwrap_or(""));
                    match error.error_len() {
                        // 3a. A byte sequence that is never valid: one replacement character, skip those bytes.
                        Some(skip) => {
                            self.append("\u{FFFD}");
                            rest = &after[skip..];
                        }
                        // 3b. The chunk ends inside a character: keep the bytes for the next chunk.
                        None => {
                            self.pending = after.to_vec();
                            rest = &[];
                        }
                    }
                }
            }
        }
    }

    /// Appends decoded text, cutting at `CAPTURE_LIMIT` characters.
    fn append(&mut self, text: &str) {
        for ch in text.chars() {
            // The limit is reached: drop the rest and say so.
            if self.held >= CAPTURE_LIMIT {
                self.was_truncated = true;
                return;
            }
            self.text.push(ch);
            self.held += 1;
        }
    }

    /// The captured text. A character the last chunk left half-written is flushed as U+FFFD, but only when nothing was
    /// dropped after it.
    pub fn result(&mut self) -> CapturedOutput {
        if !self.was_truncated && !self.pending.is_empty() {
            self.pending.clear();
            self.append("\u{FFFD}");
        }
        CapturedOutput {
            text: self.text.clone(),
            was_truncated: self.was_truncated,
        }
    }
}
