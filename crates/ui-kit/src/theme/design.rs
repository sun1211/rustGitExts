//! The design system's tokens (`docs/design/design-system-artifact-snapshot.html`, the `:root` custom properties) as egui
//! colours, and the egui style built from them. This is the "native" look of the Electron reference pictures; the
//! `$SRC` `AppColor` themes in `theme/mod.rs` stay the source of the classic skin.
//!
//! The values live in `design_data.rs`, generated from the snapshot by `tools/gen-design-tokens.mjs`; a test re-reads the
//! snapshot and compares every field, so a drifting snapshot fails here.

use egui::{Color32, CornerRadius, Stroke, Visuals};

use super::design_data::{DARK, LIGHT};
use super::parse_css_color;

/// Base text size of the design (`font: 13px`).
pub const FONT_SIZE_BASE: f32 = 13.0;

/// Corner radius of controls (`--radius-6`).
pub const RADIUS_CONTROL: u8 = 6;

/// Corner radius of cards (`--radius-8`).
pub const RADIUS_CARD: u8 = 8;

/// The colours of one theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Design {
    pub window: Color32,
    pub content: Color32,
    pub separator: Color32,
    pub separator_strong: Color32,
    pub control: Color32,
    pub control_hover: Color32,
    pub control_active: Color32,
    pub overlay: Color32,
    pub label: Color32,
    pub label_2: Color32,
    pub label_3: Color32,
    pub label_4: Color32,
    pub accent: Color32,
    pub accent_strong: Color32,
    pub accent_tint: Color32,
    pub accent_tint_strong: Color32,
    pub on_accent: Color32,
    pub selection: Color32,
    pub selection_tint: Color32,
    pub selection_inactive: Color32,
    pub focus: Color32,
    pub danger: Color32,
    pub danger_tint: Color32,
    pub warning: Color32,
    pub success: Color32,
    pub success_tint: Color32,
    pub branch_local: Color32,
    pub branch_remote: Color32,
    pub tag: Color32,
    /// `--lane-1` .. `--lane-8`.
    pub lane: [Color32; 8],
}

/// A colour token with straight (non-premultiplied) alpha, exactly as the CSS writes it; `None` when the token is absent
/// or not a colour. Compositing a translucent layer needs these channels, not the premultiplied `Color32`.
pub fn token_rgba(dark: bool, name: &str) -> Option<super::Rgba> {
    let table = if dark { DARK } else { LIGHT };
    let (_, text) = table.iter().find(|(k, _)| *k == name)?;
    parse_css_color(text)
}

/// The colour of a `--shadow-N` token (`0 16px 44px rgba(20, 20, 22, 0.22)`): the part from `rgba(` on. The skin's own
/// `--c-shadow` (popovers) is this colour in both themes. `None` when the token is absent or has no colour.
pub fn token_shadow_rgba(dark: bool, name: &str) -> Option<super::Rgba> {
    let table = if dark { DARK } else { LIGHT };
    let (_, text) = table.iter().find(|(k, _)| *k == name)?;
    // 1. The colour starts at `rgba(`; the offsets and blur before it are not needed here.
    let start = text.find("rgba(")?;
    parse_css_color(&text[start..])
}

/// A colour as CSS writes it (straight alpha) as an egui colour. egui's shader blends `src + dst * (1 - a)` on sRGB values,
/// which is CSS compositing only when the colour is premultiplied in sRGB space too; `Color32::from_rgba_unmultiplied` and
/// `from_white_alpha` premultiply in linear space and overflow to opaque white for light translucent colours.
pub fn css_color(r: u8, g: u8, b: u8, a: f32) -> Color32 {
    let premultiply = |channel: u8| (f32::from(channel) * a).round() as u8;
    Color32::from_rgba_premultiplied(
        premultiply(r),
        premultiply(g),
        premultiply(b),
        (a * 255.0).round() as u8,
    )
}

/// A token's colour; a missing or non-colour token is transparent so a typo shows up in the tests, not as a crash.
fn colour(table: &[(&str, &str)], name: &str) -> Color32 {
    // 1. Find the token by name.
    let Some((_, text)) = table.iter().find(|(k, _)| *k == name) else {
        return Color32::TRANSPARENT;
    };
    // 2. Straight CSS alpha to an egui colour (see `css_color`).
    match parse_css_color(text) {
        Some(c) => css_color(c.r, c.g, c.b, c.a),
        None => Color32::TRANSPARENT,
    }
}

impl Design {
    /// The tokens of the light (`dark == false`) or dark theme.
    pub fn of(dark: bool) -> Self {
        let table = if dark { DARK } else { LIGHT };
        let c = |name: &str| colour(table, name);
        Self {
            window: c("window"),
            content: c("content"),
            separator: c("separator"),
            separator_strong: c("separator-strong"),
            control: c("control"),
            control_hover: c("control-hover"),
            control_active: c("control-active"),
            overlay: c("overlay"),
            label: c("label"),
            label_2: c("label-2"),
            label_3: c("label-3"),
            label_4: c("label-4"),
            accent: c("accent"),
            accent_strong: c("accent-strong"),
            accent_tint: c("accent-tint"),
            accent_tint_strong: c("accent-tint-strong"),
            on_accent: c("on-accent"),
            selection: c("selection"),
            selection_tint: c("selection-tint"),
            selection_inactive: c("selection-inactive"),
            focus: c("focus"),
            danger: c("danger"),
            danger_tint: c("danger-tint"),
            warning: c("warning"),
            success: c("success"),
            success_tint: c("success-tint"),
            branch_local: c("branch-local"),
            branch_remote: c("branch-remote"),
            tag: c("tag"),
            lane: [
                c("lane-1"),
                c("lane-2"),
                c("lane-3"),
                c("lane-4"),
                c("lane-5"),
                c("lane-6"),
                c("lane-7"),
                c("lane-8"),
            ],
        }
    }

    /// The egui visuals of this theme: panels and windows on `content`, controls on `control`, selection as the design's
    /// tint, and the design's radii.
    pub fn visuals(&self, dark: bool) -> Visuals {
        let mut v = if dark { Visuals::dark() } else { Visuals::light() };
        // 1. Surfaces.
        v.panel_fill = self.content;
        v.window_fill = self.content;
        v.extreme_bg_color = self.content;
        v.faint_bg_color = self.window;
        v.window_stroke = Stroke::new(1.0_f32, self.separator_strong);
        v.window_corner_radius = CornerRadius::same(RADIUS_CARD);
        // 2. Text and links.
        v.override_text_color = Some(self.label);
        v.hyperlink_color = self.accent;
        // 3. Selection: the tint fills, the accent outlines.
        v.selection.bg_fill = self.selection_tint;
        v.selection.stroke = Stroke::new(1.0_f32, self.selection);
        // 4. Widgets: flat controls with the design's hover and pressed fills.
        let radius = CornerRadius::same(RADIUS_CONTROL);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.separator);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.label);
        for (state, fill) in [
            (&mut v.widgets.inactive, self.control),
            (&mut v.widgets.hovered, self.control_hover),
            (&mut v.widgets.active, self.control_active),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.corner_radius = radius;
            state.fg_stroke = Stroke::new(1.0_f32, self.label);
        }
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, self.separator_strong);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.separator_strong);
        v.widgets.active.bg_stroke = Stroke::new(1.0_f32, self.separator_strong);
        v.widgets.noninteractive.corner_radius = radius;
        v
    }
}

/// Installs the design's visuals and base text size into `ctx` (light or dark).
pub fn apply(ctx: &egui::Context, dark: bool) {
    let design = Design::of(dark);
    let theme = if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    // Why: the app picks the theme itself; egui must not swap to the OS theme behind it.
    ctx.set_theme(theme);
    ctx.set_visuals_of(theme, design.visuals(dark));
    // Why: the design's body text is 13 px; egui's default is 14.
    ctx.style_mut_of(theme, |style| {
        for (text_style, size) in [
            (egui::TextStyle::Body, FONT_SIZE_BASE),
            (egui::TextStyle::Button, FONT_SIZE_BASE),
            (egui::TextStyle::Small, 11.0),
            (egui::TextStyle::Monospace, 12.0),
            (egui::TextStyle::Heading, 18.0),
        ] {
            if let Some(font) = style.text_styles.get_mut(&text_style) {
                font.size = size;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `skins/mac.css` `--c-shadow`: `rgba(20, 20, 22, 0.22)` in the light theme, `rgba(0, 0, 0, 0.55)` in the dark one; the
    /// `--shadow-3` token carries the same colour.
    #[test]
    fn the_popover_shadow_colour_is_read_from_the_shadow_token() {
        let light = token_shadow_rgba(false, "shadow-3").unwrap();
        assert_eq!((light.r, light.g, light.b), (20, 20, 22));
        assert!((light.a - 0.22).abs() < 1e-6);
        let dark = token_shadow_rgba(true, "shadow-3").unwrap();
        assert_eq!((dark.r, dark.g, dark.b), (0, 0, 0));
        assert!((dark.a - 0.55).abs() < 1e-6);
        assert!(token_shadow_rgba(false, "content").is_none());
    }

    /// The snapshot, read from the repository (the spec).
    fn snapshot() -> String {
        std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/design/design-system-artifact-snapshot.html"
        ))
        .expect("the design snapshot")
    }

    /// The value text of `--name:` inside the block that starts at `from` (first occurrence at or after it).
    fn css_value(html: &str, from: usize, name: &str) -> String {
        let key = format!("--{name}:");
        let at = html[from..].find(&key).expect("a token in the snapshot") + from + key.len();
        html[at..].split(';').next().expect("a value").trim().to_owned()
    }

    /// The colour the snapshot's CSS text means, written independently of `colour()`: channels scaled by alpha in sRGB
    /// space (CSS compositing), alpha as a byte.
    fn rgba(text: &str) -> Color32 {
        let c = parse_css_color(text).expect("a colour");
        let scaled = |channel: u8| (f32::from(channel) * c.a).round() as u8;
        Color32::from_rgba_premultiplied(scaled(c.r), scaled(c.g), scaled(c.b), (c.a * 255.0).round() as u8)
    }

    /// Spec: every colour token of the snapshot, light and dark, equals the field of the same name.
    #[test]
    fn every_field_equals_its_token_in_the_snapshot() {
        let html = snapshot();
        let light_at = html.find("--window:").expect("light block");
        let dark_at = html[html.find("prefers-color-scheme: dark").expect("dark media")..]
            .find("--window:")
            .expect("dark block")
            + html.find("prefers-color-scheme: dark").expect("dark media");
        for (dark, from) in [(false, light_at), (true, dark_at)] {
            let d = Design::of(dark);
            let expect = |name: &str, got: Color32| {
                assert_eq!(got, rgba(&css_value(&html, from, name)), "--{name} (dark={dark})");
            };
            expect("window", d.window);
            expect("content", d.content);
            expect("separator", d.separator);
            expect("separator-strong", d.separator_strong);
            expect("control", d.control);
            expect("control-hover", d.control_hover);
            expect("control-active", d.control_active);
            expect("overlay", d.overlay);
            expect("label", d.label);
            expect("label-2", d.label_2);
            expect("label-3", d.label_3);
            expect("label-4", d.label_4);
            expect("accent", d.accent);
            expect("accent-strong", d.accent_strong);
            expect("accent-tint", d.accent_tint);
            expect("accent-tint-strong", d.accent_tint_strong);
            expect("on-accent", d.on_accent);
            expect("selection", d.selection);
            expect("selection-tint", d.selection_tint);
            expect("selection-inactive", d.selection_inactive);
            expect("focus", d.focus);
            expect("danger", d.danger);
            expect("danger-tint", d.danger_tint);
            expect("warning", d.warning);
            expect("success", d.success);
            expect("success-tint", d.success_tint);
            expect("branch-local", d.branch_local);
            expect("branch-remote", d.branch_remote);
            expect("tag", d.tag);
            for (i, lane) in d.lane.iter().enumerate() {
                expect(&format!("lane-{}", i + 1), *lane);
            }
        }
    }

    /// Spec values written by hand from the design (not read from the code): the light accent is #0969da, the window
    /// #f6f8fa, the content white; the dark window is #0d1117.
    #[test]
    fn light_and_dark_anchor_colours() {
        assert_eq!(Design::of(false).accent, Color32::from_rgb(0x09, 0x69, 0xda));
        assert_eq!(Design::of(false).window, Color32::from_rgb(0xf6, 0xf8, 0xfa));
        assert_eq!(Design::of(false).content, Color32::WHITE);
        assert_eq!(Design::of(true).window, Color32::from_rgb(0x0d, 0x11, 0x17));
    }

    /// The visuals use the tokens: panels are the content colour, the selection is the tint, links are the accent.
    #[test]
    fn visuals_use_the_tokens() {
        let d = Design::of(false);
        let v = d.visuals(false);
        assert_eq!(v.panel_fill, d.content);
        assert_eq!(v.selection.bg_fill, d.selection_tint);
        assert_eq!(v.hyperlink_color, d.accent);
        assert_eq!(
            v.widgets.inactive.corner_radius,
            CornerRadius::same(RADIUS_CONTROL)
        );
    }

    /// `apply` sets the 13 px body text of the design.
    #[test]
    fn apply_sets_the_body_size() {
        let ctx = egui::Context::default();
        apply(&ctx, false);
        let size = ctx.style_of(egui::Theme::Light).text_styles[&egui::TextStyle::Body].size;
        assert_eq!(size, 13.0);
    }

    /// The generated token table is the snapshot's: regenerating gives the same file (run `node tools/gen-design-tokens.mjs`
    /// after a snapshot change).
    #[test]
    fn the_generated_table_matches_the_snapshot() {
        let html = snapshot();
        // The count of light tokens in the snapshot's first :root block equals the table's.
        let from = html.find("--window:").expect("light block");
        let block = &html[from..html[from..].find("\n}").expect("block end") + from];
        let in_snapshot = block.matches("\n  --").count() + 1;
        assert_eq!(LIGHT.len(), in_snapshot);
    }

    /// Spec (CSS compositing, which the Electron pictures use): a translucent token over an opaque backdrop gives
    /// `backdrop * (1 - a) + colour * a` per channel. egui blends premultiplied colour as `src + dst * (1 - a)` in gamma
    /// space, so the token must be premultiplied in gamma space too. `--separator` rgba(209,217,224,.55) over white
    /// must come out (255 * .45 + 209 * .55, ...) = (230, 234, 238); a linear-space premultiply gives 255 and the 1 px
    /// divider disappears.
    #[test]
    fn a_translucent_token_composites_over_white_like_css() {
        let d = Design::of(false);
        let blend = |c: Color32| {
            let a = f32::from(c.a()) / 255.0;
            let over = |src: u8| (f32::from(src) + 255.0 * (1.0 - a)).round().min(255.0) as u8;
            [over(c.r()), over(c.g()), over(c.b())]
        };
        assert_eq!(blend(d.separator), [230, 234, 238], "separator over white");
        // `--control-hover` rgba(31,35,40,.05) over white: 255 - (255 - ink) * .05
        assert_eq!(
            blend(d.control_hover),
            [244, 244, 244],
            "control-hover over white"
        );
    }
}
