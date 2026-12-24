//! The card under a commit the pointer rests on (spec: `revision-grid/commit-hover-card.tsx`, `markdown-line.tsx`, `styles.css`
//! `.commit-hover-*`): the title, who wrote it and when, up to five lines of the description, and the short id with the refs on it.

use egui::text::LayoutJob;
use egui::{
    Color32, Context, CornerRadius, FontFamily, FontId, Galley, Id, Pos2, Rect, Sense, Stroke, TextFormat,
    Ui, Vec2,
};
use gx_git_model::models::refs::RefKind;
use gx_git_model::{GitRef, GitRevision};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::{token_rgba, Design};
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::sidebar::ellipsize;
use std::sync::Arc;

use crate::lower_model::{format_full_date, local_offset_seconds};

/// The pointer rests this long on a commit before its card shows (`startHover`).
const DELAY: f64 = 0.5;
/// Past this many description lines the rest is an ellipsis (`MAX_DESCRIPTION_LINES`).
const MAX_LINES: usize = 5;
/// `.commit-hover-card`: 360 px wide with its 1 px border and `padding: 10px 12px`, 4 px between its parts, 6 px corners.
const WIDTH: f32 = 360.0;
const PAD: Vec2 = Vec2::new(13.0, 11.0);
const GAP: f32 = 4.0;
const RADIUS: u8 = 6;
const FONT: f32 = 12.0;
/// The page's `line-height: 1.35`.
const LINE: f32 = 1.35;
/// `.commit-hover-description`: a 1 px rule, then 2 px.
const RULE: f32 = 3.0;
/// `placeTooltip`: 6 px from the row, 8 px from the window's edges.
const ANCHOR_GAP: f32 = 6.0;
const MARGIN: f32 = 8.0;

/// A run of a description line (`InlineSegment`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run<'a> {
    Text(&'a str),
    Bold(&'a str),
    Italic(&'a str),
    Code(&'a str),
}

/// Makes a run of its text.
type MakeRun<'a> = fn(&'a str) -> Run<'a>;

/// The run that starts with a marker at the head of `text`, and how many bytes it takes. The longest markers come first, so that
/// `**bold**` is not read as two italics; a marker that is not closed, or holds nothing, is plain text.
fn marked<'a>(text: &'a str) -> Option<(Run<'a>, usize)> {
    let kinds: [(&str, MakeRun<'a>); 5] = [
        ("`", Run::Code),
        ("**", Run::Bold),
        ("__", Run::Bold),
        ("*", Run::Italic),
        ("_", Run::Italic),
    ];
    kinds.into_iter().find_map(|(marker, run)| {
        let rest = text.strip_prefix(marker)?;
        // The content is everything up to the marker's own character, which must be the closing marker.
        let end = rest.find(marker.chars().next()?)?;
        (end > 0 && rest[end..].starts_with(marker)).then(|| (run(&rest[..end]), end + 2 * marker.len()))
    })
}

/// Splits a line into plain, bold, italic and code runs, in order (`parseInlineMarkdown`).
pub fn inline_runs(text: &str) -> Vec<Run<'_>> {
    let (mut runs, mut plain, mut at) = (Vec::new(), 0, 0);
    while let Some(ch) = text[at..].chars().next() {
        let Some((run, taken)) = marked(&text[at..]) else {
            at += ch.len_utf8();
            continue;
        };
        if plain < at {
            runs.push(Run::Text(&text[plain..at]));
        }
        runs.push(run);
        at += taken;
        plain = at;
    }
    if plain < text.len() {
        runs.push(Run::Text(&text[plain..]));
    }
    runs
}

/// What a whole line is (`BlockLine`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block<'a> {
    Heading(usize, &'a str),
    Item(&'a str),
    Text(&'a str),
}

/// Reads a line as a heading (`#` to `######`), a list item (`-`, `*`, `+`) or plain text; both need a space after the sign.
pub fn block(line: &str) -> Block<'_> {
    let after_space = |rest: &'_ str| rest.starts_with(char::is_whitespace);
    let level = line.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&level) && after_space(&line[level..]) {
        return Block::Heading(level, line[level..].trim_start());
    }
    match line.strip_prefix(['-', '*', '+']) {
        Some(rest) if after_space(rest) => Block::Item(rest.trim_start()),
        _ => Block::Text(line),
    }
}

/// The message's lines after the subject, without the blank one that separates them; at most five, the last one ending in an
/// ellipsis when the message goes on (`getDescriptionLines`). Empty: the message is the subject alone, or is not loaded.
pub fn description(revision: &GitRevision) -> Vec<String> {
    let mut lines: Vec<&str> = revision
        .body
        .as_deref()
        .unwrap_or_default()
        .split('\n')
        .skip(1)
        .collect();
    if lines.first().is_some_and(|l| l.trim().is_empty()) {
        lines.remove(0);
    }
    let goes_on = lines.len() > MAX_LINES || revision.is_body_truncated;
    let mut shown: Vec<String> = lines.into_iter().take(MAX_LINES).map(str::to_owned).collect();
    if let (true, Some(last)) = (goes_on, shown.last_mut()) {
        last.push('…');
    }
    shown
}

/// "Name · date"; `None` for a commit without an author, the name alone for one without a date.
pub fn author_line(revision: &GitRevision, offset: i32) -> Option<String> {
    let author = revision.author.as_deref()?;
    if revision.author_unix_time == 0 {
        return Some(author.to_owned());
    }
    Some(format!(
        "{author} · {}",
        format_full_date(revision.author_unix_time, offset)
    ))
}

/// The refs behind the short id: " · main, origin/main" (branches, remote branches and tags; no stash).
pub fn refs_suffix(refs: &[&GitRef]) -> String {
    let names: Vec<&str> = refs
        .iter()
        .filter(|r| matches!(r.kind, RefKind::Head | RefKind::Remote | RefKind::Tag))
        .map(|r| r.name.as_str())
        .collect();
    if names.is_empty() {
        return String::new();
    }
    format!(" · {}", names.join(", "))
}

/// Where the card goes: under the row, above it when there is no room, inside the window (`placeTooltip`).
pub fn place(anchor: Rect, size: Vec2, window: Rect) -> Pos2 {
    let left = (anchor.min.x - 6.0)
        .min(window.max.x - size.x - MARGIN)
        .max(MARGIN);
    let below = anchor.max.y + ANCHOR_GAP;
    let top = if below + size.y + MARGIN > window.max.y {
        (anchor.min.y - size.y - ANCHOR_GAP).max(MARGIN)
    } else {
        below
    };
    Pos2::new(left, top)
}

/// Whether the pointer, on the commit `hovered` this frame, has rested there long enough. Leaving, or going to another commit,
/// starts the wait anew.
pub fn is_due(ctx: &Context, hovered: Option<&str>) -> bool {
    let key = Id::new("commit-hover-since");
    let Some(id) = hovered else {
        ctx.data_mut(|d| d.remove::<(String, f64)>(key));
        return false;
    };
    let now = ctx.input(|i| i.time);
    let since = match ctx.data(|d| d.get_temp::<(String, f64)>(key)) {
        Some((before, since)) if before == id => since,
        _ => {
            ctx.data_mut(|d| d.insert_temp(key, (id.to_owned(), now)));
            now
        }
    };
    let left = since + DELAY - now;
    if left > 0.0 {
        // Nothing else may draw while the pointer rests: ask for the frame that shows the card.
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
    }
    left <= 0.0
}

/// One description line laid out with its markup, wrapped to the card.
fn line_galley(ui: &Ui, d: &Design, line: &str, width: f32) -> Arc<Galley> {
    let (size, content, heading, lead) = match block(line) {
        Block::Heading(1, content) => (13.0, content, true, ""),
        Block::Heading(2, content) => (12.5, content, true, ""),
        Block::Heading(_, content) => (FONT, content, true, ""),
        Block::Item(content) => (FONT, content, false, "• "),
        Block::Text(content) => (FONT, content, false, ""),
    };
    let plain = TextFormat {
        font_id: FontId::new(size, weight_family(if heading { 600 } else { 400 })),
        color: d.label,
        line_height: Some(size * LINE),
        ..TextFormat::default()
    };
    // The original's code ground is a light grey in both themes, on which dark mode's light text cannot be read: dark mode takes the
    // control's ground instead.
    let code_ground = if ui.visuals().dark_mode {
        d.control
    } else {
        Color32::from_rgb(0xf0, 0xf0, 0xf0)
    };
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    job.append(lead, 0.0, plain.clone());
    for run in inline_runs(content) {
        let (text, format) = match run {
            Run::Text(text) => (text, plain.clone()),
            Run::Bold(text) => (
                text,
                TextFormat {
                    font_id: FontId::new(size, weight_family(700)),
                    ..plain.clone()
                },
            ),
            Run::Italic(text) => (
                text,
                TextFormat {
                    italics: true,
                    ..plain.clone()
                },
            ),
            Run::Code(text) => (
                text,
                TextFormat {
                    font_id: FontId::new(11.0, FontFamily::Monospace),
                    background: code_ground,
                    ..plain.clone()
                },
            ),
        };
        job.append(text, 0.0, format);
    }
    ui.painter().layout_job(job)
}

/// Draws the card of `revision` for the row at `anchor`; the pointer goes through it.
pub fn show(ctx: &Context, revision: &GitRevision, refs: &[&GitRef], anchor: Rect) {
    let dark = ctx.style().visuals.dark_mode;
    let d = Design::of(dark);
    let inner = WIDTH - 2.0 * PAD.x;
    egui::Area::new(Id::new("commit-hover-card"))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .fixed_pos(anchor.min)
        .constrain(false)
        // A new area is 600 x 400 px in its first frame, which took the pointer from the row: the first card closed and waited again.
        .default_size(Vec2::ZERO)
        .fade_in(false)
        .show(ctx, |ui| {
            // 1. Every part is laid out first: the card's height decides whether it goes under the row or above it.
            let measure = |text: &str, font: &FontId| {
                ui.painter()
                    .layout_no_wrap(text.to_owned(), font.clone(), d.label)
                    .size()
                    .x
            };
            let one_line = |text: &str, font: FontId, color, width: f32| {
                let cut = ellipsize(text, width, |t| measure(t, &font));
                let mut job = LayoutJob::default();
                job.append(
                    &cut,
                    0.0,
                    TextFormat {
                        font_id: font,
                        color,
                        line_height: Some(FONT * LINE),
                        ..TextFormat::default()
                    },
                );
                ui.painter().layout_job(job)
            };
            let regular = FontId::new(FONT, weight_family(400));
            let title = one_line(
                &revision.subject,
                FontId::new(FONT, weight_family(600)),
                d.label,
                inner,
            );
            let author_text = author_line(revision, local_offset_seconds(revision.author_unix_time));
            let author = author_text
                .as_deref()
                .map(|text| one_line(text, regular.clone(), d.label_2, inner));
            let words = description(revision);
            let lines: Vec<Arc<Galley>> = words.iter().map(|l| line_galley(ui, &d, l, inner)).collect();
            let short: String = revision.object_id.as_str().chars().take(8).collect();
            let id = one_line(&short, FontId::new(FONT, FontFamily::Monospace), d.label_2, inner);
            let suffix = refs_suffix(refs);
            let names = one_line(&suffix, regular, d.label_2, inner - id.size().x);
            let row = FONT * LINE;
            let text_height: f32 = lines.iter().map(|g| g.size().y.max(row)).sum();
            let mut height = 2.0 * PAD.y + 2.0 * row + GAP;
            height += author.as_ref().map_or(0.0, |_| row + GAP);
            height += if lines.is_empty() {
                0.0
            } else {
                RULE + text_height + GAP
            };
            // 2. The ground: shadow, raised content, a 1 px border.
            let size = Vec2::new(WIDTH.min(ctx.screen_rect().width() - 2.0 * MARGIN), height);
            let card = Rect::from_min_size(place(anchor, size, ctx.screen_rect()), size);
            let corner = CornerRadius::same(RADIUS);
            let shadow = egui::Shadow {
                offset: [0, 6],
                blur: 20,
                spread: 0,
                color: Color32::from_black_alpha(64),
            };
            ui.painter().add(shadow.as_shape(card, corner));
            let raised =
                token_rgba(dark, "content-raised").map_or(d.content, |c| Color32::from_rgb(c.r, c.g, c.b));
            ui.painter().rect_filled(card, corner, raised);
            ui.painter().rect_stroke(
                card,
                corner,
                Stroke::new(1.0_f32, d.separator),
                egui::StrokeKind::Inside,
            );
            // 3. The parts from top to bottom, each a node with its words.
            //    Hit testing leaves out a widget that is clipped away, so a click on the card reaches the row behind it
            //    (`pointer-events: none`); the node keeps its place all the same.
            let mut behind = ui.new_child(egui::UiBuilder::new());
            behind.set_clip_rect(Rect::NOTHING);
            let node = |rect: Rect, id: &str, words: &str| {
                let response = behind.interact(rect, behind.id().with(id), Sense::hover());
                tag(ui.ctx(), &response, Some(id));
                name(ui.ctx(), &response, words);
            };
            node(card, "commit-hover-card", &revision.subject);
            let x = card.min.x + PAD.x;
            let mut y = card.min.y + PAD.y;
            let at = |y: f32, h: f32| Rect::from_min_size(Pos2::new(x, y), Vec2::new(inner, h));
            ui.painter().galley(Pos2::new(x, y), title, d.label);
            node(at(y, row), "commit-hover-title", &revision.subject);
            y += row + GAP;
            if let (Some(galley), Some(words)) = (author, &author_text) {
                ui.painter().galley(Pos2::new(x, y), galley, d.label_2);
                node(at(y, row), "commit-hover-author", words);
                y += row + GAP;
            }
            if !lines.is_empty() {
                ui.painter()
                    .hline(x..=x + inner, y + 0.5, Stroke::new(1.0_f32, d.separator));
                node(
                    at(y, RULE + text_height),
                    "commit-hover-description",
                    &words.join("\n"),
                );
                y += RULE;
                for galley in lines {
                    let h = galley.size().y.max(row);
                    ui.painter().galley(Pos2::new(x, y), galley, d.label);
                    y += h;
                }
                y += GAP;
            }
            let id_width = id.size().x;
            ui.painter().galley(Pos2::new(x, y), id, d.label_2);
            ui.painter().galley(Pos2::new(x + id_width, y), names, d.label_2);
            node(at(y, row), "commit-hover-summary", &format!("{short}{suffix}"));
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn revision(body: &str) -> GitRevision {
        serde_json::from_value(serde_json::json!({
            "objectId": "a".repeat(40), "refs": [], "authorUnixTime": 0, "commitUnixTime": 0,
            "subject": "Subject", "body": body, "hasMultiLineMessage": true, "isAutostash": false,
        }))
        .unwrap()
    }

    #[test]
    fn the_description_drops_the_blank_line_and_stops_after_five() {
        assert!(description(&revision("Subject")).is_empty());
        assert_eq!(description(&revision("Subject\n\none\ntwo")), ["one", "two"]);
        assert_eq!(
            description(&revision("Subject\n\n1\n2\n3\n4\n5")),
            ["1", "2", "3", "4", "5"]
        );
        assert_eq!(
            description(&revision("Subject\n\n1\n2\n3\n4\n5\n6")),
            ["1", "2", "3", "4", "5…"]
        );
        let mut cut = revision("Subject\n\n1");
        cut.is_body_truncated = true;
        assert_eq!(description(&cut), ["1…"]);
    }

    #[test]
    fn markup_is_read_and_a_stray_sign_is_text() {
        assert_eq!(
            inline_runs("a **b** `c` _d_ __e__ *f*"),
            [
                Run::Text("a "),
                Run::Bold("b"),
                Run::Text(" "),
                Run::Code("c"),
                Run::Text(" "),
                Run::Italic("d"),
                Run::Text(" "),
                Run::Bold("e"),
                Run::Text(" "),
                Run::Italic("f"),
            ]
        );
        assert_eq!(inline_runs("2 * 3 – é`"), [Run::Text("2 * 3 – é`")]);
        assert_eq!(block("## Notes"), Block::Heading(2, "Notes"));
        assert_eq!(block("- item"), Block::Item("item"));
        assert_eq!(block("#42 fixed"), Block::Text("#42 fixed"));
        assert_eq!(block("####### x"), Block::Text("####### x"));
    }

    #[test]
    fn the_card_goes_above_a_row_at_the_bottom_and_stays_in_the_window() {
        let window = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 700.0));
        let size = Vec2::new(360.0, 100.0);
        let row = |x: f32, y: f32| Rect::from_min_size(Pos2::new(x, y), Vec2::new(300.0, 20.0));
        assert_eq!(place(row(300.0, 100.0), size, window), Pos2::new(294.0, 126.0));
        assert_eq!(place(row(300.0, 600.0), size, window), Pos2::new(294.0, 494.0));
        assert_eq!(place(row(900.0, 100.0), size, window).x, 632.0);
    }
}
