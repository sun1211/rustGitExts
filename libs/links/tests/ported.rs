//! Tests ported from `$SRC` `packages/core/test/features/{external-links,avatars}` plus edge cases the originals leave out.
// Test code asserts with unwrap/expect/panic: a failure must stop the test with a message.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_links::avatar_sources::*;
use gx_links::links::*;
use gx_links::md5::md5_hex;

fn github() -> LinkDefinition {
    LinkDefinition {
        name: "gh".into(),
        category: "GitHub".into(),
        enabled: true,
        search_in: vec![LinkSearchTarget::Message],
        search_pattern: "#\\d+".into(),
        nested_pattern: "\\d+".into(),
        url_template: "https://x/issues/{0}".into(),
    }
}

fn context(message: &str, local: &[&str], remote: &[&str]) -> LinkContext {
    LinkContext {
        message: message.into(),
        local_branches: local.iter().map(|s| (*s).into()).collect(),
        remote_branches: remote.iter().map(|s| (*s).into()).collect(),
    }
}

fn link(caption: &str, url: &str) -> RevisionLink {
    RevisionLink {
        caption: caption.into(),
        url: url.into(),
    }
}

// ---------------------------------------------------------------- links (3 ported)

#[test]
fn links_turn_issue_ids_in_the_message_into_links_once_each() {
    let links = find_revision_links(&[github()], &context("Fix #12 and #12 and #7", &[], &[]));
    assert_eq!(
        links,
        [
            link("#12", "https://x/issues/12"),
            link("#7", "https://x/issues/7")
        ]
    );
}

#[test]
fn links_search_branches_and_skip_disabled_and_invalid_rules() {
    let jira = LinkDefinition {
        name: "jira".into(),
        search_in: vec![LinkSearchTarget::LocalBranch],
        search_pattern: "[A-Z]+-\\d+".into(),
        nested_pattern: String::new(),
        url_template: "https://j/{0}".into(),
        ..github()
    };
    let ctx = context("#5", &["feature/ABC-42-thing"], &[]);
    assert_eq!(
        find_revision_links(std::slice::from_ref(&jira), &ctx),
        [link("ABC-42", "https://j/ABC-42")]
    );
    assert!(find_revision_links(
        &[LinkDefinition {
            enabled: false,
            ..jira.clone()
        }],
        &ctx
    )
    .is_empty());
    assert!(find_revision_links(
        &[LinkDefinition {
            search_pattern: "(".into(),
            ..jira
        }],
        &ctx
    )
    .is_empty());
}

#[test]
fn links_parse_stored_definitions_and_ignore_junk() {
    let stored =
        serde_json::to_string(&serde_json::json!([serde_json::to_value(github()).unwrap(), {"nope": 1}]))
            .unwrap();
    assert_eq!(parse_link_definitions(Some(&stored)), [github()]);
    assert!(parse_link_definitions(Some("not json")).is_empty());
    assert!(parse_link_definitions(None).is_empty());
}

#[test]
fn links_edge_empty_storage_and_non_arrays() {
    assert!(parse_link_definitions(Some("")).is_empty());
    assert!(parse_link_definitions(Some("{}")).is_empty());
    assert!(parse_link_definitions(Some("null")).is_empty());
}

#[test]
fn links_edge_placeholders_groups_and_leading_zeros() {
    // {1} and {2} are the search pattern's own groups; {0} is the token; {00} is group 0 (the whole match)
    let rule = LinkDefinition {
        search_pattern: "([A-Z]+)-(\\d+)".into(),
        nested_pattern: String::new(),
        url_template: "u/{1}/{2}/{0}/{00}/{3}/{x}/{/{".into(),
        ..github()
    };
    let found = find_revision_links(&[rule], &context("AB-12", &[], &[]));
    assert_eq!(found, [link("AB-12", "u/AB/12/AB-12/AB-12//{x}/{/{")]);
    // An absurdly large group number is simply absent
    let huge = LinkDefinition {
        url_template: "a{99999999999999999999}b".into(),
        ..github()
    };
    assert_eq!(
        find_revision_links(&[huge], &context("#1", &[], &[]))[0].url,
        "ab"
    );
}

#[test]
fn links_edge_nested_pattern_that_does_not_match_or_does_not_compile_keeps_the_whole_match() {
    let no_inner = LinkDefinition {
        nested_pattern: "[a-z]+".into(),
        ..github()
    };
    assert_eq!(
        find_revision_links(&[no_inner], &context("#12", &[], &[]))[0].url,
        "https://x/issues/#12"
    );
    let broken = LinkDefinition {
        nested_pattern: "(".into(),
        ..github()
    };
    assert_eq!(
        find_revision_links(&[broken], &context("#12", &[], &[]))[0].url,
        "https://x/issues/#12"
    );
}

#[test]
fn links_edge_same_url_keeps_first_place_and_last_caption() {
    // `a*` matches emptily everywhere and finally at the end; every match has the same URL, so one link remains,
    // and it carries the LAST caption (a JS `Map.set` on an existing key replaces the value, not the position)
    let rule = LinkDefinition {
        search_pattern: "x?".into(),
        nested_pattern: String::new(),
        url_template: "u".into(),
        ..github()
    };
    assert_eq!(
        find_revision_links(std::slice::from_ref(&rule), &context("fix", &[], &[])),
        [link("", "u")]
    );
    // Order across rules: the first URL stays first even if a later rule repeats it
    let first = LinkDefinition {
        search_pattern: "a".into(),
        nested_pattern: String::new(),
        url_template: "one".into(),
        ..github()
    };
    let second = LinkDefinition {
        search_pattern: "b".into(),
        url_template: "two".into(),
        ..first.clone()
    };
    let again = LinkDefinition {
        search_pattern: "c".into(),
        url_template: "one".into(),
        ..first.clone()
    };
    assert_eq!(
        find_revision_links(&[first, second, again], &context("abc", &[], &[])),
        [link("c", "one"), link("b", "two")]
    );
}

#[test]
fn links_edge_rules_without_pattern_or_template_do_nothing_and_branch_order_is_message_local_remote() {
    let ctx = context("m1", &["l1"], &["r1"]);
    let all = LinkDefinition {
        search_in: vec![
            LinkSearchTarget::RemoteBranch,
            LinkSearchTarget::LocalBranch,
            LinkSearchTarget::Message,
        ],
        search_pattern: "[a-z]\\d".into(),
        nested_pattern: String::new(),
        url_template: "{0}".into(),
        ..github()
    };
    let captions: Vec<String> = find_revision_links(std::slice::from_ref(&all), &ctx)
        .into_iter()
        .map(|l| l.caption)
        .collect();
    assert_eq!(captions, ["m1", "l1", "r1"]);
    assert!(find_revision_links(
        &[LinkDefinition {
            search_pattern: String::new(),
            ..all.clone()
        }],
        &ctx
    )
    .is_empty());
    assert!(find_revision_links(
        &[LinkDefinition {
            url_template: String::new(),
            ..all.clone()
        }],
        &ctx
    )
    .is_empty());
    assert!(find_revision_links(
        &[LinkDefinition {
            search_in: vec![],
            ..all
        }],
        &ctx
    )
    .is_empty());
}

#[test]
fn links_edge_engine_limits_are_skipped_like_an_invalid_regex() {
    // DEVIATION (documented in links.rs): look-around and back-references do not compile on the Rust engine
    let look = LinkDefinition {
        search_pattern: "(?=#)#\\d+".into(),
        ..github()
    };
    assert!(find_revision_links(&[look], &context("#12", &[], &[])).is_empty());
    let back = LinkDefinition {
        search_pattern: "(a)\\1".into(),
        ..github()
    };
    assert!(find_revision_links(&[back], &context("aa", &[], &[])).is_empty());
}

#[test]
fn links_edge_anchors_see_the_whole_text_while_iterating() {
    // `^` must only match at the very start, even when the search resumes after an earlier match
    let rule = LinkDefinition {
        search_pattern: "^a|b".into(),
        nested_pattern: String::new(),
        url_template: "{0}{0}".into(),
        ..github()
    };
    let captions: Vec<String> = find_revision_links(&[rule], &context("abab", &[], &[]))
        .into_iter()
        .map(|l| l.caption)
        .collect();
    assert_eq!(captions, ["a", "b"]);
}

#[test]
fn links_templates_find_github_and_jira_links() {
    let found = find_revision_links(
        &link_templates(),
        &context("Fix #12 ABC-7", &["feature/XY1-33"], &[]),
    );
    assert_eq!(
        found,
        [
            link("#12", "https://github.com/OWNER/REPO/issues/12"),
            link("ABC-7", "https://YOURCOMPANY.atlassian.net/browse/ABC-7"),
            link("XY1-33", "https://YOURCOMPANY.atlassian.net/browse/XY1-33")
        ]
    );
}

// ---------------------------------------------------------------- avatar sources (10 ported)

#[test]
fn avatar_github_resolves_the_id_plus_login_shape() {
    assert_eq!(
        get_github_avatar_url("12345+octocat@users.noreply.github.com", 64).as_deref(),
        Some("https://avatars.githubusercontent.com/u/12345?v=4&s=64")
    );
}

#[test]
fn avatar_github_resolves_the_legacy_login_shape() {
    assert_eq!(
        get_github_avatar_url("octocat@users.noreply.github.com", 64).as_deref(),
        Some("https://github.com/octocat.png?size=64")
    );
}

#[test]
fn avatar_github_is_case_insensitive_and_honors_a_size() {
    assert_eq!(
        get_github_avatar_url("12345+Octocat@USERS.NOREPLY.GITHUB.COM", 32).as_deref(),
        Some("https://avatars.githubusercontent.com/u/12345?v=4&s=32")
    );
}

#[test]
fn avatar_github_is_none_for_other_emails() {
    assert_eq!(get_github_avatar_url("octocat@example.com", 64), None);
}

#[test]
fn avatar_gravatar_hashes_the_trimmed_lowercased_email() {
    assert_eq!(
        get_gravatar_url(" Test@Example.com ", 64),
        "https://www.gravatar.com/avatar/55502f40dc8b7c769880b10874abc9d0?s=64&d=404"
    );
}

#[test]
fn avatar_candidates_list_github_before_gravatar_for_noreply() {
    let email = "12345+octocat@users.noreply.github.com";
    assert_eq!(
        get_avatar_url_candidates(Some(email), 64),
        [
            "https://avatars.githubusercontent.com/u/12345?v=4&s=64".to_owned(),
            get_gravatar_url(email, 64)
        ]
    );
}

#[test]
fn avatar_candidates_ask_github_by_email_then_gravatar() {
    let email = "octocat@example.com";
    assert_eq!(
        get_avatar_url_candidates(Some(email), 64),
        [
            get_github_email_avatar_url(email, 64),
            get_gravatar_url(email, 64)
        ]
    );
}

#[test]
fn avatar_candidates_are_empty_without_an_email() {
    assert!(get_avatar_url_candidates(None, 64).is_empty());
    assert!(get_avatar_url_candidates(Some(""), 64).is_empty());
    assert!(get_avatar_url_candidates(Some("   "), 64).is_empty());
}

#[test]
fn avatar_identicon_flags_the_unscaled_420px_fallback() {
    let url = get_github_email_avatar_url("a@b.c", 64);
    assert!(is_github_identicon(&url, 420, 64));
}

#[test]
fn avatar_identicon_accepts_scaled_pictures_and_other_hosts() {
    let url = get_github_email_avatar_url("a@b.c", 64);
    assert!(!is_github_identicon(&url, 64, 64));
    assert!(!is_github_identicon(&get_gravatar_url("a@b.c", 64), 420, 64));
    // Asking for 420 yourself is not an identicon
    assert!(!is_github_identicon(&url, 420, 420));
}

#[test]
fn avatar_edge_noreply_shapes() {
    // "digits+" only counts as an id when a login follows it
    assert_eq!(
        get_github_avatar_url("12+@users.noreply.github.com", 64).as_deref(),
        Some("https://github.com/12+.png?size=64")
    );
    assert_eq!(
        get_github_avatar_url("1+2+x@users.noreply.github.com", 64).as_deref(),
        Some("https://avatars.githubusercontent.com/u/1?v=4&s=64")
    );
    // No login, an extra '@', a longer domain, and a Kelvin sign standing in for "k" are all rejected
    assert_eq!(get_github_avatar_url("@users.noreply.github.com", 64), None);
    assert_eq!(get_github_avatar_url("a@b@users.noreply.github.com", 64), None);
    assert_eq!(
        get_github_avatar_url("a@users.noreply.github.com.evil.com", 64),
        None
    );
    assert_eq!(
        get_github_avatar_url("a@users.noreply.gith\u{75}b.co\u{212a}", 64),
        None
    );
    // Surrounding JS white space (BOM, NBSP) is trimmed first
    assert!(get_github_avatar_url("\u{feff}a@users.noreply.github.com\u{a0}", 64).is_some());
}

#[test]
fn avatar_edge_email_lookup_percent_encodes_like_encode_uri_component() {
    assert_eq!(
        get_github_email_avatar_url("a+b@x.com", 8),
        "https://avatars.githubusercontent.com/u/e?email=a%2Bb%40x.com&s=8"
    );
    assert_eq!(
        get_github_email_avatar_url("é 😀'()*!~-_.", 8),
        "https://avatars.githubusercontent.com/u/e?email=%C3%A9%20%F0%9F%98%80'()*!~-_.&s=8"
    );
}

// ---------------------------------------------------------------- md5 (3 ported)

#[test]
fn md5_matches_the_rfc_1321_vectors() {
    assert_eq!(md5_hex(""), "d41d8cd98f00b204e9800998ecf8427e");
    assert_eq!(md5_hex("abc"), "900150983cd24fb0d6963f7d28e17f72");
    assert_eq!(
        md5_hex("The quick brown fox jumps over the lazy dog"),
        "9e107d9d372bb6826bd81d3542a419d6"
    );
}

#[test]
fn md5_matches_a_known_gravatar_hash() {
    assert_eq!(md5_hex("test@example.com"), "55502f40dc8b7c769880b10874abc9d0");
}

#[test]
fn md5_handles_inputs_around_the_block_boundary() {
    assert_eq!(md5_hex(&"a".repeat(63)), "b06521f39153d618550606be297466d5");
    assert_eq!(md5_hex(&"a".repeat(64)), "014842d480b571495a4a0363793f7367");
    assert_eq!(md5_hex(&"a".repeat(65)), "c743a45e0d2e6a95cb859adae0248435");
}

#[test]
fn md5_edge_remaining_rfc_vectors_and_multibyte_text() {
    assert_eq!(md5_hex("a"), "0cc175b9c0f1b6a831c399e269772661");
    assert_eq!(md5_hex("message digest"), "f96b697d7cb7938d525a2f31aaf161d0");
    assert_eq!(
        md5_hex("abcdefghijklmnopqrstuvwxyz"),
        "c3fcd3d76192e4007dfb496cca67e13b"
    );
    assert_eq!(
        md5_hex("12345678901234567890123456789012345678901234567890123456789012345678901234567890"),
        "57edf4a22be3c955ac49da2e2107b67a"
    );
}
