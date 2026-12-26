//! P4-01 tokens. Ported: `packages/tokens/test/index.test.ts` (14 cases) + a differential test against what the real
//! `$SRC` functions return for all 8 theme/variation combinations (`fixtures/tokens/resolved.json`, see
//! `fixtures/README.md`) + colour-text parsing written from the spec.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_ui_kit::theme::{
    apply_refined_git_colors, graph_branch_colors, parse_css_color, resolve_original_palette, resolve_theme,
    to_css_custom_properties, to_original_css_properties, Rgba, APP_COLOR_KEYS, BUILT_IN_THEME_NAMES,
    ORIGINAL_APP_COLOR_NAMES,
};
use serde_json::Value;

fn palette(theme: &str, colorblind: bool) -> gx_ui_kit::theme::OriginalPalette {
    resolve_original_palette(theme, colorblind).unwrap()
}

// -- ported from tokens/test/index.test.ts -----------------------------------------------------------------------

#[test]
fn every_theme_defines_every_app_color_key() {
    for name in BUILT_IN_THEME_NAMES {
        let theme = resolve_theme(name, false).unwrap();
        for key in APP_COLOR_KEYS {
            assert!(!theme.get(key).unwrap().is_empty(), "{name}.{key}");
        }
        assert_eq!(theme.len(), APP_COLOR_KEYS.len());
    }
    assert_eq!(BUILT_IN_THEME_NAMES, ["light", "light+", "dark", "dark+"]);
}

#[test]
fn the_original_palette_covers_every_app_color_name_for_each_theme() {
    assert_eq!(ORIGINAL_APP_COLOR_NAMES.len(), 53);
    for theme in BUILT_IN_THEME_NAMES {
        let p = palette(theme, false);
        for name in ORIGINAL_APP_COLOR_NAMES {
            assert!(p.contains_key(name), "{theme}.{name}");
        }
    }
}

#[test]
fn the_original_light_graph_and_ref_colors_come_from_invariant_css() {
    let p = palette("light", false);
    let lanes: Vec<&str> = (1..=7)
        .map(|i| p[format!("GraphBranch{i}").as_str()].as_str())
        .collect();
    assert_eq!(
        lanes,
        ["#f064a0", "#78b4e6", "#24c221", "#a078f0", "#dd3228", "#1ac6a6", "#e7b00f"]
    );
    assert_eq!(p["GraphNonRelativeBranch"], "#d3d3d3");
    assert_eq!(
        [&p["Branch"], &p["RemoteBranch"], &p["Tag"], &p["OtherTag"]],
        ["#008000", "#8b0009", "#00008b", "#808080"]
    );
}

#[test]
fn dark_and_dark_plus_differ_where_the_original_css_differs() {
    let dark = palette("dark", false);
    assert_eq!(dark["GraphBranch1"], "#db5b93");
    assert_eq!(dark["GraphNonRelativeBranch"], "#707070");
    assert_eq!(dark["Branch"], "#7fe28a");
    assert_eq!(palette("dark+", false)["Branch"], "#00d76b");
    // dark+ imports dark, so what it does not override is dark's.
    assert_eq!(palette("dark+", false)["GraphBranch1"], "#db5b93");
    assert_eq!(palette("light+", false)["PanelBackground"], "#f3f3f3");
}

#[test]
fn the_colorblind_variation_replaces_values() {
    assert_eq!(palette("light", false)["RemoteBranch"], "#8b0009");
    assert_eq!(palette("light", true)["RemoteBranch"], "#0600a8");
    assert_eq!(palette("dark", true)["RemoteBranch"], "#0080ff");
}

#[test]
fn there_are_seven_lane_colors_because_graph_branch_8_is_unused() {
    assert_eq!(graph_branch_colors(&palette("light", false)).len(), 7);
    assert_eq!(graph_branch_colors(&palette("dark", false)).len(), 7);
}

#[test]
fn css_custom_properties_are_kebab_case_one_per_colour() {
    let dark = resolve_theme("dark", false).unwrap();
    let css = to_css_custom_properties(&dark);
    assert!(css.contains(&format!("--gitext-background: {};", dark["background"])));
    assert!(css.contains("--gitext-diff-added-background:"));
    assert!(css.contains("--gitext-graph-branch-7:"));
    assert_eq!(css.lines().count(), APP_COLOR_KEYS.len());
}

#[test]
fn original_names_become_gitext_app_properties_without_unused_slots() {
    let css = to_original_css_properties(&palette("light", false));
    assert!(css.contains("--gitext-app-graph-branch-1: #f064a0;"));
    assert!(css.contains("--gitext-app-ansi-terminal-red-back-normal: #ffc8c8;"));
    assert!(!css.contains("graph-branch-8"));
}

#[test]
fn refined_git_colors_replace_the_ref_and_graph_names_light_versus_dark() {
    let light = apply_refined_git_colors(&palette("light", false), false, false);
    assert_eq!(light["Branch"], "#1a7f37");
    assert_eq!(light["RemoteBranch"], "#0969da");
    assert_eq!(light["Tag"], "#805900");
    assert_eq!(light["OtherTag"], light["Tag"]);
    assert_eq!(light["GraphBranch1"], "#0969da");
    let dark = apply_refined_git_colors(&palette("dark", false), true, false);
    assert_eq!(dark["Branch"], "#3fb950");
    assert_eq!(dark["GraphBranch1"], "#58a6ff");
}

#[test]
fn refined_colors_leave_graph_branch_8_and_unrelated_names_alone() {
    let original = palette("light", false);
    let refined = apply_refined_git_colors(&original, false, false);
    for name in ["GraphBranch8", "AnsiTerminalGreenBackNormal", "PanelBackground"] {
        assert_eq!(refined[name], original[name], "{name}");
    }
}

#[test]
fn refined_colors_step_aside_under_colorblind() {
    let original = palette("light", true);
    assert_eq!(apply_refined_git_colors(&original, false, true), original);
}

#[test]
fn the_semantic_theme_uses_the_refined_palette_by_default_and_the_original_under_colorblind() {
    assert_eq!(resolve_theme("light", false).unwrap()["branchLocal"], "#1a7f37");
    assert_eq!(
        resolve_theme("dark", false).unwrap()["diffAddedForeground"],
        "#3fb950"
    );
    assert_eq!(
        resolve_theme("light", true).unwrap()["branchLocal"],
        palette("light", true)["Branch"]
    );
}

#[test]
fn all_nine_branch_family_colors_exist_in_every_theme() {
    for name in BUILT_IN_THEME_NAMES {
        let t = resolve_theme(name, false).unwrap();
        for key in [
            "branchFamilyMain",
            "branchFamilyFeature",
            "branchFamilyDocs",
            "branchFamilyMainBackground",
        ] {
            assert!(!t[key].is_empty(), "{name}.{key}");
        }
    }
}

// -- differential against the real $SRC output ----------------------------------------------------------------------

#[test]
fn matches_the_real_src_functions_for_all_eight_combinations() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/tokens/resolved.json")).unwrap();
    // The key list itself is the same, in the same order.
    let keys: Vec<&str> = fixture["appColorKeys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k.as_str().unwrap())
        .collect();
    assert_eq!(keys, APP_COLOR_KEYS);
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 8);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let cb = case["colorblind"].as_bool().unwrap();
        let label = format!("{name} colorblind={cb}");
        // semantic theme
        let theme = resolve_theme(name, cb).unwrap();
        for (key, want) in case["theme"].as_object().unwrap() {
            assert_eq!(theme[key.as_str()], want.as_str().unwrap(), "{label} theme.{key}");
        }
        // raw palette
        let pal = palette(name, cb);
        for (key, want) in case["palette"].as_object().unwrap() {
            assert_eq!(pal[key.as_str()], want.as_str().unwrap(), "{label} palette.{key}");
        }
        // refined
        let refined = apply_refined_git_colors(&pal, name.starts_with("dark"), cb);
        for (key, want) in case["refined"].as_object().unwrap() {
            assert_eq!(
                refined[key.as_str()],
                want.as_str().unwrap(),
                "{label} refined.{key}"
            );
        }
        // lanes and css text
        let lanes: Vec<&str> = case["lanes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(graph_branch_colors(&pal), lanes, "{label} lanes");
        assert_eq!(
            to_css_custom_properties(&theme),
            case["css"].as_str().unwrap(),
            "{label} css"
        );
        assert_eq!(
            to_original_css_properties(&pal),
            case["originalCss"].as_str().unwrap(),
            "{label} original css"
        );
    }
}

// -- colour text ---------------------------------------------------------------------------------------------------

#[test]
fn every_colour_the_tokens_hold_is_readable() {
    for name in BUILT_IN_THEME_NAMES {
        for cb in [false, true] {
            for (key, value) in resolve_theme(name, cb).unwrap() {
                assert!(parse_css_color(&value).is_some(), "{name} {cb} {key}: {value:?}");
            }
        }
    }
}

#[test]
fn colour_text_forms() {
    assert_eq!(
        parse_css_color("#0078d4"),
        Some(Rgba {
            r: 0,
            g: 120,
            b: 212,
            a: 1.0
        })
    );
    assert_eq!(
        parse_css_color("rgba(26, 127, 55, 0.12)"),
        Some(Rgba {
            r: 26,
            g: 127,
            b: 55,
            a: 0.12
        })
    );
    assert_eq!(
        parse_css_color("rgb(1, 2, 3)"),
        Some(Rgba {
            r: 1,
            g: 2,
            b: 3,
            a: 1.0
        })
    );
    for bad in [
        "",
        "#fff",
        "#12345g",
        "#1234567",
        "rgba(1,2,3)x",
        "rgba(256, 0, 0, 1)",
        "rgba(1, 2, 3, 1.5)",
        "red",
        "rgba(1, 2)",
    ] {
        assert_eq!(parse_css_color(bad), None, "{bad:?}");
    }
}
