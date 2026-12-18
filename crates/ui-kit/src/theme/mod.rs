//! Design tokens: the colours of the four built-in themes (light, light+, dark, dark+), the `colorblind` variation, the
//! original's `AppColor` palette and the graph lane colours.
//!
//! Ported: `$SRC` `packages/tokens/src/index.ts` (logic) and `original-palette.ts` (data, generated into
//! `original_palette.rs` by `tools/gen-tokens.mjs`). Spacing, radius and type scale are NOT here: `$SRC` keeps them in the
//! renderer's CSS, so they arrive with the widgets that use them (P4-02).
//!
//! A colour is read by name (`AppColorKey` string) from [`resolve_theme`]; the result is checked against what the real
//! `$SRC` function returns for all 8 theme/variation combinations (`fixtures/tokens/resolved.json`).

mod design_data;
mod original_palette;

pub mod design;

use std::collections::BTreeMap;

pub use original_palette::{OriginalTheme, ORIGINAL_APP_COLOR_NAMES, ORIGINAL_THEMES};

/// One themeable colour slot of the semantic theme, in `$SRC` order.
pub const APP_COLOR_KEYS: [&str; 59] = [
    "background",
    "backgroundAlt",
    "backgroundRaised",
    "foreground",
    "foregroundMuted",
    "border",
    "borderSubtle",
    "accent",
    "accentForeground",
    "accentSubtle",
    "accentInactive",
    "authoredHighlight",
    "highlightOccurrences",
    "editorBackground",
    "lineNumberBackground",
    "link",
    "overlay",
    "danger",
    "dangerSubtle",
    "dangerBorder",
    "warning",
    "success",
    "branchLocal",
    "branchRemote",
    "tag",
    "tagOther",
    "diffAddedBackground",
    "diffAddedForeground",
    "diffRemovedBackground",
    "diffRemovedForeground",
    "diffContextForeground",
    "diffHunkHeaderBackground",
    "diffHunkHeaderForeground",
    "graphBranch1",
    "graphBranch2",
    "graphBranch3",
    "graphBranch4",
    "graphBranch5",
    "graphBranch6",
    "graphBranch7",
    "graphNonRelative",
    "branchFamilyMain",
    "branchFamilyDevelop",
    "branchFamilyFeature",
    "branchFamilyRelease",
    "branchFamilyHotfix",
    "branchFamilyBugfix",
    "branchFamilyChore",
    "branchFamilyRefactor",
    "branchFamilyDocs",
    "branchFamilyMainBackground",
    "branchFamilyDevelopBackground",
    "branchFamilyFeatureBackground",
    "branchFamilyReleaseBackground",
    "branchFamilyHotfixBackground",
    "branchFamilyBugfixBackground",
    "branchFamilyChoreBackground",
    "branchFamilyRefactorBackground",
    "branchFamilyDocsBackground",
];

/// The four built-in themes.
pub const BUILT_IN_THEME_NAMES: [&str; 4] = ["light", "light+", "dark", "dark+"];

/// A complete colour assignment: every [`APP_COLOR_KEYS`] entry maps to a CSS colour text.
pub type AppColorTheme = BTreeMap<&'static str, String>;

/// An original palette: AppColor name -> CSS colour text (empty text = an unused slot such as `GraphBranch8`).
pub type OriginalPalette = BTreeMap<&'static str, String>;

/// A colour with straight (non-premultiplied) alpha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    /// 0.0 transparent .. 1.0 opaque.
    pub a: f32,
}

/// Reads the two forms the tokens use: `#rrggbb` and `rgba(r, g, b, a)`; anything else (including "") is `None`.
pub fn parse_css_color(text: &str) -> Option<Rgba> {
    let text = text.trim();
    // 1. `#rrggbb`: exactly six hex digits.
    if let Some(hex) = text.strip_prefix('#') {
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        return Some(Rgba {
            r: byte(0)?,
            g: byte(2)?,
            b: byte(4)?,
            a: 1.0,
        });
    }
    // 2. `rgba(r, g, b, a)` (or `rgb(r, g, b)`): numbers separated by commas.
    let inner = text
        .strip_prefix("rgba(")
        .or_else(|| text.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    if parts.len() != 3 && parts.len() != 4 {
        return None;
    }
    let channel = |i: usize| parts[i].parse::<u8>().ok();
    let a = match parts.get(3) {
        Some(alpha) => alpha.parse::<f32>().ok().filter(|v| (0.0..=1.0).contains(v))?,
        None => 1.0,
    };
    Some(Rgba {
        r: channel(0)?,
        g: channel(1)?,
        b: channel(2)?,
        a,
    })
}

/// The theme record of the original palette by name.
fn original_theme(name: &str) -> Option<&'static OriginalTheme> {
    ORIGINAL_THEMES.iter().find(|t| t.name == name)
}

/// The palette of a theme with the colorblind variation's alternative values applied (the original's `GetBy`).
pub fn resolve_original_palette(theme: &str, colorblind: bool) -> Option<OriginalPalette> {
    let record = original_theme(theme)?;
    let mut palette: OriginalPalette = record.colors.iter().map(|(k, v)| (*k, (*v).to_owned())).collect();
    // The variation's values replace the base ones.
    if colorblind {
        for (k, v) in record.colorblind {
            palette.insert(k, (*v).to_owned());
        }
    }
    Some(palette)
}

/// Git-domain colours of the design system (a deliberate departure from `$ORIG` for these colours, as in `$SRC`).
struct Refined {
    branch_local: &'static str,
    branch_remote: &'static str,
    tag: &'static str,
    diff_added_background: &'static str,
    diff_added_foreground: &'static str,
    diff_removed_background: &'static str,
    diff_removed_foreground: &'static str,
    diff_hunk_header_background: &'static str,
    graph_branch: [&'static str; 7],
    family: [&'static str; 9],
    family_background: [&'static str; 9],
}

/// Branch family names in the order of `family`.
const FAMILIES: [&str; 9] = [
    "Main", "Develop", "Feature", "Release", "Hotfix", "Bugfix", "Chore", "Refactor", "Docs",
];

const REFINED_LIGHT: Refined = Refined {
    branch_local: "#1a7f37",
    branch_remote: "#0969da",
    tag: "#805900",
    diff_added_background: "rgba(26, 127, 55, 0.12)",
    diff_added_foreground: "#1a7f37",
    diff_removed_background: "rgba(209, 36, 47, 0.10)",
    diff_removed_foreground: "#d1242f",
    diff_hunk_header_background: "#ddf4ff",
    graph_branch: [
        "#0969da", "#8250df", "#d1242f", "#bc4c00", "#1a7f37", "#bf4b8a", "#c4432b",
    ],
    family: [
        "#1a7f37", "#0969da", "#8250df", "#9a6700", "#d1242f", "#bc4c00", "#57606a", "#c4432b", "#bf4b8a",
    ],
    family_background: [
        "#dafbe1", "#ddf4ff", "#fbefff", "#fff8c5", "#ffebe9", "#fff1e5", "#eaeef2", "#fff0eb", "#ffeff7",
    ],
};

const REFINED_DARK: Refined = Refined {
    branch_local: "#3fb950",
    branch_remote: "#58a6ff",
    tag: "#d4a72c",
    diff_added_background: "rgba(63, 185, 80, 0.14)",
    diff_added_foreground: "#3fb950",
    diff_removed_background: "rgba(248, 81, 73, 0.13)",
    diff_removed_foreground: "#f85149",
    diff_hunk_header_background: "#1f354d",
    graph_branch: [
        "#58a6ff", "#a371f7", "#f85149", "#db6d28", "#3fb950", "#db61a2", "#f78166",
    ],
    family: [
        "#3fb950", "#58a6ff", "#a371f7", "#e3b341", "#f85149", "#db6d28", "#8b949e", "#f78166", "#db61a2",
    ],
    family_background: [
        "rgba(63, 185, 80, 0.16)",
        "rgba(88, 166, 255, 0.16)",
        "rgba(163, 113, 247, 0.16)",
        "rgba(227, 179, 65, 0.16)",
        "rgba(248, 81, 73, 0.16)",
        "rgba(219, 109, 40, 0.16)",
        "rgba(139, 148, 158, 0.16)",
        "rgba(247, 129, 102, 0.16)",
        "rgba(219, 97, 162, 0.16)",
    ],
};

/// Surfaces, borders, accent and muted text the original takes from Windows' `SystemColors`.
struct System {
    background: &'static str,
    background_alt: &'static str,
    background_raised: &'static str,
    foreground: &'static str,
    foreground_muted: &'static str,
    border: &'static str,
    border_subtle: &'static str,
    accent: &'static str,
    accent_foreground: &'static str,
    link: &'static str,
    overlay: &'static str,
    diff_context_foreground: &'static str,
    diff_hunk_header_foreground: &'static str,
}

const SYSTEM_LIGHT: System = System {
    background: "#ffffff",
    background_alt: "#f5f5f5",
    background_raised: "#ffffff",
    foreground: "#1a1a1a",
    foreground_muted: "#5a5a5a",
    border: "#d4d4d4",
    border_subtle: "#e6e6e6",
    accent: "#0078d4",
    accent_foreground: "#ffffff",
    link: "#0078d4",
    overlay: "rgba(26, 26, 26, 0.45)",
    diff_context_foreground: "#1a1a1a",
    diff_hunk_header_foreground: "#5a5a5a",
};

const SYSTEM_DARK: System = System {
    background: "#1e1e1e",
    background_alt: "#252526",
    background_raised: "#2d2d2d",
    foreground: "#e4e4e4",
    foreground_muted: "#9d9d9d",
    border: "#3f3f3f",
    border_subtle: "#333333",
    accent: "#4cc2ff",
    accent_foreground: "#1e1e1e",
    link: "#4cc2ff",
    overlay: "rgba(0, 0, 0, 0.6)",
    diff_context_foreground: "#e4e4e4",
    diff_hunk_header_foreground: "#9d9d9d",
};

/// Replaces the ref and graph-lane names of a raw palette with the design-system values, unless colorblind (that
/// variation's original values are colourblind-safe and the refined palette has no variant of its own).
pub fn apply_refined_git_colors(
    palette: &OriginalPalette,
    is_dark: bool,
    is_colorblind: bool,
) -> OriginalPalette {
    let mut result = palette.clone();
    if is_colorblind {
        return result;
    }
    let refined = if is_dark { &REFINED_DARK } else { &REFINED_LIGHT };
    for (name, value) in [
        ("Branch", refined.branch_local),
        ("RemoteBranch", refined.branch_remote),
        ("Tag", refined.tag),
        ("OtherTag", refined.tag),
        ("GraphBranch1", refined.graph_branch[0]),
        ("GraphBranch2", refined.graph_branch[1]),
        ("GraphBranch3", refined.graph_branch[2]),
        ("GraphBranch4", refined.graph_branch[3]),
        ("GraphBranch5", refined.graph_branch[4]),
        ("GraphBranch6", refined.graph_branch[5]),
        ("GraphBranch7", refined.graph_branch[6]),
    ] {
        if let Some(slot) = result.get_mut(name) {
            *slot = value.to_owned();
        }
    }
    result
}

/// Builds the semantic theme: the original's colours wherever it has one, the system slots elsewhere. `None` for a name
/// that is not a built-in theme.
pub fn resolve_theme(name: &str, colorblind: bool) -> Option<AppColorTheme> {
    let p = resolve_original_palette(name, colorblind)?;
    let is_dark = name.starts_with("dark");
    let is_plus = name.ends_with('+');
    let system = if is_dark { &SYSTEM_DARK } else { &SYSTEM_LIGHT };
    let refined = if is_dark { &REFINED_DARK } else { &REFINED_LIGHT };
    let get = |key: &str| p.get(key).cloned().unwrap_or_default();
    // Under colorblind the original's value stays; otherwise the refined one wins.
    let pick = |original: &str, refined: &str| {
        if colorblind {
            get(original)
        } else {
            refined.to_owned()
        }
    };
    let mut t = AppColorTheme::new();
    let mut set = |key: &'static str, value: String| {
        t.insert(key, value);
    };
    let s = |v: &str| v.to_owned();
    set(
        "background",
        if is_plus {
            get("PanelBackground")
        } else {
            s(system.background)
        },
    );
    set(
        "backgroundAlt",
        if is_plus {
            get("LineNumberBackground")
        } else {
            s(system.background_alt)
        },
    );
    set("backgroundRaised", s(system.background_raised));
    set("foreground", s(system.foreground));
    set("foregroundMuted", s(system.foreground_muted));
    set("border", s(system.border));
    set("borderSubtle", s(system.border_subtle));
    set("accent", s(system.accent));
    set("accentForeground", s(system.accent_foreground));
    set("link", s(system.link));
    set("overlay", s(system.overlay));
    set("diffContextForeground", s(system.diff_context_foreground));
    set("diffHunkHeaderForeground", s(system.diff_hunk_header_foreground));
    set("accentSubtle", get("Selection"));
    set("accentInactive", get("InactiveSelectionHighlight"));
    set("authoredHighlight", get("AuthoredHighlight"));
    set("highlightOccurrences", get("HighlightAllOccurences"));
    set("editorBackground", get("EditorBackground"));
    set("lineNumberBackground", get("LineNumberBackground"));
    set("danger", get("AnsiTerminalRedForeNormal"));
    set("dangerSubtle", get("AnsiTerminalRedBackNormal"));
    set("dangerBorder", get("AnsiTerminalRedBackBold"));
    set("warning", get("AnsiTerminalYellowForeNormal"));
    set("success", get("AnsiTerminalGreenForeNormal"));
    set("branchLocal", pick("Branch", refined.branch_local));
    set("branchRemote", pick("RemoteBranch", refined.branch_remote));
    set("tag", pick("Tag", refined.tag));
    set("tagOther", pick("OtherTag", refined.tag));
    set(
        "diffAddedBackground",
        pick("AnsiTerminalGreenBackNormal", refined.diff_added_background),
    );
    set(
        "diffAddedForeground",
        pick("AnsiTerminalGreenForeBold", refined.diff_added_foreground),
    );
    set(
        "diffRemovedBackground",
        pick("AnsiTerminalRedBackNormal", refined.diff_removed_background),
    );
    set(
        "diffRemovedForeground",
        pick("AnsiTerminalRedForeBold", refined.diff_removed_foreground),
    );
    set(
        "diffHunkHeaderBackground",
        pick("DiffSection", refined.diff_hunk_header_background),
    );
    let lanes = [
        "graphBranch1",
        "graphBranch2",
        "graphBranch3",
        "graphBranch4",
        "graphBranch5",
        "graphBranch6",
        "graphBranch7",
    ];
    let originals = [
        "GraphBranch1",
        "GraphBranch2",
        "GraphBranch3",
        "GraphBranch4",
        "GraphBranch5",
        "GraphBranch6",
        "GraphBranch7",
    ];
    for i in 0..7 {
        set(lanes[i], pick(originals[i], refined.graph_branch[i]));
    }
    set("graphNonRelative", get("GraphNonRelativeBranch"));
    // The nine branch families come from the refined palette in every variation.
    let family_keys = [
        "branchFamilyMain",
        "branchFamilyDevelop",
        "branchFamilyFeature",
        "branchFamilyRelease",
        "branchFamilyHotfix",
        "branchFamilyBugfix",
        "branchFamilyChore",
        "branchFamilyRefactor",
        "branchFamilyDocs",
    ];
    let background_keys = [
        "branchFamilyMainBackground",
        "branchFamilyDevelopBackground",
        "branchFamilyFeatureBackground",
        "branchFamilyReleaseBackground",
        "branchFamilyHotfixBackground",
        "branchFamilyBugfixBackground",
        "branchFamilyChoreBackground",
        "branchFamilyRefactorBackground",
        "branchFamilyDocsBackground",
    ];
    for i in 0..FAMILIES.len() {
        set(family_keys[i], s(refined.family[i]));
        set(background_keys[i], s(refined.family_background[i]));
    }
    Some(t)
}

/// The graph's lane colours in slot order; empty slots are skipped, duplicates dropped, and fewer than four distinct
/// colours falls back to four bright ones (as `$SRC`).
pub fn graph_branch_colors(palette: &OriginalPalette) -> Vec<String> {
    let mut unique: Vec<String> = Vec::new();
    for name in ORIGINAL_APP_COLOR_NAMES {
        // Only `GraphBranch<digits>` names are lanes.
        let is_lane = name
            .strip_prefix("GraphBranch")
            .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()));
        let color = palette.get(name).cloned().unwrap_or_default();
        if is_lane && !color.is_empty() && !unique.contains(&color) {
            unique.push(color);
        }
    }
    if unique.len() < 4 {
        return ["#00ffff", "#ff00ff", "#ffff00", "#00ff00"]
            .map(str::to_owned)
            .to_vec();
    }
    unique
}

/// `camelCase` -> `camel-case` the way `$SRC` does it (`graphBranch1` -> `graph-branch-1`).
fn to_kebab_case(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        // A hyphen goes before an upper-case letter or digit that follows a lower-case letter, and between two capitals.
        let prev = i.checked_sub(1).map(|j| chars[j]);
        let next_is_upper = chars.get(i + 1).is_some_and(char::is_ascii_uppercase);
        if let Some(p) = prev {
            if p.is_ascii_lowercase() && (c.is_ascii_uppercase() || c.is_ascii_digit()) {
                out.push('-');
            }
        }
        out.push(c.to_ascii_lowercase());
        if c.is_ascii_uppercase() && next_is_upper {
            out.push('-');
        }
    }
    out
}

/// `  --gitext-<kebab-key>: <value>;` per colour, one per line, in [`APP_COLOR_KEYS`] order.
pub fn to_css_custom_properties(theme: &AppColorTheme) -> String {
    APP_COLOR_KEYS
        .iter()
        .map(|key| {
            format!(
                "  --gitext-{}: {};",
                to_kebab_case(key),
                theme.get(key).map_or("", String::as_str)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Every non-empty original colour as `  --gitext-app-<kebab-name>: <value>;`.
pub fn to_original_css_properties(palette: &OriginalPalette) -> String {
    ORIGINAL_APP_COLOR_NAMES
        .iter()
        .filter(|name| palette.get(*name).is_some_and(|v| !v.is_empty()))
        .map(|name| format!("  --gitext-app-{}: {};", to_kebab_case(name), palette[name]))
        .collect::<Vec<_>>()
        .join("\n")
}
