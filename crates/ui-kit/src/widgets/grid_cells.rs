//! Small painted cells of the revision grid: the rounded ref pill, the ahead/behind badge and the initials avatar. Geometry
//! comes from `apps/desktop/src/renderer/mac.css` (`.ref-label`), `styles.css` (`.grid-tracking-badge`, `.avatar`) and was
//! checked against the reference picture `003-browse-commit-selected.png` (the `v1.0` tag pill is 50 x 18 px).

use egui::{epaint::CornerRadiusF32, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};

use super::native::paint_icon;
use crate::fonts::weight_family;

/// Height of a ref pill.
pub const PILL_HEIGHT: f32 = 18.0;
/// Space left of a pill's content.
pub const PILL_PAD_LEFT: f32 = 6.0;
/// Space right of a pill's content.
pub const PILL_PAD_RIGHT: f32 = 7.0;
/// The tag and HEAD arrow glyph.
pub const PILL_ICON: f32 = 11.0;
/// Gap between a pill's glyph and its text.
pub const PILL_GAP: f32 = 4.0;
/// Pill and badge text size.
pub const PILL_FONT: f32 = 11.0;
/// A pill's longest width before its text is cut with an ellipsis.
pub const PILL_MAX_WIDTH: f32 = 220.0;
/// Gap between two pills.
pub const PILLS_GAP: f32 = 3.0;
/// Gap between the last pill and the subject.
pub const SUBJECT_GAP: f32 = 4.0;
/// Height of an ahead/behind badge.
pub const BADGE_HEIGHT: f32 = 16.0;
/// The author avatar's diameter in the grid.
pub const AVATAR_SIZE: f32 = 18.0;

/// A pill's width for a text of `text_width`, with the glyph when it has one, capped at [`PILL_MAX_WIDTH`].
pub fn pill_width(text_width: f32, has_icon: bool) -> f32 {
    let icon = if has_icon { PILL_ICON + PILL_GAP } else { 0.0 };
    (PILL_PAD_LEFT + icon + text_width + PILL_PAD_RIGHT).min(PILL_MAX_WIDTH)
}

/// The width a pill of `text` takes on the row: its text measured at the design size (egui draws 11 px text at a whole-pixel
/// step, a little narrower, but a pill is followed by other pills and the subject, which must sit where the design puts them).
pub fn pill_extent(ui: &Ui, text: &str, icon: PillIcon) -> f32 {
    let font = FontId::new(PILL_FONT, weight_family(600));
    let drawn = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
        .size()
        .x;
    let designed = crate::fonts::designed_width(drawn, PILL_FONT, ui.ctx().pixels_per_point());
    pill_width(designed, icon != PillIcon::None)
}

/// The width an ahead/behind badge of `text` takes on the row (design-size text, see [`pill_extent`]).
pub fn badge_extent(ui: &Ui, text: &str) -> f32 {
    let font = FontId::new(PILL_FONT, weight_family(600));
    let drawn = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
        .size()
        .x;
    badge_width(crate::fonts::designed_width(
        drawn,
        PILL_FONT,
        ui.ctx().pixels_per_point(),
    ))
}

/// Width of an ahead/behind badge: 5 px padding each side plus the 1 px border.
pub fn badge_width(text_width: f32) -> f32 {
    text_width + 10.0 + 2.0
}

/// How a pill is coloured.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PillColors {
    pub text: Color32,
    pub fill: Color32,
}

/// What a pill shows in front of its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PillIcon {
    None,
    /// The tag glyph of tag pills.
    Tag,
    /// The up arrow of the solid HEAD pill.
    Arrow,
}

impl PillIcon {
    fn name(self) -> Option<&'static str> {
        match self {
            PillIcon::None => None,
            PillIcon::Tag => Some("pill-tag"),
            PillIcon::Arrow => Some("pill-arrow-up"),
        }
    }
}

/// Draws a pill with its top-left corner at `min`, bold 11 px text, and returns its width.
pub fn paint_pill(ui: &Ui, min: Pos2, text: &str, icon: PillIcon, colors: PillColors) -> f32 {
    let painter = ui.painter();
    // 1. Measure the text, then the pill around it.
    let font = FontId::new(PILL_FONT, weight_family(600));
    let galley = painter.layout_no_wrap(text.to_owned(), font, colors.text);
    let width = pill_extent(ui, text, icon);
    let rect = Rect::from_min_size(min, Vec2::new(width, PILL_HEIGHT));
    // 2. The rounded fill (fully rounded ends).
    painter.rect_filled(rect, PILL_HEIGHT / 2.0, colors.fill);
    // 3. The glyph, then the text vertically centred.
    let mut x = rect.left() + PILL_PAD_LEFT;
    if let Some(name) = icon.name() {
        paint_icon(ui, name, Pos2::new(x, rect.center().y), PILL_ICON, colors.text);
        x += PILL_ICON + PILL_GAP;
    }
    painter.galley(
        Pos2::new(x, rect.center().y - galley.size().y / 2.0),
        galley,
        colors.text,
    );
    width
}

/// Draws an ahead/behind badge (tinted fill, 45 % border) with its top-left corner at `min`; returns its width.
pub fn paint_badge(ui: &Ui, min: Pos2, text: &str, ink: Color32, fill: Color32, border: Color32) -> f32 {
    let painter = ui.painter();
    let font = FontId::new(PILL_FONT, weight_family(600));
    let galley = painter.layout_no_wrap(text.to_owned(), font, ink);
    let width = badge_extent(ui, text);
    let rect = Rect::from_min_size(min, Vec2::new(width, BADGE_HEIGHT));
    painter.rect_filled(rect, 5.0, fill);
    painter.rect_stroke(
        rect,
        CornerRadiusF32::same(5.0_f32),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    painter.galley(
        Pos2::new(rect.left() + 6.0, rect.center().y - galley.size().y / 2.0),
        galley,
        ink,
    );
    width
}

/// `format.ts` `initialsOf`: the first letter of the first and of the last word, upper-cased; "?" for an empty name.
pub fn initials_of(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let first = words.first().and_then(|w| w.chars().next()).unwrap_or('?');
    let second = if words.len() > 1 {
        words.last().and_then(|w| w.chars().next())
    } else {
        None
    };
    let mut text = String::new();
    text.extend(first.to_uppercase());
    if let Some(second) = second {
        text.extend(second.to_uppercase());
    }
    text
}

/// `format.ts` `hueFromString`: a deterministic number below 360 for a name.
pub fn hue_of(name: &str) -> u32 {
    let mut hash: u32 = 0;
    for character in name.encode_utf16() {
        hash = (hash * 31 + u32::from(character)) % 360;
    }
    hash
}

/// The lane colour index (0..7) of an author's avatar (`avatar.tsx`: `hue % 7`).
pub fn avatar_lane(name: &str) -> usize {
    (hue_of(name) % 7) as usize
}

/// The avatar's initials size for its diameter (`getAvatarFontSize`).
pub fn avatar_font_size(size: f32) -> f32 {
    if size == 20.0 {
        9.0
    } else if size == 22.0 {
        10.0
    } else if size == 34.0 {
        13.0
    } else {
        (size * 0.42).round()
    }
}

/// Draws the initials avatar: a filled circle with white bold initials.
pub fn paint_avatar(painter: &Painter, center: Pos2, size: f32, name: &str, fill: Color32) {
    painter.circle_filled(center, size / 2.0, fill);
    let font = FontId::new(avatar_font_size(size), weight_family(600));
    painter.text(
        center,
        egui::Align2::CENTER_CENTER,
        initials_of(name),
        font,
        Color32::WHITE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_width(text: &str, size: f32, weight: u16) -> f32 {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        let mut width = 0.0;
        let _ = ctx.run(Default::default(), |ctx| {
            width = ctx.fonts(|f| {
                f.layout_no_wrap(
                    text.to_owned(),
                    FontId::new(size, weight_family(weight)),
                    Color32::BLACK,
                )
                .size()
                .x
            });
        });
        width
    }

    // Reference picture 003, measured on the "Add app module" row: the `v1.0` tag pill covers x 333..382 and y 313..330 of
    // a row that starts at y 306: 50 px wide and 18 px high, 7 px below the row's top.
    #[test]
    fn the_tag_pill_is_fifty_by_eighteen_pixels() {
        let width = pill_width(text_width("v1.0", PILL_FONT, 600), true);
        assert_eq!(PILL_HEIGHT, 18.0);
        // Inter's 11 px semibold design size is drawn at egui's whole-pixel step, so a pixel of slack.
        assert!((width - 50.0).abs() <= 1.0, "tag pill width {width}");
    }

    // Spec `.ref-label`: padding 0 7px 0 6px, a pill without a glyph has no glyph gap.
    #[test]
    fn a_pill_without_a_glyph_is_text_plus_thirteen_pixels() {
        assert_eq!(pill_width(30.0, false), 43.0);
        assert_eq!(pill_width(30.0, true), 58.0);
    }

    // Spec `.ref-label { max-width: 220px }`.
    #[test]
    fn a_long_ref_name_is_capped_at_220_pixels() {
        assert_eq!(pill_width(400.0, false), 220.0);
    }

    // Spec `.grid-tracking-badge`: padding 0 5px plus a 1 px border each side.
    #[test]
    fn a_badge_adds_ten_pixels_of_padding_and_two_of_border() {
        assert_eq!(badge_width(40.0), 52.0);
    }

    // Spec `format.ts` `initialsOf`.
    #[test]
    fn initials_are_the_first_and_last_word() {
        assert_eq!(initials_of("Demo Dev"), "DD");
        assert_eq!(initials_of("  ada  "), "A");
        assert_eq!(initials_of("Ada B Lovelace"), "AL");
        assert_eq!(initials_of(""), "?");
    }

    // Spec `format.ts` `hueFromString`: hash = (hash * 31 + code) % 360 per character; `avatar.tsx`: lane = hue % 7.
    #[test]
    fn the_avatar_colour_is_a_hash_of_the_name() {
        // "Demo Dev": worked by hand with the recurrence from the original.
        let mut hash = 0u32;
        for c in "Demo Dev".chars() {
            hash = (hash * 31 + c as u32) % 360;
        }
        assert_eq!(hue_of("Demo Dev"), hash);
        assert_eq!(avatar_lane("Demo Dev"), (hash % 7) as usize);
        assert_eq!(hue_of(""), 0);
    }

    // Spec `getAvatarFontSize`: 20 -> 9, 22 -> 10, 34 -> 13, otherwise 42 % of the size.
    #[test]
    fn the_avatar_font_follows_the_design_sizes() {
        assert_eq!(
            [
                avatar_font_size(20.0),
                avatar_font_size(22.0),
                avatar_font_size(34.0)
            ],
            [9.0, 10.0, 13.0]
        );
        assert_eq!(avatar_font_size(18.0), 8.0);
    }
}
