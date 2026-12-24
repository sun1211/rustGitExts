//! What every diff view shows under its toolbar (`file-viewer.tsx`: `renderFileHeader`, `renderBody`): the file's own header, then its hunks,
//! or the sentence for a diff without any. The Diff tab, the Commit window, the Stash, Compare and File history dialogs share it.

use egui::{Color32, FontFamily, FontId, Pos2, Rect, Sense, Ui, Vec2};
use gx_diff_model::ParsedDiff;
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice, CHOICE_SIZE};
use gx_ui_kit::widgets::native::{native_button_at, paint_icon_at, NativeButton, Tone};

use crate::commit_patch::{self, Drawn, Mode, Prepared};
use crate::diff_model::FileStatus;
use crate::diff_tab::{pill_colours, put, HINT_SIZE};
use crate::patch_apply::Picked;

/// `.file-viewer-header`: 38 px high, 14 px at the sides, 8 px between its parts, a 1 px rule at its foot.
pub(crate) const HEADER_HEIGHT: f32 = 38.0;
const HEADER_PAD: f32 = 14.0;
const HEADER_GAP: f32 = 8.0;
const HEADER_ICON: f32 = 14.0;
/// `.file-viewer-copy-path`: a 24 px button with a 15 px glyph.
const COPY: f32 = 24.0;
/// How long the glyph stays a check mark after a copy (`COPIED_FLASH_MS`).
const COPIED_FLASH: f64 = 1.5;

/// The diff on show, its ticked lines and how it is laid out.
#[derive(Clone, Debug, Default)]
pub struct ViewerState {
    parsed: Option<Prepared>,
    picked: Picked,
    /// When the path was copied.
    copied_at: Option<f64>,
    /// Side by side; every viewer starts with one column (`useState<DiffLayout>("unified")`).
    pub(crate) split: bool,
    /// Long lines wrap (one of the remembered options).
    pub(crate) wrap: bool,
    /// Go to the next (1) or the previous (-1) hunk.
    pub(crate) jump: Option<i32>,
    /// The pointer was over the hunks in the last frame: the hunk keys are this viewer's.
    pub(crate) hovered: bool,
    /// A gap's button was pressed.
    pub(crate) expand: bool,
}

impl ViewerState {
    /// The diff of `patch`, parsed once per text; another text starts with nothing ticked.
    fn parse(&mut self, patch: &str) {
        if self.parsed.as_ref().map(|p| p.text.as_str()) != Some(patch) {
            self.parsed = Some(Prepared::new(patch));
            self.picked.clear();
        }
    }

    pub(crate) fn diff(&self) -> Option<&ParsedDiff> {
        self.parsed.as_ref().map(|p| &p.diff)
    }

    pub(crate) fn picked(&mut self) -> &mut Picked {
        &mut self.picked
    }
}

/// The file on show.
pub(crate) struct Shown<'a> {
    pub(crate) path: &'a str,
    /// Its status, where the list knows it: the word at the header's end.
    pub(crate) status: Option<FileStatus>,
    pub(crate) patch: &'a str,
    pub(crate) mode: Mode,
    /// The header's box that stages or unstages the whole file.
    pub(crate) file_box: bool,
    /// "Discard hunk" on every hunk.
    pub(crate) discard: bool,
    /// An apply is running: its controls wait.
    pub(crate) busy: bool,
}

impl<'a> Shown<'a> {
    /// A diff that is only read.
    pub(crate) fn read_only(path: &'a str, patch: &'a str) -> Self {
        Shown {
            path,
            status: None,
            patch,
            mode: Mode::ReadOnly,
            file_box: false,
            discard: false,
            busy: false,
        }
    }
}

/// Draws the header and the hunks in `body`; what was pressed. The tick of a line is kept here.
pub(crate) fn draw(
    ui: &mut Ui,
    d: &Design,
    body: Rect,
    shown: &Shown<'_>,
    state: &mut ViewerState,
) -> (Drawn, bool) {
    // 1. The header.
    let header = Rect::from_min_size(body.min, Vec2::new(body.width(), HEADER_HEIGHT));
    let toggled = draw_header(ui, d, header, shown, state);
    let rest = Rect::from_min_max(Pos2::new(body.min.x, header.max.y), body.max);
    // 2. The hunks, or why there are none.
    state.parse(shown.patch);
    let mut drawn = Drawn::default();
    state.hovered = ui.rect_contains_pointer(rest);
    let jump = state.jump.take();
    if let Some(prepared) = &state.parsed {
        let diff = &prepared.diff;
        let sentence = if diff.is_binary {
            Some("Binary file — no text diff.")
        } else if diff.hunks.is_empty() {
            Some("No differences.")
        } else {
            None
        };
        if let Some(sentence) = sentence {
            message(ui, d, rest, sentence);
        } else {
            let look = commit_patch::Look {
                mode: shown.mode,
                discard: shown.discard,
                busy: shown.busy,
                split: state.split,
                wrap: state.wrap,
                jump,
            };
            drawn = commit_patch::draw(ui, d, rest, prepared, look, &state.picked);
        }
    }
    if let Some((hunk, line)) = drawn.toggled {
        state.picked.toggle(hunk, line);
    }
    state.expand |= drawn.expand;
    (drawn, toggled)
}

/// `.file-viewer-message`: a sentence where the hunks would be.
fn message(ui: &mut Ui, d: &Design, area: Rect, text: &str) {
    let font = FontId::new(HINT_SIZE, weight_family(400));
    put(ui, area.min.x + 12.0, area.min.y + 20.0, text, font, d.label_2);
    let node = ui.interact(area, ui.id().with("file-viewer-message"), Sense::hover());
    name(ui.ctx(), &node, text);
    tag(ui.ctx(), &node, Some("file-viewer-message"));
}

/// The header: the whole file's box, the page glyph, the path, the copy button and the status word; whether the box was pressed.
fn draw_header(ui: &mut Ui, d: &Design, rect: Rect, shown: &Shown<'_>, state: &mut ViewerState) -> bool {
    let cy = rect.min.y + (HEADER_HEIGHT - 1.0) / 2.0;
    let node = ui.interact(rect, ui.id().with("file-viewer-header"), Sense::hover());
    ui.painter().rect_filled(
        Rect::from_min_max(Pos2::new(rect.min.x, rect.max.y - 1.0), rect.max),
        0.0,
        d.separator,
    );
    // 1. The box: empty where a press stages, ticked where it unstages.
    let mut x = rect.min.x + HEADER_PAD;
    let mut toggled = false;
    if shown.file_box && shown.mode != Mode::ReadOnly {
        let at = Pos2::new(x, cy - CHOICE_SIZE / 2.0);
        let ticked = shown.mode == Mode::Unstage;
        toggled = choice(ui, at, "", ticked, false, "diff-file-toggle").clicked();
        x += CHOICE_SIZE + HEADER_GAP;
    }
    // 2. The glyph.
    paint_icon_at(ui, "file", Pos2::new(x, cy), HEADER_ICON, d.label_3);
    x += HEADER_ICON + HEADER_GAP;
    // 3. The path, cut with "…" where the copy button and the status word need the room.
    let word = shown.status.map(FileStatus::name);
    let badge_font = FontId::new(10.0, weight_family(700));
    let badge = word.map_or(0.0, |word| {
        let ink = ui
            .painter()
            .layout_no_wrap(word.to_owned(), badge_font.clone(), Color32::PLACEHOLDER);
        (ink.size().x + 10.0).max(16.0) + HEADER_GAP
    });
    let room = (rect.max.x - HEADER_PAD - badge - COPY - HEADER_GAP - x).max(0.0);
    let mut job = egui::text::LayoutJob::simple_singleline(
        shown.path.to_owned(),
        FontId::new(12.5, FontFamily::Monospace),
        d.label,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
    let galley = ui.painter().layout_job(job);
    let width = galley.size().x;
    ui.painter()
        .galley(Pos2::new(x, cy - galley.size().y / 2.0), galley, d.label);
    x += width + HEADER_GAP;
    // 4. Copy path: the glyph is a check mark for a moment after a press.
    let now = ui.input(|i| i.time);
    let copied = state.copied_at.is_some_and(|at| now - at < COPIED_FLASH);
    let copy = NativeButton {
        icon: Some(if copied { "check" } else { "copy" }),
        tone: Tone::Ghost,
        width: Some(COPY),
        height: COPY,
        icon_size: 15.0,
        test_id: Some("file-viewer-copy-path"),
        ..NativeButton::default()
    };
    let at = Rect::from_min_size(Pos2::new(x, cy - COPY / 2.0), Vec2::splat(COPY));
    if native_button_at(ui, at, &copy).clicked() {
        ui.ctx().copy_text(shown.path.to_owned());
        state.copied_at = Some(now);
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(COPIED_FLASH));
    }
    x += COPY + HEADER_GAP;
    // 5. The status word on its tint (`.file-status-badge`).
    let said = match (shown.status, word) {
        (Some(status), Some(word)) => {
            let (ink, fill) = pill_colours(ui, d, status);
            let pill = Rect::from_min_size(Pos2::new(x, cy - 8.0), Vec2::new(badge - HEADER_GAP, 16.0));
            ui.painter().rect_filled(pill, 8.0, fill);
            ui.painter()
                .text(pill.center(), egui::Align2::CENTER_CENTER, word, badge_font, ink);
            format!("{} {word}", shown.path)
        }
        _ => shown.path.to_owned(),
    };
    name(ui.ctx(), &node, &said);
    tag(ui.ctx(), &node, Some("file-viewer-header"));
    toggled
}
