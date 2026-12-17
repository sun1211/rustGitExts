// Integration-test file: failing loudly is the intended behaviour, so the product-code lints against
// unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Differential test (P2-07): replays what the REAL `$SRC` Node code produced (`fixtures/platform/cases.json`, made by
//! `fixtures/platform/export.ts`): Node's `path.posix` / `path.win32`, `windowsPathPrependFor`, and the iconv-lite
//! text codec.

use gx_platform::js_path::{posix, win32};
use gx_platform::{windows_path_prepend_for, EncodingRsCodec, TextCodec};
use serde_json::Value;

fn load() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/platform/cases.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn text(json: &Value, key: &str) -> String {
    json[key].as_str().unwrap().to_owned()
}

fn from_hex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn node_paths_match_src() {
    let cases = load();
    let list = cases["paths"].as_array().unwrap();
    assert!(list.len() > 1000);
    let mut windows_checked = 0;
    for case in list {
        let (a, b, c) = (text(case, "a"), text(case, "b"), text(case, "c"));
        let expected = &case["posix"];
        assert_eq!(
            posix::normalize(&a),
            text(expected, "normalize"),
            "posix.normalize {a:?}"
        );
        assert_eq!(
            posix::join(&[&a, &b, &c]),
            text(expected, "join"),
            "posix.join {a:?} {b:?} {c:?}"
        );
        assert_eq!(
            posix::is_absolute(&a),
            expected["isAbsolute"].as_bool().unwrap(),
            "posix.isAbsolute {a:?}"
        );
        let expected = &case["win32"];
        if expected.is_null() {
            continue;
        }
        windows_checked += 1;
        assert_eq!(
            win32::normalize(&a),
            text(expected, "normalize"),
            "win32.normalize {a:?}"
        );
        assert_eq!(
            win32::join(&[&a, &b, &c]),
            text(expected, "join"),
            "win32.join {a:?} {b:?} {c:?}"
        );
        assert_eq!(
            win32::dirname(&a),
            text(expected, "dirname"),
            "win32.dirname {a:?}"
        );
        assert_eq!(
            win32::is_absolute(&a),
            expected["isAbsolute"].as_bool().unwrap(),
            "win32.isAbsolute {a:?}"
        );
    }
    assert!(windows_checked > 1000);
}

#[test]
fn windows_path_prepend_matches_src() {
    let cases = load();
    for case in cases["prepends"].as_array().unwrap() {
        let expected: Vec<String> = case["result"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        assert_eq!(
            windows_path_prepend_for(&text(case, "exec")),
            expected,
            "{}",
            case["exec"]
        );
    }
}

#[test]
fn text_decoding_matches_iconv_lite() {
    let cases = load();
    let list = cases["decodes"].as_array().unwrap();
    assert!(list.len() > 1500);
    let mut c1_deviations = 0;
    for case in list {
        let bytes = from_hex(case["hex"].as_str().unwrap());
        let decoded = EncodingRsCodec
            .decode(&bytes, case["encoding"].as_str().unwrap())
            .unwrap();
        let expected = text(case, "text");
        if decoded != expected {
            // The one documented deviation: a byte a windows-125x table leaves undefined is U+FFFD in iconv-lite and the
            // C1 control of the same value in the WHATWG tables encoding_rs uses
            let mut chars = decoded.chars();
            let single = chars
                .next()
                .filter(|c| ('\u{80}'..='\u{9f}').contains(c))
                .is_some()
                && chars.next().is_none();
            assert!(
                expected == "\u{fffd}" && single && bytes.len() == 1,
                "{} {}: {decoded:?} vs {expected:?}",
                case["encoding"],
                case["hex"]
            );
            c1_deviations += 1;
        }
    }
    // The deviation exists (windows-1252 alone has five undefined bytes) but stays rare
    assert!((1..=20).contains(&c1_deviations), "{c1_deviations}");
}

#[test]
fn text_encoding_matches_iconv_lite() {
    let cases = load();
    for case in cases["encodes"].as_array().unwrap() {
        let bytes = EncodingRsCodec
            .encode(case["text"].as_str().unwrap(), case["encoding"].as_str().unwrap())
            .unwrap();
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, text(case, "hex"), "{} {}", case["encoding"], case["text"]);
    }
}
