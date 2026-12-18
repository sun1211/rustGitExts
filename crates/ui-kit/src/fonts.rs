//! Bundled UI fonts: Inter (SIL OFL, `assets/fonts/OFL-Inter.txt`), static instances of the variable font at weights
//! 400, 500 and 600, subset to Latin, Greek, Cyrillic and the symbols the UI uses. egui 0.31 cannot select a variable
//! font's axis, so each weight is its own family; egui's built-in faces stay behind them as fallbacks (emoji, CJK later).
//!
//! The design's type (`font: 13px -apple-system …`) is the system UI font; the Electron reference pictures were taken on
//! Linux where it falls back to an Inter-like face, so Inter is the face the pictures show (ATTRIBUTION in `assets/`).

use egui::{FontData, FontDefinitions, FontFamily};
use std::sync::Arc;

/// Name of the medium (500) family.
pub const MEDIUM: &str = "inter-medium";
/// Name of the semibold (600) family.
pub const SEMIBOLD: &str = "inter-semibold";

const REGULAR_BYTES: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
const MEDIUM_BYTES: &[u8] = include_bytes!("../../../assets/fonts/Inter-Medium.ttf");
const SEMIBOLD_BYTES: &[u8] = include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf");

/// The family for a weight the design uses: 500 and 600 have their own face, anything else is the regular proportional one.
pub fn weight_family(weight: u16) -> FontFamily {
    match weight {
        500 => FontFamily::Name(MEDIUM.into()),
        600 | 700 => FontFamily::Name(SEMIBOLD.into()),
        _ => FontFamily::Proportional,
    }
}

/// The font definitions: Inter first in the proportional family, the two heavier faces as named families that fall back to
/// the regular one, then egui's defaults.
pub fn definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    // 1. The three faces.
    for (name, bytes) in [
        ("inter-regular", REGULAR_BYTES),
        (MEDIUM, MEDIUM_BYTES),
        (SEMIBOLD, SEMIBOLD_BYTES),
    ] {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }
    // 2. Regular goes in front of egui's own proportional faces.
    if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
        list.insert(0, "inter-regular".to_owned());
    }
    // 3. A weight family is its face, then the regular chain (so a glyph Inter lacks still draws).
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for name in [MEDIUM, SEMIBOLD] {
        let mut chain = vec![name.to_owned()];
        chain.extend(fallback.iter().cloned());
        fonts.families.insert(FontFamily::Name(name.into()), chain);
    }
    fonts
}

/// Installs the fonts into `ctx`.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(definitions());
}

/// Inter's (ascent - descent) / units-per-em, the factor egui multiplies a font size by before rounding it to whole pixels
/// (`hhea` 1984 and -494 over 2048 units, equal in all three weights).
const HEIGHT_RATIO: f32 = 1.209_960_9;

/// The size egui really draws a font of `size` points at on a display of `pixels_per_point`: it rounds `size x ratio` to a whole
/// number of physical pixels, so a 12.5 px design comes out as 12.4 px and a 13.5 px design as 13.2 px.
pub fn drawn_size(size: f32, pixels_per_point: f32) -> f32 {
    (size * pixels_per_point * HEIGHT_RATIO).round() / (HEIGHT_RATIO * pixels_per_point)
}

/// `laid_out` (an egui text width) scaled back to what the text measures at its designed `size`. Layout that places something
/// after a text uses this, so the placement follows the design while only the glyphs take egui's step.
pub fn designed_width(laid_out: f32, size: f32, pixels_per_point: f32) -> f32 {
    laid_out * size / drawn_size(size, pixels_per_point)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec: Inter leads the proportional family, and weights 500 / 600 are their own families.
    #[test]
    fn inter_leads_and_heavier_weights_are_named_families() {
        let fonts = definitions();
        assert_eq!(fonts.families[&FontFamily::Proportional][0], "inter-regular");
        assert_eq!(fonts.families[&weight_family(600)][0], SEMIBOLD);
        assert_eq!(fonts.families[&weight_family(500)][0], MEDIUM);
        assert_eq!(weight_family(400), FontFamily::Proportional);
    }

    /// Spec: the subset keeps every character the screens draw: Latin with accents, Vietnamese, a bullet and a check.
    #[test]
    fn the_subset_draws_the_characters_the_screens_use() {
        let ctx = egui::Context::default();
        install(&ctx);
        // A frame is needed before fonts exist in the context.
        let _ = ctx.run(Default::default(), |ctx| {
            for text in ["Aa Bb 0123", "Tiếng Việt é ñ", "• … ✓ ✦", "Привет Ελληνικά"]
            {
                let galley = ctx.fonts(|f| {
                    f.layout_no_wrap(
                        text.to_owned(),
                        egui::FontId::new(13.0, weight_family(600)),
                        egui::Color32::BLACK,
                    )
                });
                assert!(galley.size().x > 0.0, "{text}");
            }
        });
    }

    /// Spec: Inter Regular is narrower per glyph than the semibold face at the same size? No - semibold is wider; the test
    /// proves the two faces really differ (a mix-up would make the headings look regular).
    #[test]
    fn semibold_is_wider_than_regular() {
        let ctx = egui::Context::default();
        install(&ctx);
        let mut widths = (0.0, 0.0);
        let _ = ctx.run(Default::default(), |ctx| {
            let width = |family: FontFamily| {
                ctx.fonts(|f| {
                    f.layout_no_wrap(
                        "Uncommitted changes".to_owned(),
                        egui::FontId::new(13.0, family),
                        egui::Color32::BLACK,
                    )
                    .size()
                    .x
                })
            };
            widths = (width(FontFamily::Proportional), width(weight_family(600)));
        });
        assert!(widths.1 > widths.0, "regular {} semibold {}", widths.0, widths.1);
    }

    /// egui draws a font at `round(size x (ascent - descent) / em)` height pixels, so sizes within one step collapse: at scale 1
    /// Inter's 12 px and 12.5 px both come out 12.40 px, 13 and 13.5 both 13.22 (measured: egui lays "No submodules" out 90.53
    /// px wide at 12 and at 12.5, and 98.97 px at 13 and at 13.5, while the font's own advances give 92.47 at 12.5 px).
    #[test]
    fn a_font_is_drawn_at_the_nearest_height_pixel_step() {
        let close = |a: f32, b: f32| (a - b).abs() < 0.01;
        assert!(close(drawn_size(12.0, 1.0), 12.40), "{}", drawn_size(12.0, 1.0));
        assert!(close(drawn_size(12.5, 1.0), 12.40));
        assert!(close(drawn_size(13.0, 1.0), 13.22));
        assert!(close(drawn_size(13.5, 1.0), 13.22));
        assert!(close(drawn_size(14.0, 1.0), 14.05));
    }

    /// The width a text has at its designed size: egui's laid-out width scaled back by designed / drawn. "No submodules" is 90.53
    /// px in egui at 12.5 px and 92 px in the Electron reference (`left-panel-empty-submodules-action` sits at x=168 = 66 + 92 + 10).
    #[test]
    fn a_laid_out_width_is_scaled_back_to_the_designed_size() {
        let designed = designed_width(90.53, 12.5, 1.0);
        assert!((designed - 92.0).abs() < 1.0, "{designed}");
        // A size egui draws exactly is left alone.
        assert!((designed_width(100.0, 14.05, 1.0) - 100.0).abs() < 0.5);
    }
}
