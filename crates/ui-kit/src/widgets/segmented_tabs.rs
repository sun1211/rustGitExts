//! The lower pane's tab strip: a pill group on a quiet track, the active pill raised (`$SRC` `tab-control.tsx` with
//! `variant="segmented"`, skin `packages/ui-dom/src/skins/mac.css` `.ui-tabs-segmented`).

use egui::accesskit::Role;
use egui::{Align2, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use super::a11y::{name, tag};
use super::native::{button_shadow, paint_icon, Tone};
use crate::fonts::{designed_width, weight_family};
use crate::theme::design::Design;

/// A tab's height.
pub const TAB_HEIGHT: f32 = 26.0;
/// A tab's text size (weight 500).
pub const TAB_FONT: f32 = 13.0;
/// The glyph in front of the title.
const TAB_ICON: f32 = 14.0;
/// Space between the glyph and the title.
const TAB_ICON_GAP: f32 = 5.0;
/// Space left and right of a tab's content.
const TAB_PAD: f32 = 13.0;
/// The track's padding and the gap between tabs.
const TRACK_PAD: f32 = 2.0;
const TAB_GAP: f32 = 2.0;
/// The track's margin from the pane's left edge and from its top.
const TRACK_MARGIN_X: f32 = 12.0;
const TRACK_MARGIN_TOP: f32 = 4.0;
const TRACK_RADIUS: f32 = 7.0;
const TAB_RADIUS: f32 = 5.0;

/// One tab: its test id (`tab-commit`), its title and its glyph.
#[derive(Clone, Copy, Debug)]
pub struct SegTab<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub icon: &'a str,
}

/// A tab's width for a title of `text_width`, with its glyph.
pub fn tab_width(text_width: f32) -> f32 {
    tab_width_for(text_width, true)
}

/// A tab's width for a title of `text_width`; without a glyph it is the text plus the padding on both sides.
pub fn tab_width_for(text_width: f32, has_icon: bool) -> f32 {
    let icon = if has_icon { TAB_ICON + TAB_ICON_GAP } else { 0.0 };
    TAB_PAD + icon + text_width + TAB_PAD
}

/// The track around tabs of these widths with its top-left corner at `min`.
pub fn group_track(min: Pos2, widths: &[f32]) -> Rect {
    // 1. Tabs side by side with a gap, inside the track's padding on every side.
    let gaps = TAB_GAP * widths.len().saturating_sub(1) as f32;
    let inner: f32 = widths.iter().sum::<f32>() + gaps;
    Rect::from_min_size(
        min,
        Vec2::new(inner + 2.0 * TRACK_PAD, TAB_HEIGHT + 2.0 * TRACK_PAD),
    )
}

/// The track of a pane's tab strip, with `pane_min` the pane's top-left corner (just under its border).
pub fn track_rect(pane_min: Pos2, widths: &[f32]) -> Rect {
    group_track(
        Pos2::new(pane_min.x + TRACK_MARGIN_X, pane_min.y + TRACK_MARGIN_TOP),
        widths,
    )
}

/// Each tab's rectangle inside `track`.
pub fn tab_rects(track: Rect, widths: &[f32]) -> Vec<Rect> {
    let mut x = track.min.x + TRACK_PAD;
    let y = track.min.y + TRACK_PAD;
    widths
        .iter()
        .map(|&w| {
            let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, TAB_HEIGHT));
            x += w + TAB_GAP;
            rect
        })
        .collect()
}

/// The title's width at the design size (egui draws 13 px text at a whole-pixel step; the layout follows the design).
fn title_width(ui: &Ui, title: &str) -> f32 {
    let font = FontId::new(TAB_FONT, weight_family(500));
    let laid_out = ui
        .painter()
        .layout_no_wrap(title.to_owned(), font, egui::Color32::BLACK)
        .size()
        .x;
    designed_width(laid_out, TAB_FONT, ui.ctx().pixels_per_point())
}

/// Draws the strip with `pane_min` the pane's top-left corner under its border; returns the index clicked, if any, and the track.
pub fn segmented_tabs(
    ui: &mut Ui,
    pane_min: Pos2,
    tabs: &[SegTab<'_>],
    selected: usize,
) -> (Option<usize>, Rect) {
    let widths = tab_widths(ui, tabs);
    let track = track_rect(pane_min, &widths);
    (paint_group(ui, track, &widths, tabs, selected, 0.0, true), track)
}

/// Draws a segmented group with its track's top-left corner at `min` (no pane margin); returns the index clicked, if any, and
/// the track. A tab whose `icon` is empty has no glyph. `label_dy` moves every title (a toolbar's strip sits its text a pixel apart from
/// the pane strip's: the Commit dialog's viewer toolbar, picture 020).
pub fn segmented_group(
    ui: &mut Ui,
    min: Pos2,
    tabs: &[SegTab<'_>],
    selected: usize,
    label_dy: f32,
) -> (Option<usize>, Rect) {
    let widths = tab_widths(ui, tabs);
    let track = group_track(min, &widths);
    (
        paint_group(ui, track, &widths, tabs, selected, label_dy, false),
        track,
    )
}

/// Each tab's width from its title and whether it has a glyph.
fn tab_widths(ui: &Ui, tabs: &[SegTab<'_>]) -> Vec<f32> {
    tabs.iter()
        .map(|t| tab_width_for(title_width(ui, t.title), !t.icon.is_empty()))
        .collect()
}

/// The track, the raised selected tab and every tab's glyph and title; returns the index clicked. A `strip` is a row of tabs (`TabControl`:
/// one stop for the Tab key, the arrows go along it), otherwise it is a group of choices (`SegmentedControl`: each is a radio button).
fn paint_group(
    ui: &mut Ui,
    track: Rect,
    widths: &[f32],
    tabs: &[SegTab<'_>],
    selected: usize,
    label_dy: f32,
    strip: bool,
) -> Option<usize> {
    let d = Design::of(ui.visuals().dark_mode);
    ui.painter().rect_filled(track, TRACK_RADIUS, d.label_4);
    let mut clicked = None;
    for (index, (tab, rect)) in tabs.iter().zip(tab_rects(track, widths)).enumerate() {
        let on = index == selected;
        // Only the chosen tab of a strip takes the keyboard.
        let sense = if strip && !on {
            Sense::CLICK
        } else {
            Sense::click()
        };
        let response = ui.interact(rect, ui.id().with(tab.id), sense);
        tag(ui.ctx(), &response, Some(tab.id));
        name(ui.ctx(), &response, tab.title);
        if strip {
            crate::widgets::a11y::role(ui.ctx(), &response, Role::Tab);
            crate::widgets::a11y::chosen(ui.ctx(), &response, on);
        } else {
            crate::widgets::a11y::role(ui.ctx(), &response, Role::RadioButton);
            crate::widgets::a11y::toggled(ui.ctx(), &response, on);
        }
        // 1. The raised pill for the selected tab, the hover tint for the others.
        if on {
            if let Some(shadow) = button_shadow(&d, Tone::Default) {
                ui.painter().add(shadow.as_shape(rect, TAB_RADIUS));
            }
            ui.painter()
                .rect(rect, TAB_RADIUS, d.content, Stroke::NONE, StrokeKind::Inside);
        } else if response.hovered() {
            ui.painter().rect_filled(rect, TAB_RADIUS, d.control_hover);
        }
        // The keyboard goes along with the choice.
        if strip && on {
            let next = crate::widgets::a11y::tab_keys(ui.ctx(), ui.id(), &response, index, tabs.len());
            clicked = next.or(clicked);
        }
        // 2. Glyph (when there is one) and title.
        let ink = if on { d.label } else { d.label_2 };
        let mut text_x = rect.min.x + TAB_PAD;
        if !tab.icon.is_empty() {
            paint_icon(ui, tab.icon, Pos2::new(text_x, rect.center().y), TAB_ICON, ink);
            text_x += TAB_ICON + TAB_ICON_GAP;
        }
        ui.painter().text(
            Pos2::new(text_x, rect.center().y + label_dy),
            Align2::LEFT_CENTER,
            tab.title,
            FontId::new(TAB_FONT, weight_family(500)),
            ink,
        );
        if response.clicked() {
            clicked = Some(index);
        }
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Color32, FontId};

    fn text_width(text: &str) -> f32 {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        let mut width = 0.0;
        let _ = ctx.run(Default::default(), |ctx| {
            width = ctx.fonts(|f| {
                f.layout_no_wrap(
                    text.to_owned(),
                    FontId::new(TAB_FONT, crate::fonts::weight_family(500)),
                    Color32::BLACK,
                )
                .size()
                .x
            });
        });
        // The widget places things by the design-size width, not egui's whole-pixel-step width.
        crate::fonts::designed_width(width, TAB_FONT, 1.0)
    }

    // Reference dump 004: `tab-commit` 93 wide, `tab-diff` 67, `tab-tree` 95, all 26 high. The widths are the text plus
    // 13 px padding each side, a 14 px icon and a 5 px gap (skin `.ui-tabs-segmented .ui-tab`).
    #[test]
    fn the_tabs_are_as_wide_as_the_reference_dump() {
        for (title, want) in [("Commit", 93.0), ("Diff", 67.0), ("File tree", 95.0)] {
            let got = tab_width(text_width(title));
            // A pixel of slack for the browser's kerning and rounding.
            assert!((got - want).abs() <= 1.0, "{title}: {got} vs {want}");
        }
        assert_eq!(TAB_HEIGHT, 26.0);
    }

    // Reference dump 005: `diff-layout` 1029,521 130x30 holds `diff-layout-unified` 71 wide and `diff-layout-split` 53 wide, both
    // 26 high at y 523: the same strip without glyphs (a tab without one is the text plus 13 px each side).
    #[test]
    fn a_tab_without_a_glyph_is_the_text_plus_twenty_six_pixels() {
        assert_eq!(tab_width_for(30.0, false), 56.0);
        assert_eq!(tab_width_for(30.0, true), 30.0 + 26.0 + 14.0 + 5.0);
        for (title, want) in [("Unified", 71.0), ("Split", 53.0)] {
            let got = tab_width_for(text_width(title), false);
            assert!((got - want).abs() <= 1.0, "{title}: {got} vs {want}");
        }
        let widths = [71.0, 53.0];
        let track = group_track(egui::pos2(1029.0, 521.0), &widths);
        assert_eq!(
            track,
            Rect::from_min_size(egui::pos2(1029.0, 521.0), Vec2::new(130.0, 30.0))
        );
        assert_eq!(tab_rects(track, &widths)[0].min, egui::pos2(1031.0, 523.0));
    }

    // Skin: the track has 2 px padding and a 2 px gap, 12 px / 4 px margins; the dump has the first tab at x 275 (strip at
    // 261 + 12 = 273, + 2 padding) and y 480 (473 + 1 border + 4 margin + 2 padding).
    #[test]
    fn the_tabs_sit_inside_the_track_with_padding_and_gaps() {
        let track = track_rect(egui::pos2(261.0, 474.0), &[93.0, 67.0, 95.0]);
        assert_eq!(track.min, egui::pos2(273.0, 478.0));
        assert_eq!(track.height(), 30.0);
        let tabs = tab_rects(track, &[93.0, 67.0, 95.0]);
        assert_eq!(tabs[0].min, egui::pos2(275.0, 480.0));
        assert_eq!(tabs[1].min.x, 275.0 + 93.0 + 2.0);
        assert_eq!(tabs[2].min.x, 275.0 + 93.0 + 2.0 + 67.0 + 2.0);
        assert_eq!(track.width(), 2.0 * 2.0 + 93.0 + 67.0 + 95.0 + 2.0 * 2.0);
    }

    /// Spec `.ui-tab-selected { background: var(--content) }`: the chosen tab lies on a raised pill, the others on the bare track.
    #[test]
    fn only_the_chosen_tab_has_the_raised_pill() {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        let pill = Design::of(false).content;
        let mut placed = Rect::NOTHING;
        let mut run = || {
            ctx.run(egui::RawInput::default(), |ctx| {
                ctx.set_visuals(egui::Visuals::light());
                egui::CentralPanel::default().show(ctx, |ui| {
                    let tabs =
                        [("one", "One"), ("two", "Two")].map(|(id, title)| SegTab { id, title, icon: "" });
                    placed = segmented_tabs(ui, Pos2::new(50.0, 50.0), &tabs, 1).1;
                });
            })
        };
        // The fonts are there from the second frame on.
        run();
        let shapes = run().shapes;
        let pills: Vec<Rect> = shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Rect(r) if r.fill == pill && placed.contains_rect(r.rect) => Some(r.rect),
                _ => None,
            })
            .collect();
        assert_eq!(pills.len(), 1, "{pills:?}");
        assert!(
            pills[0].center().x > placed.center().x,
            "the second tab is the chosen one"
        );
    }
}
