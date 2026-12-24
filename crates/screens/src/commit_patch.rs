//! The Commit dialog's viewer body with its apply controls (spec `file-viewer.tsx` `HunkView`, `DiffLineRow`, `renderApplyBar`; CSS
//! `styles.css` and `mac.css` `.diff-hunk-header`, `.diff-line`, `.diff-line-checkbox`, `.stage-bar`): a header per hunk with its
//! "Stage hunk" button, a row per line with a checkbox on the changed ones, and the accent bar "N selected lines" under the body.

use egui::{Color32, FontFamily, FontId, Pos2, Rect, ScrollArea, Sense, Ui, Vec2};
use gx_diff_model::{DiffLineKind, ParsedDiff};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::choice;
use gx_ui_kit::widgets::native::{button_auto_width, native_button_at, paint_icon_at, NativeButton, Tone};

use crate::patch_apply::{apply_label, bar_text, hunk_label, is_change, Picked};

/// `.diff-line` (mac): 19 px high.
const LINE_HEIGHT: f32 = 19.0;
/// `.diff-hunk-header` (mac): 3 px above and below the 18 px button.
const HEADER_HEIGHT: f32 = 24.0;
/// The checkbox column: a 15 px box with 3 px on each side, 2 px from the row's top.
const BOX: f32 = 15.0;
const BOX_MARGIN: f32 = 3.0;
const BOX_TOP: f32 = 2.0;
const CHECK_COLUMN: f32 = BOX + 2.0 * BOX_MARGIN;
/// `.diff-line-number` (mac): 42 px, the text 8 px from the right edge.
const NUMBER: f32 = 42.0;
const NUMBER_PAD: f32 = 8.0;
/// `.diff-line-marker` (mac): 18 px, centred.
const MARKER: f32 = 18.0;
/// The text's room to the right (`.diff-line-content`).
const CONTENT_PAD: f32 = 8.0;
/// `.file-viewer-apply` and `.stage-bar`: 10 px under a 38 px bar (8 px of padding around the 22 px button).
const BAR_HEIGHT: f32 = 38.0;
const BAR_ROW: f32 = BAR_HEIGHT + 10.0;

/// What the lines on show can do (`FileViewerMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Only read.
    #[default]
    ReadOnly,
    /// Working-tree changes go to the index.
    Stage,
    /// Staged changes go back.
    Unstage,
}

/// How the hunks are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub mode: Mode,
    /// "Discard hunk" beside "Stage hunk" (working-tree changes only).
    pub discard: bool,
    /// An apply is running: the hunk buttons go, the bar's button is off.
    pub busy: bool,
}

/// What a frame of the body asks for.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    /// A line's checkbox was pressed (its hunk and its position in it).
    pub toggled: Option<(usize, usize)>,
    /// A hunk's button was pressed.
    pub hunk: Option<usize>,
    /// A hunk's "Discard hunk" was pressed.
    pub discard: Option<usize>,
    /// The bar's button was pressed.
    pub apply: bool,
}

/// The diff colours of the mac skin (`mac.css`: `--c-diff-gutter`, `--c-diff-hunk`, `--c-diff-hunk-fg`, `--c-diff-add`, `--c-diff-del`;
/// the markers' `--gitext-diff-added-foreground` / `-removed-foreground` fall back to their classic values).
struct Colours {
    gutter: Color32,
    hunk: Color32,
    hunk_fg: Color32,
    add: Color32,
    del: Color32,
    add_fg: Color32,
    del_fg: Color32,
}

impl Colours {
    fn of(dark: bool) -> Self {
        let rgba = |r, g, b, a| Color32::from_rgba_unmultiplied(r, g, b, a);
        if dark {
            Colours {
                gutter: rgba(0x16, 0x1b, 0x22, 255),
                hunk: rgba(0x1f, 0x35, 0x4d, 255),
                hunk_fg: rgba(0x79, 0xc0, 0xff, 255),
                add: rgba(63, 185, 80, 36),
                del: rgba(248, 81, 73, 33),
                add_fg: rgba(0x18, 0x91, 0x00, 255),
                del_fg: rgba(0xd3, 0x00, 0x0b, 255),
            }
        } else {
            Colours {
                gutter: rgba(0xf6, 0xf8, 0xfa, 255),
                hunk: rgba(0xdd, 0xf4, 0xff, 255),
                hunk_fg: rgba(0x09, 0x69, 0xda, 255),
                add: rgba(0xda, 0xfb, 0xe1, 255),
                del: rgba(0xff, 0xeb, 0xe9, 255),
                add_fg: rgba(0x18, 0x91, 0x00, 255),
                del_fg: rgba(0xd3, 0x00, 0x0b, 255),
            }
        }
    }
}

/// `color-mix(in srgb, a 60%, b)`: both premultiplied by their alpha, the result back to straight alpha.
fn mix_60(a: Color32, b: Color32) -> Color32 {
    let (a, b) = (a.to_srgba_unmultiplied(), b.to_srgba_unmultiplied());
    let weight = |c: [u8; 4], w: f32| (f32::from(c[3]) / 255.0) * w;
    let (wa, wb) = (weight(a, 0.6), weight(b, 0.4));
    let alpha = wa + wb;
    if alpha <= 0.0 {
        return Color32::TRANSPARENT;
    }
    let channel = |i: usize| ((f32::from(a[i]) * wa + f32::from(b[i]) * wb) / alpha).round() as u8;
    Color32::from_rgba_unmultiplied(channel(0), channel(1), channel(2), (alpha * 255.0).round() as u8)
}

/// One displayed row.
#[derive(Clone, Copy)]
enum Row {
    Header(usize),
    Line(usize, usize),
}

fn rows_of(diff: &ParsedDiff) -> Vec<Row> {
    let mut rows = Vec::new();
    for (h, hunk) in diff.hunks.iter().enumerate() {
        rows.push(Row::Header(h));
        rows.extend((0..hunk.lines.len()).map(|l| Row::Line(h, l)));
    }
    rows
}

fn row_height(row: Row) -> f32 {
    match row {
        Row::Header(_) => HEADER_HEIGHT,
        Row::Line(..) => LINE_HEIGHT,
    }
}

/// Draws the hunks in `body`, with the bar under them while something is ticked.
pub fn draw(ui: &mut Ui, d: &Design, body: Rect, diff: &ParsedDiff, look: Look, picked: &Picked) -> Drawn {
    let mut out = Drawn::default();
    // 1. The bar takes its row from the bottom of the viewer while a line is ticked (`.file-viewer-apply` is a row of the column).
    let bar_row = picked.count() > 0;
    let hunks_area = if bar_row {
        Rect::from_min_max(body.min, Pos2::new(body.max.x, body.max.y - BAR_ROW))
    } else {
        body
    };
    draw_hunks(ui, d, hunks_area, diff, look, picked, &mut out);
    if bar_row {
        let row = Rect::from_min_max(Pos2::new(body.min.x, body.max.y - BAR_ROW), body.max);
        out.apply = draw_bar(ui, d, row, look, picked.count());
    }
    out
}

fn draw_hunks(
    ui: &mut Ui,
    d: &Design,
    area: Rect,
    diff: &ParsedDiff,
    look: Look,
    picked: &Picked,
    out: &mut Drawn,
) {
    let colours = Colours::of(ui.visuals().dark_mode);
    let rows = rows_of(diff);
    let total: f32 = rows.iter().map(|r| row_height(*r)).sum();
    // 2. The widest line decides the horizontal scroll (`.diff-hunks { min-width: max-content }`).
    let mono = FontId::new(12.0, FontFamily::Monospace);
    let char_width = ui.fonts(|f| f.glyph_width(&mono, 'm'));
    let longest = diff
        .hunks
        .iter()
        .flat_map(|h| h.lines.iter())
        .map(|l| l.content.chars().count())
        .max()
        .unwrap_or(0);
    let content_width = CHECK_COLUMN + 2.0 * NUMBER + MARKER + longest as f32 * char_width + CONTENT_PAD;
    let mut inner = ui.new_child(egui::UiBuilder::new().id_salt("commit-diff").max_rect(area));
    inner.spacing_mut().item_spacing = Vec2::ZERO;
    ScrollArea::both()
        .id_salt("commit-diff-scroll")
        .auto_shrink([false, false])
        .show_viewport(&mut inner, |ui, viewport| {
            let width = content_width.max(area.width());
            let (origin, _) = ui.allocate_exact_size(Vec2::new(width, total), Sense::hover());
            let mut y = 0.0;
            for row in &rows {
                let height = row_height(*row);
                // Only the rows in view are drawn.
                if y + height >= viewport.min.y && y <= viewport.max.y {
                    let rect = Rect::from_min_size(
                        Pos2::new(origin.min.x, origin.min.y + y),
                        Vec2::new(width, height),
                    );
                    match *row {
                        Row::Header(h) => draw_header(ui, d, &colours, rect, diff, h, look, out),
                        Row::Line(h, l) => {
                            draw_line(ui, d, &colours, rect, diff, (h, l), look.mode, picked, out)
                        }
                    }
                }
                y += height;
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn draw_header(
    ui: &mut Ui,
    d: &Design,
    c: &Colours,
    rect: Rect,
    diff: &ParsedDiff,
    hunk: usize,
    look: Look,
    out: &mut Drawn,
) {
    ui.painter().rect_filled(rect, 0.0, c.hunk);
    ui.painter().text(
        Pos2::new(rect.min.x + 12.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        &diff.hunks[hunk].header,
        FontId::new(11.5, FontFamily::Monospace),
        c.hunk_fg,
    );
    // 1. The header is a node, so the hunks of a diff can be counted.
    let node = ui.interact(rect, ui.id().with(("diff-hunk", hunk)), Sense::hover());
    name(ui.ctx(), &node, &diff.hunks[hunk].header);
    tag(ui.ctx(), &node, Some(&format!("diff-hunk-{hunk}")));
    // 2. The buttons are not there on a diff that is only read, nor while another apply runs (`getHunkApplier`, `getHunkDiscarder`).
    if look.busy || look.mode == Mode::ReadOnly {
        return;
    }
    // The window shows the first screenful of a wide diff: the buttons stay inside the visible part when the rows are wider.
    let mut right = rect.max.x.min(ui.clip_rect().max.x) - 12.0;
    let top = rect.center().y - 9.0;
    // 3. "Discard hunk", the last one: an 18 px red bin.
    if look.discard && look.mode == Mode::Stage {
        let id = format!("diff-hunk-discard-{hunk}");
        let spot = Rect::from_min_size(Pos2::new(right - 18.0, top), Vec2::splat(18.0));
        let spec = NativeButton {
            tone: Tone::Ghost,
            width: Some(18.0),
            height: 18.0,
            test_id: Some(&id),
            ..NativeButton::default()
        };
        let response = native_button_at(ui, spot, &spec);
        name(ui.ctx(), &response, "Discard hunk");
        paint_icon_at(
            ui,
            "delete-file",
            Pos2::new(spot.center().x - 7.0, spot.center().y),
            14.0,
            d.danger,
        );
        if response.clicked() {
            out.discard = Some(hunk);
        }
        right -= 18.0 + 2.0;
    }
    // 4. "Stage hunk": each hunk's button has its own id (two of them with one label would be one widget to egui).
    let id = format!("diff-hunk-apply-{hunk}");
    let spec = NativeButton {
        label: Some(hunk_label(look.mode == Mode::Unstage)),
        tone: Tone::Ghost,
        height: 18.0,
        font_size: 11.0,
        padding_x: 7.0,
        test_id: Some(&id),
        ..NativeButton::default()
    };
    let width = button_auto_width(ui, &spec);
    let button = Rect::from_min_size(Pos2::new(right - width, top), Vec2::new(width, 18.0));
    if native_button_at(ui, button, &spec).clicked() {
        out.hunk = Some(hunk);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_line(
    ui: &mut Ui,
    d: &Design,
    c: &Colours,
    rect: Rect,
    diff: &ParsedDiff,
    at: (usize, usize),
    mode: Mode,
    picked: &Picked,
    out: &mut Drawn,
) {
    let (h, l) = at;
    let line = &diff.hunks[h].lines[l];
    let (tint, fg) = match line.kind {
        DiffLineKind::Added => (Some(c.add), c.add_fg),
        DiffLineKind::Removed => (Some(c.del), c.del_fg),
        DiffLineKind::Context | DiffLineKind::NoNewline => (None, d.label),
    };
    // 1. The row's tint; the gutter cells carry a duller version of it (`color-mix(... 60%, gutter)`).
    if let Some(tint) = tint {
        ui.painter().rect_filled(rect, 0.0, tint);
    }
    let gutter = tint.map_or(c.gutter, |t| mix_60(t, c.gutter));
    let numbers = Rect::from_min_size(
        Pos2::new(rect.min.x + CHECK_COLUMN, rect.min.y),
        Vec2::new(2.0 * NUMBER, LINE_HEIGHT),
    );
    ui.painter().rect_filled(numbers, 0.0, gutter);
    // 2. The checkbox on a changed line, where lines can be staged; its column stays on a diff that is only read.
    if mode != Mode::ReadOnly && is_change(line.kind) {
        let top_left = Pos2::new(rect.min.x + BOX_MARGIN, rect.min.y + BOX_TOP);
        let id = format!("diff-line-checkbox-{h}-{l}");
        if choice(ui, top_left, "", picked.contains(h, l), false, &id).clicked() {
            out.toggled = Some((h, l));
        }
    }
    // 3. The numbers, the marker and the text, in the 12 px monospace.
    let mono = FontId::new(12.0, FontFamily::Monospace);
    let number = |value: Option<u64>, left: f32| {
        if let Some(value) = value {
            ui.painter().text(
                Pos2::new(left + NUMBER - NUMBER_PAD, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                value.to_string(),
                mono.clone(),
                d.label_3,
            );
        }
    };
    number(line.old_line_number, rect.min.x + CHECK_COLUMN);
    number(line.new_line_number, rect.min.x + CHECK_COLUMN + NUMBER);
    let marker = match line.kind {
        DiffLineKind::Added => "+",
        DiffLineKind::Removed => "-",
        DiffLineKind::Context => " ",
        DiffLineKind::NoNewline => "",
    };
    let marker_left = rect.min.x + CHECK_COLUMN + 2.0 * NUMBER;
    ui.painter().text(
        Pos2::new(marker_left + MARKER / 2.0, rect.center().y),
        egui::Align2::CENTER_CENTER,
        marker,
        mono.clone(),
        fg,
    );
    let ink = if line.kind == DiffLineKind::NoNewline {
        d.label_3
    } else {
        d.label
    };
    ui.painter().text(
        Pos2::new(marker_left + MARKER, rect.center().y),
        egui::Align2::LEFT_CENTER,
        &line.content,
        mono,
        ink,
    );
}

/// The accent bar, centred in its row; its button returns true when pressed.
fn draw_bar(ui: &mut Ui, d: &Design, row: Rect, look: Look, count: usize) -> bool {
    let text = bar_text(count);
    let font = FontId::new(12.0, weight_family(600));
    let text_width = ui
        .painter()
        .layout_no_wrap(text.clone(), font.clone(), d.on_accent)
        .size()
        .x;
    let button = NativeButton {
        label: Some(apply_label(look.mode == Mode::Unstage)),
        tone: Tone::Default,
        height: 22.0,
        font_size: 12.0,
        padding_x: 12.0,
        enabled: !look.busy,
        test_id: Some("diff-apply-lines"),
        ..NativeButton::default()
    };
    let button_width = button_auto_width(ui, &button);
    let width = 14.0 + text_width + 10.0 + button_width + 14.0;
    let bar = Rect::from_min_size(
        Pos2::new(row.center().x - width / 2.0, row.min.y),
        Vec2::new(width, BAR_HEIGHT),
    );
    ui.painter().rect_filled(bar, 9.0, d.accent);
    ui.painter().text(
        Pos2::new(bar.min.x + 14.0, bar.center().y),
        egui::Align2::LEFT_CENTER,
        &text,
        font,
        d.on_accent,
    );
    let node = ui.interact(bar, ui.id().with("diff-apply-bar"), Sense::hover());
    tag(ui.ctx(), &node, Some("diff-apply-bar"));
    name(ui.ctx(), &node, &text);
    let rect = Rect::from_min_size(
        Pos2::new(bar.max.x - 14.0 - button_width, bar.center().y - 11.0),
        Vec2::new(button_width, 22.0),
    );
    native_button_at(ui, rect, &button).clicked()
}
