//! Tests ported from `$SRC` `packages/node/test/iconv-text-codec.test.ts` plus edge cases. The byte-for-byte comparison
//! with iconv-lite itself is in `differential.rs`.
// Test code asserts with unwrap/expect/panic: a failure must stop the test with a message.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_platform::{EncodingRsCodec, TextCodec, TextCodecError};

fn codec() -> EncodingRsCodec {
    EncodingRsCodec
}

#[test]
fn round_trips_utf8_text() {
    let bytes = codec().encode("héllo wörld", "utf-8").unwrap();
    assert_eq!(codec().decode(&bytes, "utf-8").unwrap(), "héllo wörld");
}

#[test]
fn decodes_a_non_utf8_encoding() {
    let bytes = codec().encode("café", "iso-8859-1").unwrap();
    assert_eq!(bytes, [0x63, 0x61, 0x66, 0xe9]);
    assert_eq!(codec().decode(&bytes, "iso-8859-1").unwrap(), "café");
}

/// Samples whose decoding the UTF-8 fast path must get exactly like iconv-lite.
fn samples() -> Vec<(&'static str, Vec<u8>, String)> {
    vec![
        ("ascii", b"commit abc123\n".to_vec(), "commit abc123\n".to_owned()),
        (
            "multi-byte",
            "fix: café – 日本語 🚀".as_bytes().to_vec(),
            "fix: café – 日本語 🚀".to_owned(),
        ),
        (
            "leading BOM (dropped)",
            [&[0xef, 0xbb, 0xbf][..], b"hello"].concat(),
            "hello".to_owned(),
        ),
        (
            "invalid sequences (replacement characters)",
            vec![0x61, 0xff, 0xfe, 0x62, 0xc3],
            "a\u{fffd}\u{fffd}b\u{fffd}".to_owned(),
        ),
        (
            "a truncated multi-byte character at the end",
            vec![0x61, 0xe2, 0x82],
            "a\u{fffd}".to_owned(),
        ),
        ("empty", Vec::new(), String::new()),
    ]
}

#[test]
fn utf8_decoding_is_the_same_whatever_the_spelling() {
    for spelling in ["utf-8", "UTF-8", "utf8", "UTF8", "utf_8", "Utf_8"] {
        for (name, bytes, expected) in samples() {
            assert_eq!(
                codec().decode(&bytes, spelling).unwrap(),
                expected,
                "{name}, spelled {spelling}"
            );
        }
    }
}

#[test]
fn decodes_a_view_into_a_larger_buffer_without_stray_bytes() {
    let whole = [&[1_u8, 2][..], "héllo".as_bytes(), &[9]].concat();
    let view = &whole[2..whole.len() - 1];
    assert_eq!(codec().decode(view, "utf-8").unwrap(), "héllo");
    assert_eq!(codec().decode(view, "windows-1252").unwrap(), "hÃ©llo");
}

#[test]
fn still_decodes_the_other_encodings() {
    let bytes = codec().encode("café ñ", "windows-1252").unwrap();
    assert_eq!(codec().decode(&bytes, "windows-1252").unwrap(), "café ñ");
}

#[test]
fn decodes_twenty_megabytes_of_log_output_correctly_and_quickly() {
    let line = format!("{}\nJane Doe\njane@example.com\nfix: something in the parser\n\nBody line one\nBody line two with é and 日本語\n\0", "a".repeat(40));
    let big = line.repeat(20 * 1024 * 1024 / line.len() + 1);
    let started = std::time::Instant::now();
    let decoded = codec().decode(big.as_bytes(), "utf-8").unwrap();
    println!(
        "decode {:.1} MB in {:?}",
        big.len() as f64 / 1024.0 / 1024.0,
        started.elapsed()
    );
    assert_eq!(decoded, big);
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
}

#[test]
fn edge_unknown_encodings_are_an_error_not_a_guess() {
    assert_eq!(
        codec().decode(b"x", "no-such-encoding"),
        Err(TextCodecError::UnknownEncoding("no-such-encoding".into()))
    );
    assert_eq!(
        codec().encode("x", ""),
        Err(TextCodecError::UnknownEncoding(String::new()))
    );
}

#[test]
fn edge_a_byte_order_mark_only_counts_for_its_own_encoding() {
    // UTF-8 BOM in a windows-1252 text is just three characters; a UTF-16 BOM in a "utf-8" text must not switch decoder
    assert_eq!(
        codec().decode(&[0xef, 0xbb, 0xbf, 0x61], "windows-1252").unwrap(),
        "ï»¿a"
    );
    assert_eq!(
        codec().decode(&[0xff, 0xfe, 0x61, 0x00], "utf-8").unwrap(),
        "\u{fffd}\u{fffd}a\0"
    );
    // The BOM of the named UTF-16 flavour is dropped
    assert_eq!(
        codec().decode(&[0xff, 0xfe, 0x61, 0x00], "utf-16le").unwrap(),
        "a"
    );
    assert_eq!(
        codec().decode(&[0xfe, 0xff, 0x00, 0x61], "utf-16be").unwrap(),
        "a"
    );
    // Only one BOM goes
    assert_eq!(
        codec()
            .decode(&[0xef, 0xbb, 0xbf, 0xef, 0xbb, 0xbf, 0x61], "utf-8")
            .unwrap(),
        "\u{feff}a"
    );
}

#[test]
fn edge_encoding_utf16_is_real_utf16_and_unmappable_characters_become_question_marks() {
    assert_eq!(
        codec().encode("a😀", "utf-16le").unwrap(),
        [0x61, 0, 0x3d, 0xd8, 0x00, 0xde]
    );
    assert_eq!(codec().encode("a", "utf-16be").unwrap(), [0, 0x61]);
    // One "?" per UTF-16 unit, like iconv-lite: the emoji is two
    assert_eq!(
        codec().encode("日é😀", "windows-1252").unwrap(),
        [b'?', 0xe9, b'?', b'?']
    );
    // UTF-8 never loses a character
    assert_eq!(codec().encode("日é😀", "utf-8").unwrap(), "日é😀".as_bytes());
}

#[test]
fn edge_multi_byte_legacy_encodings_round_trip() {
    for (encoding, text) in [
        ("shift_jis", "日本語"),
        ("gbk", "中文"),
        ("euc-kr", "한국어"),
        ("big5", "繁體"),
        ("koi8-r", "привет"),
        ("windows-1251", "Привет"),
    ] {
        let bytes = codec().encode(text, encoding).unwrap();
        assert_ne!(bytes, text.as_bytes(), "{encoding} is not UTF-8");
        assert_eq!(codec().decode(&bytes, encoding).unwrap(), text, "{encoding}");
    }
}
