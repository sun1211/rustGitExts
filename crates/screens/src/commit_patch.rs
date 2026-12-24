//! The Commit dialog's viewer body with its apply controls (spec `file-viewer.tsx` `HunkView`, `DiffLineRow`, `renderApplyBar`; CSS
//! `styles.css` and `mac.css` `.diff-hunk-header`, `.diff-line`, `.diff-line-checkbox`, `.stage-bar`): a header per hunk with its
//! "Stage hunk" button, a row per line with a checkbox on the changed ones, and the accent bar "N selected lines" under the body.

use egui::{Color32, FontFamily, FontId, Pos2, Rect, ScrollArea, Sense, Ui, Vec2};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use gx_diff_model::{
    cap_hunks, intra_line_highlights, parse_unified_diff, split_rows, unchanged_gap, DiffLine, DiffLineKind,
    ParsedDiff, MAX_RENDERED_DIFF_LINES,
};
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

/// `.diff-gap` (mac): 5 px above and below its 18 px buttons.
const GAP_HEIGHT: f32 = 28.0;
/// `.ctx-btn`: 18 px, 8 px from the caption between them.
const GAP_BUTTON: f32 = 18.0;
const GAP_SPACE: f32 = 8.0;
/// The sentence under a diff that was cut (`.file-viewer-message`).
const HIDDEN_HEIGHT: f32 = 40.0;
/// A hunk closer than this to the top is the one on show (`scrollToNeighbourHunk`'s slack).
const HUNK_SLACK: f32 = 4.0;

/// A diff ready to be drawn: parsed once per text, with the changed words of every hunk and how much of it is drawn.
#[derive(Clone, Debug)]
pub struct Prepared {
    pub text: String,
    pub diff: ParsedDiff,
    marks: Vec<HashMap<usize, Range<usize>>>,
    /// The lines drawn of each hunk that is drawn, and the lines left out in all.
    drawn: Vec<usize>,
    hidden: usize,
}

impl Prepared {
    pub fn new(text: &str) -> Self {
        let diff = parse_unified_diff(text);
        let (drawn, hidden) = cap_hunks(&diff.hunks, MAX_RENDERED_DIFF_LINES);
        Prepared {
            text: text.to_owned(),
            marks: diff
                .hunks
                .iter()
                .map(|h| intra_line_highlights(&h.lines))
                .collect(),
            diff,
            drawn,
            hidden,
        }
    }
}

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
    /// Old and new side by side.
    pub split: bool,
    /// Long lines go on in the next row.
    pub wrap: bool,
    /// Go to the next (1) or the previous (-1) hunk.
    pub jump: Option<i32>,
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
    /// One of a gap's two buttons was pressed: more unchanged lines.
    pub expand: bool,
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
    /// The changed words of a line (`--c-diff-add-strong`, `--c-diff-del-strong`).
    add_strong: Color32,
    del_strong: Color32,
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
                add_strong: rgba(63, 185, 80, 82),
                del_strong: rgba(248, 81, 73, 77),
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
                add_strong: rgba(0xab, 0xf2, 0xbc, 255),
                del_strong: rgba(0xff, 0xd7, 0xd5, 255),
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
    /// "⋯ N unchanged lines", above this hunk.
    Gap(usize),
    Header(usize),
    /// A line over the whole width.
    Line(usize, usize),
    /// The old side and the new side of the split layout.
    Pair(usize, Option<usize>, Option<usize>),
    /// How many lines a huge diff leaves out.
    Hidden,
}

fn rows_of(body: &Prepared, split: bool) -> Vec<Row> {
    let mut rows = Vec::new();
    for (h, count) in body.drawn.iter().enumerate() {
        let hunk = &body.diff.hunks[h];
        if h > 0 && unchanged_gap(&body.diff.hunks[h - 1], hunk) > 0 {
            rows.push(Row::Gap(h));
        }
        rows.push(Row::Header(h));
        if split {
            let pairs = split_rows(&hunk.lines[..*count]);
            rows.extend(pairs.iter().map(|p| Row::Pair(h, p.left, p.right)));
        } else {
            rows.extend((0..*count).map(|l| Row::Line(h, l)));
        }
    }
    if body.hidden > 0 {
        rows.push(Row::Hidden);
    }
    rows
}

/// A line's text; with a width it goes on in the next row at any letter (`white-space: pre-wrap; word-break: break-all`).
fn text_of(ui: &Ui, text: &str, ink: Color32, wrap: Option<f32>) -> Arc<egui::Galley> {
    let format = egui::TextFormat {
        font_id: FontId::new(12.0, FontFamily::Monospace),
        color: ink,
        line_height: Some(LINE_HEIGHT),
        ..egui::TextFormat::default()
    };
    let mut job = egui::text::LayoutJob::single_section(text.to_owned(), format);
    job.break_on_newline = false;
    job.wrap = egui::text::TextWrapping {
        max_width: wrap.map_or(f32::INFINITY, |w| w.max(1.0)),
        break_anywhere: true,
        ..egui::text::TextWrapping::default()
    };
    ui.painter().layout_job(job)
}

/// How high a line is: one row, or as many as its text takes in `wrap` points.
fn line_height(ui: &Ui, line: &DiffLine, wrap: Option<f32>, char_width: f32) -> f32 {
    let Some(width) = wrap else {
        return LINE_HEIGHT;
    };
    // Plain letters all have one width, so a line that surely fits needs no layout (most lines of most files).
    let plain = line.content.bytes().all(|b| (0x20..0x7f).contains(&b));
    if plain && line.content.len() as f32 * char_width <= width {
        return LINE_HEIGHT;
    }
    let rows = text_of(ui, &line.content, Color32::PLACEHOLDER, wrap).rows.len();
    rows.max(1) as f32 * LINE_HEIGHT
}

/// Draws the hunks in `area`, with the bar under them while something is ticked.
pub fn draw(ui: &mut Ui, d: &Design, area: Rect, body: &Prepared, look: Look, picked: &Picked) -> Drawn {
    let mut out = Drawn::default();
    // 1. The bar takes its row from the bottom of the viewer while a line is ticked (`.file-viewer-apply` is a row of the column).
    let bar_row = picked.count() > 0;
    let hunks_area = if bar_row {
        Rect::from_min_max(area.min, Pos2::new(area.max.x, area.max.y - BAR_ROW))
    } else {
        area
    };
    draw_hunks(ui, d, hunks_area, body, look, picked, &mut out);
    if bar_row {
        let row = Rect::from_min_max(Pos2::new(area.min.x, area.max.y - BAR_ROW), area.max);
        out.apply = draw_bar(ui, d, row, look, picked.count());
    }
    out
}

fn draw_hunks(
    ui: &mut Ui,
    d: &Design,
    area: Rect,
    body: &Prepared,
    look: Look,
    picked: &Picked,
    out: &mut Drawn,
) {
    let colours = Colours::of(ui.visuals().dark_mode);
    let rows = rows_of(body, look.split);
    let hunks = &body.diff.hunks;
    // 1. The widest line decides the horizontal scroll (`.diff-hunks { min-width: max-content }`); wrapped lines never need one. The two
    //    sides of the split layout are equally wide, so neither side cuts the other's text.
    let mono = FontId::new(12.0, FontFamily::Monospace);
    let char_width = ui.fonts(|f| f.glyph_width(&mono, 'm'));
    let longest = hunks
        .iter()
        .flat_map(|h| h.lines.iter())
        .map(|l| l.content.chars().count())
        .max()
        .unwrap_or(0);
    let sides = if look.split { 2.0 } else { 1.0 };
    let before_text = CHECK_COLUMN + 2.0 / sides * NUMBER + MARKER;
    let widest = sides * (before_text + longest as f32 * char_width + CONTENT_PAD);
    let width = if look.wrap {
        area.width()
    } else {
        widest.max(area.width())
    };
    let wrap = look.wrap.then_some(width / sides - before_text - CONTENT_PAD);
    // 2. Every row's height; a pair is as high as its higher side.
    let of_line = |h: usize, l: usize| line_height(ui, &hunks[h].lines[l], wrap, char_width);
    let heights: Vec<f32> = rows
        .iter()
        .map(|row| match *row {
            Row::Gap(_) => GAP_HEIGHT,
            Row::Header(_) => HEADER_HEIGHT,
            Row::Hidden => HIDDEN_HEIGHT,
            Row::Line(h, l) => of_line(h, l),
            Row::Pair(h, left, right) => {
                let side = |l: Option<usize>| l.map_or(LINE_HEIGHT, |l| of_line(h, l));
                side(left).max(side(right))
            }
        })
        .collect();
    let total: f32 = heights.iter().sum();
    let mut inner = ui.new_child(egui::UiBuilder::new().id_salt("commit-diff").max_rect(area));
    inner.spacing_mut().item_spacing = Vec2::ZERO;
    ScrollArea::both()
        .id_salt("commit-diff-scroll")
        .auto_shrink([false, false])
        .show_viewport(&mut inner, |ui, viewport| {
            let (origin, _) = ui.allocate_exact_size(Vec2::new(width, total), Sense::hover());
            // 2a. Where each hunk starts, and the header that stays at the top of the pane while its hunk's lines scroll under it, until
            //     the hunk's end takes it away (`position: sticky` inside `.diff-hunk-group`).
            let (tops, headers, end) = hunk_places(&rows, &heights);
            let stuck = stuck_header(&tops, &headers, end, viewport.min.y);
            let whole = ui.clip_rect();
            let under = stuck.map(|(_, at)| Rect {
                min: Pos2::new(whole.min.x, origin.min.y + at + HEADER_HEIGHT),
                max: whole.max,
            });
            let mut y = 0.0;
            for (row, height) in rows.iter().zip(&heights) {
                // A line under the held header is neither seen nor pressed.
                let covered = match *row {
                    Row::Line(h, _) | Row::Pair(h, ..) => {
                        under.filter(|_| stuck.is_some_and(|(s, _)| s == h))
                    }
                    _ => None,
                };
                ui.set_clip_rect(covered.map_or(whole, |rest| rest.intersect(whole)));
                // Only the rows in view are drawn.
                if y + height >= viewport.min.y && y <= viewport.max.y {
                    let rect = Rect::from_min_size(
                        Pos2::new(origin.min.x, origin.min.y + y),
                        Vec2::new(width, *height),
                    );
                    match *row {
                        Row::Gap(h) => {
                            let gap = unchanged_gap(&hunks[h - 1], &hunks[h]);
                            out.expand |= draw_gap(ui, d, rect, h, gap);
                        }
                        // The held one is drawn in its other place, below.
                        Row::Header(h) if stuck.is_some_and(|(s, _)| s == h) => {}
                        Row::Header(h) => draw_header(ui, d, &colours, rect, &body.diff, h, look, out),
                        Row::Hidden => draw_hidden(ui, d, rect, body.hidden),
                        Row::Line(h, l) => {
                            let cell = Cell {
                                at: (h, l),
                                side: Side::Both,
                                wrap,
                            };
                            draw_line(ui, d, &colours, rect, body, cell, look.mode, picked, out);
                        }
                        Row::Pair(h, left, right) => {
                            let middle = rect.center().x;
                            let old = Rect::from_min_max(rect.min, Pos2::new(middle, rect.max.y));
                            let new = Rect::from_min_max(Pos2::new(middle, rect.min.y), rect.max);
                            for (line, side, rect) in [(left, Side::Old, old), (right, Side::New, new)] {
                                match line {
                                    Some(l) => {
                                        let cell = Cell {
                                            at: (h, l),
                                            side,
                                            wrap,
                                        };
                                        draw_line(ui, d, &colours, rect, body, cell, look.mode, picked, out);
                                    }
                                    // The other side of an added or a removed line alone.
                                    None => {
                                        ui.painter().rect_filled(rect, 0.0, colours.gutter);
                                    }
                                }
                            }
                            // The rule between the two sides.
                            let rule = Rect::from_min_max(
                                Pos2::new(middle - 1.0, rect.min.y),
                                Pos2::new(middle, rect.max.y),
                            );
                            ui.painter().rect_filled(rule, 0.0, d.separator);
                        }
                    }
                }
                y += height;
            }
            ui.set_clip_rect(whole);
            if let Some((h, at)) = stuck {
                let rect = Rect::from_min_size(
                    Pos2::new(origin.min.x, origin.min.y + at),
                    Vec2::new(width, HEADER_HEIGHT),
                );
                draw_header(ui, d, &colours, rect, &body.diff, h, look, out);
            }
            // 3. Alt+Down and Alt+Up: the neighbour hunk's top goes to the top of the pane.
            if let Some(top) = look.jump.and_then(|way| neighbour(&tops, viewport.min.y, way)) {
                let at = Pos2::new(ui.clip_rect().min.x, origin.min.y + top);
                let target = Rect::from_min_size(at, Vec2::new(1.0, viewport.height()));
                ui.scroll_to_rect_animation(
                    target,
                    Some(egui::Align::TOP),
                    egui::style::ScrollAnimation::none(),
                );
            }
        });
}

/// Where every hunk starts (its gap row, when it has one: `.diff-hunk-group`), where its header is, and where the last one ends.
fn hunk_places(rows: &[Row], heights: &[f32]) -> (Vec<f32>, Vec<f32>, f32) {
    let (mut tops, mut headers) = (Vec::new(), Vec::new());
    let (mut y, mut end) = (0.0, 0.0);
    for (row, height) in rows.iter().zip(heights) {
        match *row {
            Row::Gap(_) => tops.push(y),
            Row::Header(h) => {
                // A hunk without a gap row starts at its header.
                if tops.len() == h {
                    tops.push(y);
                }
                headers.push(y);
            }
            _ => {}
        }
        y += height;
        if !matches!(row, Row::Hidden) {
            end = y;
        }
    }
    (tops, headers, end)
}

/// The hunk whose header has scrolled past `offset` while some of the hunk is still in view, and where the header is held.
fn stuck_header(tops: &[f32], headers: &[f32], end: f32, offset: f32) -> Option<(usize, f32)> {
    let hunk = headers.iter().rposition(|top| *top < offset)?;
    let group_end = tops.get(hunk + 1).copied().unwrap_or(end);
    (group_end > offset).then(|| (hunk, offset.min(group_end - HEADER_HEIGHT)))
}

/// The top of the next hunk below `offset`, or of the last one above it.
fn neighbour(tops: &[f32], offset: f32, way: i32) -> Option<f32> {
    if way > 0 {
        tops.iter().copied().find(|top| top - offset > HUNK_SLACK)
    } else {
        tops.iter().copied().rfind(|top| top - offset < -HUNK_SLACK)
    }
}

/// "⋯ 8 unchanged lines" between two hairlines, a button on each side; whether one was pressed. Both do the same: there is one number of
/// context lines for the whole diff.
fn draw_gap(ui: &mut Ui, d: &Design, rect: Rect, hunk: usize, gap: u64) -> bool {
    let words = format!("⋯ {gap} unchanged {}", if gap == 1 { "line" } else { "lines" });
    let font = FontId::new(11.0, weight_family(400));
    // The row is centred in the part of a wide diff that is on show.
    let view = Rect::from_x_y_ranges(
        rect.min.x.max(ui.clip_rect().min.x)..=rect.max.x.min(ui.clip_rect().max.x),
        rect.y_range(),
    );
    // The app's fonts have no "⋯": three middle dots draw the same.
    let text = ui
        .painter()
        .layout_no_wrap(words.replace('⋯', "···"), font, d.label_2);
    let half = text.size().x / 2.0;
    let centre = view.center();
    ui.painter().galley(centre - text.size() / 2.0, text, d.label_2);
    let mut pressed = false;
    for (way, x) in [
        ("up", centre.x - half - GAP_SPACE - GAP_BUTTON),
        ("down", centre.x + half + GAP_SPACE),
    ] {
        let id = format!("diff-gap-{way}-{hunk}");
        let icon = format!("chevron-{way}");
        let spec = NativeButton {
            icon: Some(&icon),
            width: Some(GAP_BUTTON),
            height: GAP_BUTTON,
            icon_size: 10.0,
            test_id: Some(&id),
            ..NativeButton::default()
        };
        let at = Rect::from_min_size(Pos2::new(x, centre.y - GAP_BUTTON / 2.0), Vec2::splat(GAP_BUTTON));
        let response = native_button_at(ui, at, &spec);
        name(ui.ctx(), &response, &format!("Expand {way}"));
        pressed |= response.clicked();
    }
    // The hairlines fill what is left, 14 px from the edges.
    let reach = half + 2.0 * GAP_SPACE + GAP_BUTTON;
    for (from, to) in [
        (view.min.x + 14.0, centre.x - reach),
        (centre.x + reach, view.max.x - 14.0),
    ] {
        if to > from {
            let line = Rect::from_min_max(Pos2::new(from, centre.y - 0.5), Pos2::new(to, centre.y + 0.5));
            ui.painter().rect_filled(line, 0.0, d.separator);
        }
    }
    let node = ui.interact(rect, ui.id().with(("diff-gap", hunk)), Sense::hover());
    name(ui.ctx(), &node, &words);
    tag(ui.ctx(), &node, Some(&format!("diff-gap-{hunk}")));
    pressed
}

/// The sentence under a diff that was cut.
fn draw_hidden(ui: &mut Ui, d: &Design, rect: Rect, hidden: usize) {
    let words = format!(
        "… {hidden} more {} not shown (the diff is too large to display in full).",
        if hidden == 1 { "line" } else { "lines" }
    );
    ui.painter().text(
        Pos2::new(rect.min.x + 12.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        &words,
        FontId::new(12.0, weight_family(400)),
        d.label_2,
    );
    let node = ui.interact(rect, ui.id().with("diff-hidden-lines"), Sense::hover());
    name(ui.ctx(), &node, &words);
    tag(ui.ctx(), &node, Some("diff-hidden-lines"));
}

/// Which numbers a line shows: both, or its own side's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Both,
    Old,
    New,
}

/// One line in its place: its hunk and position, its side, and the width its text wraps at.
#[derive(Clone, Copy)]
struct Cell {
    at: (usize, usize),
    side: Side,
    wrap: Option<f32>,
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
    body: &Prepared,
    cell: Cell,
    mode: Mode,
    picked: &Picked,
    out: &mut Drawn,
) {
    let (h, l) = cell.at;
    let line = &body.diff.hunks[h].lines[l];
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
    let columns = if cell.side == Side::Both { 2.0 } else { 1.0 };
    let numbers = Rect::from_min_size(
        Pos2::new(rect.min.x + CHECK_COLUMN, rect.min.y),
        Vec2::new(columns * NUMBER, rect.height()),
    );
    ui.painter().rect_filled(numbers, 0.0, gutter);
    // 2. The line is a node with its marker and text; a context line is on both sides of the split layout, the old side carries the node.
    let marker = match line.kind {
        DiffLineKind::Added => "+",
        DiffLineKind::Removed => "-",
        DiffLineKind::Context => " ",
        DiffLineKind::NoNewline => "",
    };
    if cell.side != Side::New || is_change(line.kind) {
        let node = ui.interact(rect, ui.id().with(("diff-line", h, l)), Sense::hover());
        name(ui.ctx(), &node, &format!("{marker}{}", line.content));
        tag(ui.ctx(), &node, Some(&format!("diff-line-{h}-{l}")));
    }
    // 3. The checkbox on a changed line, where lines can be staged; its column stays on a diff that is only read.
    if mode != Mode::ReadOnly && is_change(line.kind) {
        let top_left = Pos2::new(rect.min.x + BOX_MARGIN, rect.min.y + BOX_TOP);
        let id = format!("diff-line-checkbox-{h}-{l}");
        if choice(ui, top_left, "", picked.contains(h, l), false, &id).clicked() {
            out.toggled = Some((h, l));
        }
    }
    // 4. The numbers and the marker, on the first row of a wrapped line.
    let mono = FontId::new(12.0, FontFamily::Monospace);
    let first = rect.min.y + LINE_HEIGHT / 2.0;
    let shown = match cell.side {
        Side::Both => vec![line.old_line_number, line.new_line_number],
        Side::Old => vec![line.old_line_number],
        Side::New => vec![line.new_line_number],
    };
    for (column, value) in shown.into_iter().enumerate() {
        if let Some(value) = value {
            let right = numbers.min.x + (column + 1) as f32 * NUMBER - NUMBER_PAD;
            ui.painter().text(
                Pos2::new(right, first),
                egui::Align2::RIGHT_CENTER,
                value.to_string(),
                mono.clone(),
                d.label_3,
            );
        }
    }
    ui.painter().text(
        Pos2::new(numbers.max.x + MARKER / 2.0, first),
        egui::Align2::CENTER_CENTER,
        marker,
        mono.clone(),
        fg,
    );
    // 5. The text over its marks. Its glyphs sit at the top of the 19 px rows, so it is moved down to their middle.
    let ink = if line.kind == DiffLineKind::NoNewline {
        d.label_3
    } else {
        d.label
    };
    let galley = text_of(ui, &line.content, ink, cell.wrap);
    let glyphs = ui.fonts(|f| f.row_height(&mono));
    let at = Pos2::new(numbers.max.x + MARKER, rect.min.y + (LINE_HEIGHT - glyphs) / 2.0);
    if let Some(mark) = body.marks[h].get(&l) {
        let removed = line.kind == DiffLineKind::Removed;
        let fill = if removed { c.del_strong } else { c.add_strong };
        for word in mark_rects(&galley, &line.content, mark, glyphs) {
            let word = word.translate(at.to_vec2());
            ui.painter().rect_filled(word, 2.0, fill);
            // A removed word is struck through.
            if removed {
                ui.painter().hline(
                    word.x_range(),
                    word.center().y,
                    egui::Stroke::new(1.0_f32, c.del_fg),
                );
            }
        }
    }
    ui.painter().galley(at, galley, ink);
}

/// Where the letters of `mark` (bytes of `text`) are in its layout, one box per row.
fn mark_rects(galley: &egui::Galley, text: &str, mark: &Range<usize>, height: f32) -> Vec<Rect> {
    let mut bytes = text.char_indices().map(|(at, _)| at);
    let mut boxes = Vec::new();
    for (row, placed) in galley.rows.iter().enumerate() {
        let marked: Vec<_> = placed
            .glyphs
            .iter()
            .filter(|_| bytes.next().is_some_and(|at| mark.contains(&at)))
            .collect();
        if let (Some(from), Some(to)) = (marked.first(), marked.last()) {
            boxes.push(Rect::from_min_max(
                Pos2::new(from.pos.x, row as f32 * LINE_HEIGHT),
                Pos2::new(to.pos.x + to.advance_width, row as f32 * LINE_HEIGHT + height),
            ));
        }
    }
    boxes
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

#[cfg(test)]
mod tests {
    use super::*;

    /// `position: sticky; top: 0` in a `.diff-hunk-group`: held at the top while the hunk is in view, pushed out by the hunk's end.
    #[test]
    fn a_header_is_held_until_its_hunk_ends() {
        let rows = [
            Row::Header(0),
            Row::Line(0, 0),
            Row::Gap(1),
            Row::Header(1),
            Row::Line(1, 0),
            Row::Hidden,
        ];
        let (tops, headers, end) = hunk_places(&rows, &[24.0, 100.0, 20.0, 24.0, 100.0, 30.0]);
        assert_eq!(
            (&tops[..], &headers[..], end),
            (&[0.0, 124.0][..], &[0.0, 144.0][..], 268.0)
        );
        let at = |offset: f32| stuck_header(&tops, &headers, end, offset);
        assert_eq!(at(0.0), None);
        assert_eq!(at(50.0), Some((0, 50.0)));
        assert_eq!(at(124.0 - 10.0), Some((0, 124.0 - HEADER_HEIGHT)));
        // On the gap between the two nothing is held.
        assert_eq!(at(130.0), None);
        assert_eq!(at(150.0), Some((1, 150.0)));
        assert_eq!(at(270.0), None);
    }

    /// Spec (`scrollToNeighbourHunk`): the first hunk more than 4 px below the top, or the last one more than 4 px above it.
    #[test]
    fn the_neighbour_hunk_is_the_next_one_off_the_top() {
        let tops = [0.0, 100.0, 300.0];
        assert_eq!(neighbour(&tops, 0.0, 1), Some(100.0));
        assert_eq!(neighbour(&tops, 98.0, 1), Some(300.0));
        assert_eq!(neighbour(&tops, 300.0, 1), None);
        assert_eq!(neighbour(&tops, 300.0, -1), Some(100.0));
        assert_eq!(neighbour(&tops, 2.0, -1), None);
    }
}
