//! `TextCodec` (ARCHITECTURE 7.4): decodes git output with the repository's configured commit/log encoding, which for
//! older repositories is very often not UTF-8, and encodes text back for git.
//!
//! Ported: `$SRC` `packages/node/src/iconv-text-codec.ts` (iconv-lite). The Rust codec is `encoding_rs`, which follows
//! the WHATWG Encoding Standard, so a few names differ from iconv-lite (see [`EncodingRsCodec`]).

use std::borrow::Cow;

use encoding_rs::{Encoding, UTF_16BE, UTF_16LE, UTF_8};

/// Why a text could not be converted.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TextCodecError {
    /// The encoding name is not one the codec knows.
    #[error("unknown text encoding: {0}")]
    UnknownEncoding(String),
}

/// Converts between bytes and text for a named encoding.
pub trait TextCodec: Send + Sync {
    /// Decodes `bytes`; invalid sequences become U+FFFD and a leading byte-order mark of the encoding is dropped.
    fn decode(&self, bytes: &[u8], encoding: &str) -> Result<String, TextCodecError>;
    /// Encodes `text`; a character the encoding cannot hold becomes `?` per UTF-16 unit (like iconv-lite).
    fn encode(&self, text: &str, encoding: &str) -> Result<Vec<u8>, TextCodecError>;
}

/// The production codec over `encoding_rs`.
///
/// Deviations from iconv-lite, all from the WHATWG label table: `iso-8859-1`, `latin1` and `ascii` mean windows-1252
/// (so bytes 0x80-0x9F decode to the printable characters, not to C1 controls); the few bytes a windows-125x table
/// leaves undefined decode to the C1 control of the same value (iconv-lite gives U+FFFD); labels iconv-lite accepts that
/// WHATWG does not (`cp437`, `utf-32`) are unknown here.
#[derive(Debug, Default, Clone, Copy)]
pub struct EncodingRsCodec;

/// `utf-8`, `UTF8`, `utf_8`...: the spellings git config values use for UTF-8.
fn is_utf8_spelling(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(lower.as_str(), "utf8" | "utf-8" | "utf_8")
}

/// Looks `name` up as a WHATWG label, also trying the underscore spelling (`shift_jis`, `cp_1252`) with dashes.
fn find_encoding(name: &str) -> Result<&'static Encoding, TextCodecError> {
    // 1. Every UTF-8 spelling git accepts is UTF-8
    if is_utf8_spelling(name) {
        return Ok(UTF_8);
    }
    // 2. The label as given, then with `_` read as `-`
    let trimmed = name.trim();
    Encoding::for_label(trimmed.as_bytes())
        .or_else(|| Encoding::for_label(trimmed.replace('_', "-").as_bytes()))
        .ok_or_else(|| TextCodecError::UnknownEncoding(name.to_owned()))
}

impl TextCodec for EncodingRsCodec {
    fn decode(&self, bytes: &[u8], encoding: &str) -> Result<String, TextCodecError> {
        let target = find_encoding(encoding)?;
        // 1. Never sniff a BOM to switch encoding (plain `decode` would let a UTF-16 BOM override the name git config
        //    gave); only a BOM of the named UTF encoding is dropped, like iconv-lite's `stripBOM`
        let (text, _) = target.decode_without_bom_handling(bytes);
        let text: Cow<'_, str> = if target == UTF_8 || target == UTF_16LE || target == UTF_16BE {
            Cow::Borrowed(strip_bom(&text))
        } else {
            text
        };
        Ok(text.into_owned())
    }

    fn encode(&self, text: &str, encoding: &str) -> Result<Vec<u8>, TextCodecError> {
        let target = find_encoding(encoding)?;
        // 1. encoding_rs encodes UTF-16 as UTF-8 (WHATWG), but git and iconv-lite want real UTF-16
        if target == UTF_16LE {
            return Ok(text.encode_utf16().flat_map(u16::to_le_bytes).collect());
        }
        if target == UTF_16BE {
            return Ok(text.encode_utf16().flat_map(u16::to_be_bytes).collect());
        }
        // 2. The whole text at once; when something cannot be represented encoding_rs writes `&#NNN;`, so redo it
        //    character by character with `?` for the unmappable ones
        let (bytes, _, had_unmappable) = target.encode(text);
        if !had_unmappable {
            return Ok(bytes.into_owned());
        }
        let mut out = Vec::with_capacity(text.len());
        let mut buffer = [0_u8; 4];
        for c in text.chars() {
            let (piece, _, unmappable) = target.encode(c.encode_utf8(&mut buffer));
            if unmappable {
                // iconv-lite walks UTF-16 units, so a character outside the BMP becomes two "?"
                out.extend(std::iter::repeat_n(b'?', c.len_utf16()));
            } else {
                out.extend_from_slice(&piece);
            }
        }
        Ok(out)
    }
}

/// `text` without one leading U+FEFF.
fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}
