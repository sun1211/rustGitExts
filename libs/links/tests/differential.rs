// Integration-test file: failing loudly is the intended behaviour, so the product-code lints against
// unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Differential test (P2-06): replays what the REAL `$SRC` links code produced (`fixtures/links/cases.json`, made by
//! `fixtures/links/export.ts`): MD5, every avatar URL, stored link definitions and revision-link matching.

use gx_links::avatar_sources::*;
use gx_links::links::*;
use gx_links::md5::md5_hex;
use serde_json::Value;

fn load() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/links/cases.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn text(json: &Value, key: &str) -> String {
    json[key].as_str().unwrap().to_owned()
}

fn strings(json: &Value) -> Vec<String> {
    json.as_array()
        .unwrap()
        .iter()
        .map(|item| item.as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn md5_matches_src() {
    let cases = load();
    let list = cases["md5"].as_array().unwrap();
    assert!(list.len() > 300);
    for case in list {
        assert_eq!(
            md5_hex(case["text"].as_str().unwrap()),
            text(case, "hash"),
            "{:?}",
            case["text"]
        );
    }
}

#[test]
fn avatar_urls_match_src() {
    let cases = load();
    let list = cases["avatars"].as_array().unwrap();
    assert!(list.iter().any(|c| !c["github"].is_null()) && list.iter().any(|c| c["github"].is_null()));
    for case in list {
        let email = text(case, "email");
        let size = case["size"]
            .as_u64()
            .map_or(DEFAULT_AVATAR_SIZE, |value| value as u32);
        let width = case["width"].as_u64().unwrap() as u32;
        assert_eq!(
            get_github_avatar_url(&email, size),
            case["github"].as_str().map(str::to_owned),
            "github {email:?} {size}"
        );
        let github_email = get_github_email_avatar_url(&email, size);
        assert_eq!(github_email, text(case, "githubEmail"), "githubEmail {email:?}");
        assert_eq!(
            get_gravatar_url(&email, size),
            text(case, "gravatar"),
            "gravatar {email:?}"
        );
        assert_eq!(
            get_avatar_url_candidates(Some(&email), size),
            strings(&case["candidates"]),
            "candidates {email:?}"
        );
        assert_eq!(
            is_github_identicon(&github_email, width, size),
            case["identicon"].as_bool().unwrap(),
            "identicon {email:?}"
        );
    }
    for expected in cases["noEmail"].as_array().unwrap() {
        assert!(expected.as_array().unwrap().is_empty());
    }
    assert!(get_avatar_url_candidates(None, 64).is_empty());
}

#[test]
fn stored_definitions_match_src() {
    let cases = load();
    for case in cases["definitions"].as_array().unwrap() {
        let parsed = parse_link_definitions(case["text"].as_str());
        // `$SRC` keeps `searchIn` entries it does not understand; the port drops them, so compare through the known ones
        let expected: Vec<Value> = case["parsed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| {
                let mut item = item.clone();
                let known: Vec<Value> = item["searchIn"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|v| matches!(v.as_str(), Some("message" | "localBranch" | "remoteBranch")))
                    .cloned()
                    .collect();
                item["searchIn"] = Value::Array(known);
                item
            })
            .collect();
        assert_eq!(
            serde_json::to_value(&parsed).unwrap(),
            Value::Array(expected),
            "{:?}",
            case["text"]
        );
    }
}

#[test]
fn revision_links_match_src() {
    let cases = load();
    let list = cases["links"].as_array().unwrap();
    assert!(list.iter().any(|c| !c["links"].as_array().unwrap().is_empty()));
    for case in list {
        let rules: Vec<LinkDefinition> = serde_json::from_value(case["rules"].clone()).unwrap();
        let context = LinkContext {
            message: text(&case["context"], "message"),
            local_branches: strings(&case["context"]["localBranches"]),
            remote_branches: strings(&case["context"]["remoteBranches"]),
        };
        let expected: Vec<RevisionLink> = serde_json::from_value(case["links"].clone()).unwrap();
        assert_eq!(
            find_revision_links(&rules, &context),
            expected,
            "{:?} in {:?}",
            case["rules"],
            case["context"]
        );
    }
    // The shipped starter definitions find the same links
    let templates: Vec<LinkDefinition> =
        serde_json::from_value(cases["templates"]["templates"].clone()).unwrap();
    assert_eq!(link_templates(), templates);
    let context = LinkContext {
        message: "Fix #12 ABC-7".into(),
        local_branches: vec!["feature/XY1-33".into()],
        remote_branches: vec!["origin/ZZ-1".into()],
    };
    let expected: Vec<RevisionLink> = serde_json::from_value(cases["templates"]["found"].clone()).unwrap();
    assert_eq!(find_revision_links(&templates, &context), expected);
}
