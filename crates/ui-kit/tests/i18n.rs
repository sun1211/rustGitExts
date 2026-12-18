//! P4-01 i18n. Ported: `packages/i18n/test/index.test.ts` (7 cases) + every key of the `$SRC` catalogue files exists
//! here with the same text (read from `$SRC` @ 89f2a32 through git when that commit is present; the embedded copies are
//! compared to the committed JSON either way) + placeholder edge cases written from the spec.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_ui_kit::i18n::{
    english, merge_catalogs, parse_catalog, resolve_locale, translate, Catalog, EN_CATALOG_FILES,
};

fn cat(pairs: &[(&str, &str)]) -> Catalog {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn merges_catalogs_left_to_right_later_keys_winning() {
    let merged = merge_catalogs(&[cat(&[("a", "1"), ("b", "2")]), cat(&[("b", "3"), ("c", "4")])]);
    assert_eq!(merged, cat(&[("a", "1"), ("b", "3"), ("c", "4")]));
}

#[test]
fn picks_an_exact_match_from_the_preferred_list() {
    assert_eq!(resolve_locale(&["fr", "en"], &["en", "fr"], "en"), "fr");
}

#[test]
fn falls_back_to_the_bare_language_subtag() {
    assert_eq!(resolve_locale(&["en-GB"], &["en"], "en"), "en");
}

#[test]
fn falls_back_to_the_default_locale_when_nothing_matches() {
    assert_eq!(resolve_locale(&["de"], &["en", "fr"], "en"), "en");
}

#[test]
fn looks_keys_up_in_the_primary_catalog() {
    assert_eq!(
        translate(&cat(&[("common.ok", "OK")]), &Catalog::new(), "common.ok", &[]),
        "OK"
    );
}

#[test]
fn falls_back_to_the_fallback_catalog_then_to_the_raw_key() {
    let fallback = cat(&[("common.ok", "OK")]);
    assert_eq!(translate(&Catalog::new(), &fallback, "common.ok", &[]), "OK");
    assert_eq!(
        translate(&Catalog::new(), &fallback, "common.missing", &[]),
        "common.missing"
    );
}

#[test]
fn interpolates_double_brace_placeholders() {
    let c = cat(&[("greeting", "Hello, {{name}}!")]);
    assert_eq!(
        translate(&c, &Catalog::new(), "greeting", &[("name", "Ada")]),
        "Hello, Ada!"
    );
}

#[test]
fn placeholder_edge_cases() {
    let c = cat(&[
        ("two", "{{a}} and {{b}} and {{a}}"),
        ("unknown", "keep {{nope}} here"),
        ("broken", "{{ a }} {{a} {{}} }}{{a"),
        ("unicode", "☕ {{name}} ☕"),
    ]);
    let none = Catalog::new();
    assert_eq!(
        translate(&c, &none, "two", &[("a", "1"), ("b", "2")]),
        "1 and 2 and 1"
    );
    assert_eq!(
        translate(&c, &none, "unknown", &[("a", "1")]),
        "keep {{nope}} here"
    );
    assert_eq!(
        translate(&c, &none, "broken", &[("a", "X")]),
        "{{ a }} {{a} {{}} }}{{a"
    );
    assert_eq!(translate(&c, &none, "unicode", &[("name", "é")]), "☕ é ☕");
    // A value that itself looks like a placeholder is not expanded again.
    assert_eq!(
        translate(&c, &none, "two", &[("a", "{{b}}"), ("b", "2")]),
        "{{b}} and 2 and {{b}}"
    );
}

#[test]
fn every_key_of_the_src_catalogues_exists_with_the_same_text() {
    let ours = english();
    let mut checked = 0;
    for (feature, embedded) in EN_CATALOG_FILES {
        // The embedded copy must be the `$SRC` file; read the original through git when the commit is available.
        let from_git = std::process::Command::new("git")
            .args([
                "show",
                &format!("89f2a32:packages/i18n/catalogs/en/{feature}.json"),
            ])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
        let source = from_git.as_deref().unwrap_or(embedded);
        let theirs = parse_catalog(source).unwrap();
        assert!(!theirs.is_empty(), "{feature}");
        for (key, text) in &theirs {
            assert_eq!(ours.get(key), Some(text), "{feature}: {key}");
            checked += 1;
        }
    }
    assert_eq!(checked, 24, "browse 16 + common 8");
}

#[test]
fn a_catalogue_must_be_an_object_of_strings() {
    assert!(parse_catalog("{\"a\": \"b\"}").is_some());
    for bad in ["[]", "{\"a\": 1}", "not json", "{\"a\": {\"b\": \"c\"}}"] {
        assert!(parse_catalog(bad).is_none(), "{bad}");
    }
}
