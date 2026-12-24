//! The Choose a commit dialog (spec: `dialogs/pickers.tsx` `ChooseCommitDialog` and `matchesRevision`, `styles.css` / `mac.css`
//! `.choose-commit*`): a 760 × 480 panel over the dialog that opened it, with a filter box ("Filter by message, author or hash") and the list
//! of the newest commits of every branch (up to 1000 are read, up to 500 are shown), each row `<short id> subject — author`. A click selects a
//! row, a double click picks it, OK picks the selected one (it is off until there is one), Cancel and Escape close it without a pick.
//!
//! The list comes from `revisions.recent`, a read of its own (the history grid's page is not touched).
//!
//! Not built: the skeleton rows (a line says "Loading…").

use egui::{
    Align2, CornerRadius, FontFamily, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};
use gx_feature_revisions::{RecentEntry, RevisionsState};
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{text_box_hinted, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::TEXT_NUDGE_Y;
use gx_ui_kit::widgets::panel::{show_panel, PanelSpec, TITLE_BAR};
use gx_ui_kit::widgets::sheet::FooterButton;
use serde_json::json;

use crate::Intent;

/// `width={760} height={480}`.
const WIDTH: f32 = 760.0;
const HEIGHT: f32 = 480.0;
/// The body's width: the panel less its borders and the body's padding (12 left, 24 right).
const BODY_WIDTH: f32 = WIDTH - 2.0 - 12.0 - 24.0;
/// The body's height: the panel less its two borders, the title bar and its rule row, the footer (rule, 12, a 32 px button, 12) and the body's
/// padding (12 above and below); one point more and the panel's own scroll bar would appear.
const BODY_HEIGHT: f32 = HEIGHT - 2.0 - TITLE_BAR - 1.0 - 57.0 - 24.0;
/// `.choose-commit { gap: 6px }`.
const GAP: f32 = 6.0;
/// A row of the list (`.ui-list-item`, the mac skin): 30 px high, 12.5 px text, 10 px at the sides, 8 px between the id, the subject and the
/// author; the list itself (`.ui-list`) has no padding.
const ROW: f32 = 30.0;
const ROW_PAD: f32 = 10.0;
const ROW_GAP: f32 = 8.0;
const FONT: f32 = 12.5;
/// How many rows the list shows at most (`shown.slice(0, 500)`).
const SHOWN: usize = 500;
/// Ids are shown with eight characters (`shortId`).
const SHORT: usize = 8;

/// `matchesRevision`: the needle (trimmed, lower case) is in the subject or the author (any case), or starts the id.
pub fn matches(entry: &RecentEntry, needle: &str) -> bool {
    entry.subject.to_lowercase().contains(needle)
        || entry.author.to_lowercase().contains(needle)
        || entry.object_id.starts_with(needle)
}

/// The rows the list shows for `filter`: all of them when it is blank, else the ones that match; at most [`SHOWN`].
pub fn shown<'a>(entries: &'a [RecentEntry], filter: &str) -> Vec<&'a RecentEntry> {
    // 1. The filter's text is trimmed and compared in lower case; a blank one lets every row through.
    let needle = filter.trim().to_lowercase();
    // 2. The cap comes after the filter (`shown.slice(0, 500)` of the rows that matched), so a match far down the list is still found.
    entries
        .iter()
        .filter(|e| needle.is_empty() || matches(e, &needle))
        .take(SHOWN)
        .collect()
}

/// The words of a row (`<code>shortId</code> subject <span>— author</span>`), which is also the row's accessible name.
pub fn row_text(entry: &RecentEntry) -> String {
    let short: String = entry.object_id.chars().take(SHORT).collect();
    if entry.author.is_empty() {
        format!("{short} {}", entry.subject)
    } else {
        format!("{short} {} \u{2014} {}", entry.subject, entry.author)
    }
}

/// `ListBox` `handleKeyDown`: ArrowDown / ArrowUp (`step` +1 / -1) select the row after / before the selected one, clamped to the ends; with
/// nothing selected (or a selection the filter hides) the position counts as -1, so either key lands on the first row.
pub fn step(rows: &[&RecentEntry], selected: Option<&str>, step: i32) -> Option<usize> {
    if rows.is_empty() {
        return None;
    }
    let current = selected
        .and_then(|id| rows.iter().position(|r| r.object_id == id))
        .map_or(-1, |p| p as i32);
    Some((current + step).clamp(0, rows.len() as i32 - 1) as usize)
}

/// What the list says when it has no rows: the read is on its way (`None`), it failed (`Some(Some(error))`), or the filter matches nothing.
pub fn empty_words(answer: Option<Option<&str>>) -> String {
    match answer {
        None => "Loading\u{2026}".to_owned(),
        Some(Some(error)) => error.to_owned(),
        Some(None) => "No commits match the filter.".to_owned(),
    }
}

/// The answer a frame may draw: the frame that asks for the read still holds the answer of an earlier opening (core clears it only when the
/// request arrives), so that frame draws "Loading…" instead.
pub fn answer_for_frame<T>(first_frame: bool, answer: Option<T>) -> Option<T> {
    if first_frame {
        None
    } else {
        answer
    }
}

/// What the chooser is doing.
#[derive(Clone, Debug)]
pub struct Chooser {
    filter: String,
    selected: Option<String>,
    /// The read was asked for.
    asked: bool,
    /// The first frames: the filter box asks for the keyboard until it has it (`autoFocus`).
    opening: bool,
    /// The list has the keyboard (a row was clicked): the arrow keys step through the rows, as in the original's focused `ListBox`.
    list_focus: bool,
}

impl Chooser {
    /// A chooser that has read nothing yet and has nothing selected.
    pub fn new() -> Self {
        Self {
            filter: String::new(),
            selected: None,
            asked: false,
            opening: true,
            list_focus: false,
        }
    }
}

impl Default for Chooser {
    fn default() -> Self {
        Self::new()
    }
}

/// Draws the chooser (if open). Returns the id of the commit that was picked, which also closes it.
pub fn show(
    ctx: &egui::Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<Chooser>,
    out: &mut Vec<Intent>,
) -> Option<String> {
    let mut st = slot.take()?;
    // 1. The first frame asks for the list; the answer replaces nothing the grid shows.
    let first_frame = !st.asked;
    if !st.asked {
        out.push(Intent::Run {
            id: "revisions.recent".to_owned(),
            params: json!({}),
            repo: Some(session.0),
        });
        st.asked = true;
    }
    let answer = answer_for_frame(
        first_frame,
        view.session::<RevisionsState>(session)
            .and_then(RevisionsState::recent),
    );
    // 2. The rows the filter lets through. A selection stays when the filter hides its row (`selectedId` is plain state in the original:
    //    OK stays on and picks it).
    let rows = answer.map_or_else(Vec::new, |a| shown(&a.entries, &st.filter));
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "choose-commit-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "OK",
            test_id: "choose-commit-ok",
            primary: true,
            enabled: st.selected.is_some(),
        },
    ];
    let spec = PanelSpec {
        test_id: "choose-commit-dialog",
        title: "Choose a commit",
        icon: "check-check",
        width: WIDTH,
        height: HEIGHT,
        buttons: &buttons,
        keys: true,
        plain_body: false,
        footer_strip: None,
        over_dialog: true,
        covered: false,
    };
    let mut picked: Option<String> = None;
    let outcome = show_panel(ctx, &spec, |ui| {
        picked = draw(ui, &mut st, &rows, answer.map(|a| a.error.as_deref()));
    });
    // 3. A double click or OK (or Enter) picks; Cancel, Escape and the close control end it with no pick.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("choose-commit-cancel") || outcome.escape || outcome.close {
        return None;
    }
    if picked.is_none() && (pressed == Some("choose-commit-ok") || outcome.enter) {
        picked = st.selected.clone();
    }
    if picked.is_some() {
        return picked;
    }
    *slot = Some(st);
    None
}

/// The filter box and the list; returns a row that was double-clicked.
fn draw(
    ui: &mut Ui,
    st: &mut Chooser,
    rows: &[&RecentEntry],
    answer: Option<Option<&str>>,
) -> Option<String> {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let origin = ui.cursor().min;
    // 1. The filter box, which asks for the keyboard until it has it.
    let edit = text_box_hinted(
        ui,
        Rect::from_min_size(origin, Vec2::new(BODY_WIDTH, FIELD_HEIGHT)),
        &mut st.filter,
        true,
        Some("choose-commit-filter"),
        "Filter by message, author or hash",
    );
    if st.opening {
        if edit.has_focus() {
            st.opening = false;
        } else {
            edit.request_focus();
        }
    }
    // The box taking the keyboard back ends the list's turn at it.
    if edit.has_focus() {
        st.list_focus = false;
    }
    // 2. The list: a bordered box (`.choose-commit-list`), the rows inside it (no padding: `.ui-list` has none).
    let list_top = origin.y + FIELD_HEIGHT + GAP;
    let list = Rect::from_min_size(
        Pos2::new(origin.x, list_top),
        Vec2::new(BODY_WIDTH, BODY_HEIGHT - FIELD_HEIGHT - GAP),
    );
    // The list's own background (`.ui-list { background: var(--c-content) }`), then its border (`.choose-commit-list`).
    ui.painter().rect_filled(list, CornerRadius::same(8), d.content);
    ui.painter().rect_stroke(
        list,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, d.separator),
        StrokeKind::Inside,
    );
    let node = ui.interact(list, ui.id().with("choose-commit-list"), Sense::click());
    tag(ui.ctx(), &node, Some("choose-commit-list"));
    if node.clicked() {
        st.list_focus = true;
    }
    let inner = list.shrink(1.0);
    let mut picked = None;
    // 2a. The arrow keys, while the list has the keyboard: one row up or down, which is then scrolled into view.
    let mut reveal = None;
    if st.list_focus {
        let down = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown));
        let up = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp));
        let key = i32::from(down) - i32::from(up);
        if key != 0 {
            if let Some(index) = step(rows, st.selected.as_deref(), key) {
                st.selected = Some(rows[index].object_id.clone());
                reveal = Some(index);
            }
        }
    }
    // 3. What the list says when it has no rows: the read is on its way, it failed, or the filter matches nothing.
    if let (true, Some(Some(error))) = (rows.is_empty(), answer) {
        // Retry asks for the history again.
        if crate::loading::load_error(ui, &d, inner, error) {
            st.asked = false;
        }
    } else if rows.is_empty() {
        let words = empty_words(answer);
        ui.painter().text(
            Pos2::new(inner.min.x + ROW_PAD, inner.min.y + ROW / 2.0 + TEXT_NUDGE_Y),
            Align2::LEFT_CENTER,
            &words,
            FontId::new(FONT, weight_family(400)),
            d.label_2,
        );
        let note = ui.interact(inner, ui.id().with("choose-commit-empty"), Sense::hover());
        tag(ui.ctx(), &note, Some("choose-commit-empty"));
        name(ui.ctx(), &note, &words);
    } else {
        let mut child = ui.new_child(UiBuilder::new().max_rect(inner));
        child.set_clip_rect(inner.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical()
            .id_salt("choose-commit-scroll")
            .auto_shrink([false, false])
            .show_rows(&mut child, ROW, rows.len(), |ui, range| {
                // A row the arrow keys moved to is brought into view (the least scrolling that shows it).
                if let Some(index) = reveal {
                    ui.scroll_to_rect(
                        Rect::from_min_size(
                            Pos2::new(inner.min.x, ui.min_rect().min.y + index as f32 * ROW),
                            Vec2::new(inner.width(), ROW),
                        ),
                        None,
                    );
                }
                for entry in &rows[range] {
                    if let Some(id) = draw_row(ui, st, entry, inner.width()) {
                        picked = Some(id);
                    }
                }
            });
    }
    ui.allocate_space(Vec2::new(BODY_WIDTH, BODY_HEIGHT));
    picked
}

/// One row: the short id in the mono font (muted), the subject, and `— author` (muted). A click selects it, a double click picks it.
fn draw_row(ui: &mut Ui, st: &mut Chooser, entry: &RecentEntry, width: f32) -> Option<String> {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW), Sense::CLICK);
    gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::ListBoxOption);
    let selected = st.selected.as_deref() == Some(entry.object_id.as_str());
    // 1. The background: the accent's tint for the selected row (the text keeps its ink), the hover colour under the pointer.
    if selected {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), d.selection_tint);
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), d.control_hover);
    }
    let centre = rect.center().y + TEXT_NUDGE_Y;
    let short: String = entry.object_id.chars().take(SHORT).collect();
    // 2. The short id in the mono font, then the subject, then `— author` in the secondary ink, each ROW_GAP apart, cut at the row's edge.
    let id_galley = ui.painter().text(
        Pos2::new(rect.min.x + ROW_PAD, centre),
        Align2::LEFT_CENTER,
        &short,
        FontId::new(12.0, FontFamily::Monospace),
        d.label_2,
    );
    let subject_x = id_galley.max.x + ROW_GAP;
    let clip = ui.painter().with_clip_rect(rect);
    let subject = clip.text(
        Pos2::new(subject_x, centre),
        Align2::LEFT_CENTER,
        &entry.subject,
        FontId::new(FONT, weight_family(400)),
        d.label,
    );
    if !entry.author.is_empty() {
        clip.text(
            Pos2::new(subject.max.x + ROW_GAP, centre),
            Align2::LEFT_CENTER,
            format!("\u{2014} {}", entry.author),
            FontId::new(FONT, weight_family(400)),
            d.label_2,
        );
    }
    tag(ui.ctx(), &response, Some("choose-commit-row"));
    name(ui.ctx(), &response, &row_text(entry));
    // 3. A double click picks (checked first: a double click is also a click); a click selects and gives the list the keyboard.
    if gx_ui_kit::widgets::click::double_clicked_here(&response) {
        return Some(entry.object_id.clone());
    }
    if response.clicked() {
        st.selected = Some(entry.object_id.clone());
        st.list_focus = true;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, subject: &str, author: &str) -> RecentEntry {
        RecentEntry {
            object_id: id.to_owned(),
            subject: subject.to_owned(),
            author: author.to_owned(),
        }
    }

    fn sample() -> Vec<RecentEntry> {
        vec![
            entry("a1b2c3d4e5", "Fix login redirect", "Ann Author"),
            entry("0f9e8d7c6b", "Add Search box", "Bob Builder"),
            entry("deadbeef00", "Merge branch 'x'", ""),
        ]
    }

    /// Spec (`shown.slice(0, 500)` after the filter): the 500-row cap counts the rows that matched, so a match behind 600 others is shown.
    #[test]
    fn the_cap_counts_matching_rows_not_all_rows() {
        let mut all: Vec<RecentEntry> = (0..600)
            .map(|i| entry(&format!("{i:040x}"), &format!("filler {i}"), "Ann"))
            .collect();
        all.push(entry(&"f".repeat(40), "the needle", "Ann"));
        let found = shown(&all, "needle");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].subject, "the needle");
        assert_eq!(shown(&all, "").len(), 500, "no filter: the cap");
    }

    /// Spec `renderRow` (`pickers.tsx`): `<code>shortId</code> subject <span>— author</span>`, the id cut to 8 characters (`shortId`); a commit
    /// with no author has no dash.
    #[test]
    fn a_row_reads_short_id_subject_and_author() {
        let all = sample();
        assert_eq!(
            row_text(&all[0]),
            "a1b2c3d4 Fix login redirect \u{2014} Ann Author"
        );
        assert_eq!(row_text(&all[2]), "deadbeef Merge branch 'x'");
    }

    /// Spec `ListBox.handleKeyDown`: ArrowDown / ArrowUp move one row, clamped to both ends; with nothing selected or a selection that is not
    /// listed, either key lands on the first row; an empty list does nothing.
    #[test]
    fn the_arrow_keys_step_one_row_and_stop_at_the_ends() {
        let all = sample();
        let rows: Vec<&RecentEntry> = all.iter().collect();
        assert_eq!(step(&rows, Some("a1b2c3d4e5"), 1), Some(1));
        assert_eq!(step(&rows, Some("0f9e8d7c6b"), -1), Some(0));
        assert_eq!(
            step(&rows, Some("deadbeef00"), 1),
            Some(2),
            "stays on the last row"
        );
        assert_eq!(
            step(&rows, Some("a1b2c3d4e5"), -1),
            Some(0),
            "stays on the first row"
        );
        assert_eq!(step(&rows, None, 1), Some(0));
        assert_eq!(step(&rows, None, -1), Some(0));
        assert_eq!(step(&rows, Some("not-listed"), 1), Some(0));
        assert_eq!(step(&[], Some("a1b2c3d4e5"), 1), None);
    }

    /// The three things an empty list can say (`pickers.tsx`: the read is on its way, git's error, "No commits match the filter.").
    #[test]
    fn an_empty_list_says_loading_git_s_error_or_that_nothing_matches() {
        assert_eq!(empty_words(None), "Loading\u{2026}");
        assert_eq!(empty_words(Some(Some("fatal: bad object"))), "fatal: bad object");
        assert_eq!(empty_words(Some(None)), "No commits match the filter.");
    }

    /// The frame that asks for the read must not draw the list an earlier opening left behind.
    #[test]
    fn the_asking_frame_draws_no_old_answer() {
        assert_eq!(answer_for_frame(true, Some(1)), None);
        assert_eq!(answer_for_frame(false, Some(1)), Some(1));
        assert_eq!(answer_for_frame::<i32>(false, None), None);
    }

    /// Spec (`matchesRevision`): the subject and the author match in any case, the id matches only at its start; a blank filter shows all.
    #[test]
    fn the_filter_matches_subject_author_and_the_start_of_the_id() {
        let all = sample();
        let ids = |filter: &str| -> Vec<&str> {
            shown(&all, filter).iter().map(|e| e.object_id.as_str()).collect()
        };
        assert_eq!(ids("").len(), 3);
        assert_eq!(ids("   ").len(), 3, "a blank filter is no filter");
        assert_eq!(ids("LOGIN"), ["a1b2c3d4e5"], "the subject in any case");
        assert_eq!(ids("builder"), ["0f9e8d7c6b"], "the author in any case");
        assert_eq!(ids("0f9e"), ["0f9e8d7c6b"], "the start of the id");
        assert!(ids("9e8d").is_empty(), "the middle of an id is not a match");
        assert_eq!(ids("  search  "), ["0f9e8d7c6b"], "the filter is trimmed");
        assert!(ids("zzz").is_empty());
    }

    /// Spec (`shown.slice(0, 500)`): the list shows the first 500 matches.
    #[test]
    fn at_most_five_hundred_rows_are_shown() {
        let many: Vec<RecentEntry> = (0..800)
            .map(|i| entry(&format!("{i:040x}"), &format!("c{i}"), "A"))
            .collect();
        assert_eq!(shown(&many, "").len(), 500);
        assert_eq!(shown(&many, "").last().map(|e| e.subject.as_str()), Some("c499"));
    }
}
