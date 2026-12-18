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
}
