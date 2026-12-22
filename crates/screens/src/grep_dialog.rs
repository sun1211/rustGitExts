//! The Grep dialog "Find in files (git grep)" (spec: `GrepDialog` of `dialogs/history-dialogs.tsx`; the rules are `.grep-results` of
//! `styles.css` and `mac.css`, `.ui-form-row` of `skins/mac.css`). A pattern box, "Ignore case" (on) in the footer and the matches of
//! `git grep` in one commit's files, one per line as `path:line: text`. Find (and Enter) searches, Close (and Escape) closes.
//!
//! The panel is the kit's modal one, fixed in size (the original's is a resizable window that does not block the app). A search for what
//! was just searched is not sent again (the commit never changes, so its answer is the one on screen); the original sends it and shows
//! "Searching…" for a moment.

use egui::{
    Context, CornerRadius, FontId, Pos2, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};
use gx_feature_files::{FilesState, Output, Request};
use gx_git_parsers::GrepMatch;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice, text_box_hinted, FIELD_HEIGHT};
use gx_ui_kit::widgets::panel::{show_panel_with_footer, PanelSpec};
use gx_ui_kit::widgets::sheet::{FooterButton, BUTTON_HEIGHT};
use serde_json::json;

use crate::operation_dialog::CHOICE_ROW;
use crate::Intent;

/// The panel's size (`width={760} height={520}`).
pub const WIDTH: f32 = 760.0;
pub const HEIGHT: f32 = 520.0;
/// `.ui-dialog-body { padding: 12px }`.
const PAD: f32 = 12.0;
/// `.ui-form-row` on the mac skin: the label column is `minmax(90px, 32%)`, 10 px before the box, `margin: 3px 0`.
const LABEL_MIN: f32 = 90.0;
const LABEL_SHARE: f32 = 0.32;
const LABEL_GAP: f32 = 10.0;
const ROW_MARGIN: f32 = 3.0;
/// The label's font (the page's 13 px).
const LABEL_FONT: f32 = 13.0;
/// `.grep-results { height: calc(100% - 34px); padding: 8px 10px; border: 1px solid; border-radius: 8px; font-size: 12px }`.
const RESULTS_LESS: f32 = 34.0;
const RESULTS_PAD_X: f32 = 10.0;
const RESULTS_PAD_Y: f32 = 8.0;
const RESULTS_RADIUS: u8 = 8;
const RESULTS_FONT: f32 = 12.0;
/// A line of the 12 px text on the page's 1.35 line height.
const LINE_HEIGHT: f32 = RESULTS_FONT * 1.35;
/// Matches past this many are not listed (`MAX_RENDERED_LINES`).
pub const MAX_RENDERED_LINES: usize = 5000;
/// What the box says before anything was found, and while the first search runs.
const NO_MATCHES: &str = "No matches.";
const SEARCHING: &str = "Searching…";

/// Whether Find does anything: there is something to look for and no search is running (`search()`'s first line).
pub fn can_search(pattern: &str, searching: bool) -> bool {
    !pattern.trim().is_empty() && !searching
}

/// A match as the box lists it: `path:line: text`.
pub fn format_hit(hit: &GrepMatch) -> String {
    format!("{}:{}: {}", hit.path, hit.line_number, hit.text)
}

/// What the box shows (`renderGrepResults`, in the order it checks): git's failure, else "Searching…", else "No matches.", else the
/// lines (at most [`MAX_RENDERED_LINES`], then a note of how many were left out).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    Message(String),
    Lines(Vec<String>),
}

/// The box for a search that `asked`, whose answer is `result` (none yet while it runs).
pub fn shown(asked: bool, result: Option<&Result<Vec<GrepMatch>, String>>) -> Shown {
    match result {
        Some(Err(error)) => Shown::Message(error.clone()),
        None if asked => Shown::Message(SEARCHING.to_owned()),
        None => Shown::Message(NO_MATCHES.to_owned()),
        Some(Ok(hits)) if hits.is_empty() => Shown::Message(NO_MATCHES.to_owned()),
        Some(Ok(hits)) => {
            let mut lines: Vec<String> = hits.iter().take(MAX_RENDERED_LINES).map(format_hit).collect();
            if hits.len() > MAX_RENDERED_LINES {
                lines.push(format!(
                    "… {} more matches not shown (narrow the pattern)",
                    hits.len() - MAX_RENDERED_LINES
                ));
            }
            Shown::Lines(lines)
        }
    }
}

/// The dialog's own state.
#[derive(Clone, Debug)]
pub struct GrepState {
    /// The commit whose files are searched.
    revision: String,
    pattern: String,
    ignore_case: bool,
    /// The pattern and "Ignore case" of the search that was sent last: its answer is what the box shows.
    asked: Option<(String, bool)>,
    /// The box takes the keyboard when the dialog opens (`autoFocus`).
    opening: bool,
}

impl GrepState {
    /// The dialog for the files of `revision`; "Ignore case" starts on.
    pub fn new(revision: &str) -> Self {
        Self {
            revision: revision.to_owned(),
            pattern: String::new(),
            ignore_case: true,
            asked: None,
            opening: true,
        }
    }
}

/// The answer of the search that was sent last, when it has arrived.
fn answer_of(
    view: &ReadView<'_>,
    session: SessionId,
    st: &GrepState,
) -> Option<Result<Vec<GrepMatch>, String>> {
    let (pattern, ignore_case) = st.asked.as_ref()?;
    let answer = view.session::<FilesState>(session)?.answer("grep")?;
    match &answer.request {
        Request::Grep {
            pattern: asked,
            ignore_case: case,
            revision,
        } if asked == pattern && case == ignore_case && revision.as_deref() == Some(st.revision.as_str()) => {
            Some(match &answer.result {
                Ok(Output::Grep(hits)) => Ok(hits.clone()),
                Ok(_) => Ok(Vec::new()),
                Err(error) => Err(error.clone()),
            })
        }
        _ => None,
    }
}

/// Draws the dialog (if open) and sends what it was asked to do.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<GrepState>,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    // 1. What the box shows: the answer of the search that was sent last, or "Searching…" until it arrives.
    let result = answer_of(view, session, &st);
    let searching = st.asked.is_some() && result.is_none();
    let shown = shown(st.asked.is_some(), result.as_ref());
    // 2. The panel: Close and Find (Find waits while a search runs); the footer's leading box is "Ignore case".
    let buttons = [
        FooterButton {
            label: "Close",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Find",
            test_id: "dialog-ok",
            primary: true,
            enabled: !searching,
        },
    ];
    let spec = PanelSpec {
        test_id: "grep-dialog",
        title: "Find in files (git grep)",
        icon: "eye",
        width: WIDTH,
        height: HEIGHT,
        buttons: &buttons,
        keys: true,
        plain_body: true,
        footer_strip: Some(BUTTON_HEIGHT),
        over_dialog: false,
        covered: false,
    };
    let ticked = st.ignore_case;
    let mut toggled = false;
    let outcome = show_panel_with_footer(
        ctx,
        &spec,
        |ui| draw(ui, &mut st, &shown),
        |ui, rect| {
            // The strip is the button row's height; the box is centred in it.
            let top = rect.min.y + (rect.height() - CHOICE_ROW) / 2.0;
            toggled = choice(
                ui,
                Pos2::new(rect.min.x, top),
                "Ignore case",
                ticked,
                false,
                "grep-ignore-case",
            )
            .clicked();
        },
    );
    if toggled {
        st.ignore_case = !st.ignore_case;
    }
    // 3. Find and Enter search; Close, Escape and the close control close.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return;
    }
    if pressed == Some("dialog-ok") || outcome.enter {
        search(&mut st, session, searching, out);
    }
    *slot = Some(st);
}

/// `search()`: nothing for an empty pattern or while a search runs; a search that was just made is already on screen.
fn search(st: &mut GrepState, session: SessionId, searching: bool, out: &mut Vec<Intent>) {
    if !can_search(&st.pattern, searching) {
        return;
    }
    let key = (st.pattern.clone(), st.ignore_case);
    if st.asked.as_ref() == Some(&key) {
        return;
    }
    out.push(crate::file_tree_tab::read_request(
        session,
        json!({
            "kind": "grep",
            "pattern": st.pattern,
            "ignoreCase": st.ignore_case,
            "revision": st.revision,
        }),
    ));
    st.asked = Some(key);
}

/// The body: the "Find what" row, then the box of matches under it.
fn draw(ui: &mut Ui, st: &mut GrepState, shown: &Shown) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let page = ui.max_rect().shrink(PAD);
    // 1. The form row: the label right-aligned in its column, the box after it.
    let label_width = LABEL_MIN.max(page.width() * LABEL_SHARE);
    let field = Rect::from_min_size(
        Pos2::new(page.min.x + label_width + LABEL_GAP, page.min.y + ROW_MARGIN),
        Vec2::new(page.width() - label_width - LABEL_GAP, FIELD_HEIGHT),
    );
    ui.painter().text(
        Pos2::new(page.min.x + label_width, field.center().y),
        egui::Align2::RIGHT_CENTER,
        "Find what",
        FontId::new(LABEL_FONT, weight_family(400)),
        d.label,
    );
    let response = text_box_hinted(
        ui,
        field,
        &mut st.pattern,
        true,
        Some("grep-pattern"),
        "git-grep regular expression…",
    );
    // The box takes the keyboard when the dialog opens.
    if st.opening {
        if response.has_focus() {
            st.opening = false;
        } else {
            response.request_focus();
        }
    }
    // 2. The matches under the row: what is left of the body less 34 px (the row's 30 and a 4 px margin).
    let results = Rect::from_min_size(
        Pos2::new(page.min.x, page.min.y + 2.0 * ROW_MARGIN + FIELD_HEIGHT),
        Vec2::new(page.width(), page.height() - RESULTS_LESS),
    );
    draw_results(ui, &d, results, shown);
}

/// `.grep-results`: a bordered, rounded box of monospace text that scrolls both ways.
fn draw_results(ui: &mut Ui, d: &Design, rect: Rect, shown: &Shown) {
    ui.painter()
        .rect_filled(rect, CornerRadius::same(RESULTS_RADIUS), d.content);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(RESULTS_RADIUS),
        Stroke::new(1.0_f32, d.separator),
        StrokeKind::Inside,
    );
    let node = ui.interact(rect, ui.id().with("grep-results"), Sense::hover());
    tag(ui.ctx(), &node, Some("grep-results"));
    // The box is named by its message; the lines are nodes of their own (a long list would make a very long name).
    let font = FontId::monospace(RESULTS_FONT);
    let inner = rect.shrink2(Vec2::new(RESULTS_PAD_X + 1.0, RESULTS_PAD_Y + 1.0));
    match shown {
        Shown::Message(text) => {
            name(ui.ctx(), &node, text);
            ui.painter()
                .with_clip_rect(inner)
                .text(inner.min, egui::Align2::LEFT_TOP, text, font, d.label);
        }
        Shown::Lines(lines) => {
            name(ui.ctx(), &node, "");
            lines_in(ui, d, inner, lines);
        }
    }
}

/// The lines in a scroll area, as many as are in view.
fn lines_in(ui: &mut Ui, d: &Design, area: Rect, lines: &[String]) {
    let font = FontId::monospace(RESULTS_FONT);
    // The width the longest line needs, so that the area scrolls sideways to the end of it.
    let char_width = ui.fonts(|f| f.glyph_width(&font, '0'));
    let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let width = longest as f32 * char_width;
    let mut inner = ui.new_child(UiBuilder::new().id_salt("grep-lines").max_rect(area));
    inner.set_clip_rect(area);
    inner.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::both()
        .id_salt("grep-lines-scroll")
        .auto_shrink([false, false])
        .show_rows(&mut inner, LINE_HEIGHT, lines.len(), |ui, range| {
            let row_width = ui.available_width().max(width);
            for index in range {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(row_width, LINE_HEIGHT), Sense::hover());
                ui.painter().text(
                    Pos2::new(rect.min.x, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    &lines[index],
                    font.clone(),
                    d.label,
                );
                let response = ui.interact(rect, ui.id().with(("grep-line", index)), Sense::hover());
                tag(ui.ctx(), &response, Some("grep-result-line"));
                name(ui.ctx(), &response, &lines[index]);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(path: &str, line: i64, text: &str) -> GrepMatch {
        GrepMatch {
            path: path.to_owned(),
            line_number: line,
            text: text.to_owned(),
        }
    }

    /// Spec (`search()`: `pattern.trim().length === 0 || isSearching` returns at once): an empty or blank pattern is not searched, and
    /// nothing is started while a search runs.
    #[test]
    fn find_needs_a_pattern_and_no_search_running() {
        assert!(can_search("needle", false));
        assert!(!can_search("", false));
        assert!(!can_search("   \t", false), "a blank pattern counts as empty");
        assert!(!can_search("needle", true), "a search is running");
        assert!(can_search(" needle ", false), "the pattern is sent as typed");
    }

    /// Spec (`${match.path}:${match.lineNumber}: ${match.text}`).
    #[test]
    fn a_match_is_listed_as_path_line_text() {
        assert_eq!(
            format_hit(&hit("src/a.ts", 12, "let NeedleValue = 1;")),
            "src/a.ts:12: let NeedleValue = 1;"
        );
    }

    /// Spec (`renderGrepResults`): "No matches." before any search and after one that found nothing, "Searching…" while one runs,
    /// git's own failure ahead of both, else the lines.
    #[test]
    fn the_box_says_what_the_search_is_doing() {
        let said = |s: Shown| match s {
            Shown::Message(m) => m,
            Shown::Lines(l) => format!("lines {l:?}"),
        };
        assert_eq!(said(shown(false, None)), "No matches.", "before any search");
        assert_eq!(said(shown(true, None)), "Searching…");
        assert_eq!(said(shown(true, Some(&Ok(Vec::new())))), "No matches.");
        assert_eq!(
            said(shown(true, Some(&Err("git grep exited with code 128".into())))),
            "git grep exited with code 128"
        );
        assert_eq!(
            shown(true, Some(&Ok(vec![hit("a.ts", 1, "x"), hit("b.ts", 2, "y")]))),
            Shown::Lines(vec!["a.ts:1: x".into(), "b.ts:2: y".into()])
        );
    }

    /// Spec (`MAX_RENDERED_LINES = 5000`, `… ${n} more matches not shown (narrow the pattern)`): the note is the last line, and only past
    /// the cap.
    #[test]
    fn matches_past_5000_are_cut_with_a_note() {
        let many = |n: usize| -> Vec<GrepMatch> { (1..=n as i64).map(|i| hit("f", i, "x")).collect() };
        let Shown::Lines(at_cap) = shown(true, Some(&Ok(many(5000)))) else {
            panic!("lines expected");
        };
        assert_eq!(at_cap.len(), 5000, "exactly 5000 need no note");
        let Shown::Lines(over) = shown(true, Some(&Ok(many(5003)))) else {
            panic!("lines expected");
        };
        assert_eq!(over.len(), 5001);
        assert_eq!(over[4999], "f:5000: x");
        assert_eq!(over[5000], "… 3 more matches not shown (narrow the pattern)");
    }

    /// Spec (`useState(true)` for "Ignore case", `autoFocus` on the box): the dialog opens ticked, empty, with the keyboard in the box.
    #[test]
    fn the_dialog_opens_with_ignore_case_on_and_the_pattern_empty() {
        let st = GrepState::new("abc");
        assert!(st.ignore_case);
        assert!(st.pattern.is_empty());
        assert!(st.opening);
        assert_eq!(st.asked, None);
    }

    /// A search is sent once: pressing Find again for what is on screen sends nothing; a changed pattern or "Ignore case" does.
    #[test]
    fn a_search_that_is_on_screen_is_not_sent_again() {
        let session = SessionId(1);
        let mut out = Vec::new();
        let mut st = GrepState::new("abc");
        st.pattern = "needle".into();
        search(&mut st, session, false, &mut out);
        assert_eq!(out.len(), 1, "the first press sends the search");
        search(&mut st, session, false, &mut out);
        assert_eq!(out.len(), 1, "the same search again is not sent");
        st.ignore_case = false;
        search(&mut st, session, false, &mut out);
        assert_eq!(out.len(), 2, "another setting is another search");
        st.pattern = "  ".into();
        search(&mut st, session, false, &mut out);
        assert_eq!(
            out.len(),
            2,
            "a blank pattern sends nothing and keeps what is on screen"
        );
        assert_eq!(st.asked, Some(("needle".to_owned(), false)));
    }

    /// The search is `files.read` kind `grep`, scoped to the commit, with the pattern as typed and the case switch as `ignoreCase`.
    #[test]
    fn the_search_is_scoped_to_the_commit() {
        let mut out = Vec::new();
        let mut st = GrepState::new("deadbeef");
        st.pattern = "-x".into();
        st.ignore_case = false;
        search(&mut st, SessionId(7), false, &mut out);
        let Some(Intent::Run { id, params, repo }) = out.pop() else {
            panic!("a run expected");
        };
        assert_eq!(id, "files.read");
        assert_eq!(repo, Some(7));
        assert_eq!(
            params,
            json!({ "request": { "kind": "grep", "pattern": "-x", "ignoreCase": false, "revision": "deadbeef" } })
        );
    }
}
