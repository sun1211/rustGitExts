//! Smart search (P7-13): what the toolbar field's ✦ mode lists above the revision grid. Ported from the original `browse/search/`:
//! `smart-search.tsx` (180 ms debounce, newest answer wins, arrows, Enter, Escape), `search-panel.tsx` and
//! `search-panel.view-logic.ts`; sizes from `styles.css` `.search-*`. The search itself is the core's `search.run`; this module decides
//! when to ask and how to show the answer. A press or Enter on a hit selects that commit in the grid; the grid is not narrowed.

use chrono::TimeZone;
use egui::text::{LayoutJob, TextFormat};
use egui::{Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use gx_feature_search::SearchState;
use gx_git_model::{
    SearchHit, SearchNotice, SearchNoticeKind, SearchResponse, SearchSignal, SearchSignalDetail, TextRange,
};
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y;
use serde_json::{json, Value};

use crate::browse_filter::Branches;
use crate::Intent;

/// How long the text has to stay unchanged before it is searched.
const DEBOUNCE_S: f64 = 0.180;
/// `.search-panel { max-height: 55% }`.
const MAX_SHARE: f32 = 0.55;

/// `text` cut into plain and matched pieces along `ranges` (UTF-16 offsets, the core's unit). Ranges are clamped to the text, and
/// overlapping or unordered ones are merged.
pub fn split_highlight(text: &str, ranges: &[TextRange]) -> Vec<(String, bool)> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let length = units.len();
    // 1. Clamp, drop the empty ones, order by position.
    let mut clamped: Vec<(usize, usize)> = ranges
        .iter()
        .map(|r| ((r.start as usize).min(length), (r.end as usize).min(length)))
        .filter(|(start, end)| end > start)
        .collect();
    clamped.sort_unstable();
    // 2. Merge what overlaps or touches.
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (start, end) in clamped {
        match merged.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    // 3. The plain text before each match, the match, and what is left.
    let piece = |from: usize, to: usize| String::from_utf16_lossy(&units[from..to]);
    let mut out = Vec::new();
    let mut cursor = 0;
    for (start, end) in merged {
        if start > cursor {
            out.push((piece(cursor, start), false));
        }
        out.push((piece(start, end), true));
        cursor = end;
    }
    if cursor < length {
        out.push((piece(cursor, length), false));
    }
    out
}

/// The badge text of a signal.
pub fn signal_label(signal: SearchSignal) -> &'static str {
    match signal {
        SearchSignal::Exact => "exact",
        SearchSignal::Lexical => "keyword",
        SearchSignal::Semantic => "semantic",
    }
}

/// One signal's part in a hit: where it ranked it and what it added.
pub fn signal_title(signal: SearchSignal, detail: Option<&SearchSignalDetail>) -> String {
    let label = signal_label(signal);
    let Some(detail) = detail else {
        return label.to_owned();
    };
    let score = match signal {
        SearchSignal::Exact => String::new(),
        SearchSignal::Semantic => format!(", similarity {:.2}", detail.score),
        SearchSignal::Lexical => format!(", score {:.2}", detail.score),
    };
    format!(
        "{label}: rank {}{score}, adds {:.4}",
        detail.rank, detail.contribution
    )
}

/// The first 8 characters of a commit id.
pub fn short_id(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

/// The author date as a local `YYYY-MM-DD`; empty when it is unset.
pub fn hit_date(unix_seconds: i64) -> String {
    if unix_seconds <= 0 {
        return String::new();
    }
    chrono::Local
        .timestamp_opt(unix_seconds, 0)
        .single()
        .map_or_else(String::new, |date| date.format("%Y-%m-%d").to_string())
}

/// A notice as a sentence.
pub fn describe_notice(notice: &SearchNotice) -> String {
    let detail = notice.detail.as_deref().unwrap_or("");
    match notice.kind {
        SearchNoticeKind::QueryTruncated => "The query was too long and was cut.".to_owned(),
        SearchNoticeKind::TermsDropped => "Too many words: only the first ones are used.".to_owned(),
        SearchNoticeKind::ExclusionsOnly => {
            "Add a word to search for: only exclusions were given.".to_owned()
        }
        SearchNoticeKind::InvalidDate => format!("Not a date (use YYYY-MM-DD): {detail}").trim().to_owned(),
        SearchNoticeKind::InvalidPath => {
            format!("Path ignored (it must stay inside the repository): {detail}")
                .trim()
                .to_owned()
        }
        SearchNoticeKind::SemanticUnavailable => {
            "Semantic search is unavailable; showing keyword results only.".to_owned()
        }
        SearchNoticeKind::WindowTruncated => "Only the newest commits are searched.".to_owned(),
    }
}

/// `1234567` as `1,234,567`.
fn grouped(number: u32) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The status line: how many results, how many commits were searched, and the semantic coverage while it is partial.
pub fn describe_status(response: &SearchResponse) -> String {
    let count = response.hits.len();
    let results = if count == 1 {
        "1 result".to_owned()
    } else {
        format!("{count} results")
    };
    let shown = if response.pool_size as usize > count {
        format!(" (of {})", response.pool_size)
    } else {
        String::new()
    };
    let status = &response.status;
    let coverage = if status.semantic_model_id.is_some() && status.semantic_coverage < 1.0 {
        format!(", semantic {}%", (status.semantic_coverage * 100.0).round())
    } else {
        String::new()
    };
    format!(
        "{results}{shown} · {} commits searched{coverage}",
        grouped(status.indexed_commits)
    )
}

/// The row the keyboard lands on after moving `delta` rows, inside `count` rows.
pub fn move_active(current: usize, delta: isize, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    current.saturating_add_signed(delta).min(count - 1)
}

/// Smart mode with something to look for.
pub fn is_active(smart: bool, query: &str) -> bool {
    smart && !query.trim().is_empty()
}

/// Every branch only while the grid shows every branch, so a hit can always be revealed.
pub fn scope(branches: Branches) -> &'static str {
    match branches {
        Branches::All => "all-branches",
        _ => "current-branch",
    }
}

/// The `search.run` parameters. Match case and Whole word ask for literal precision, so they turn matches by meaning off.
pub fn request(query: &str, match_case: bool, whole_word: bool, branches: Branches) -> Value {
    json!({
        "query": query,
        "scope": scope(branches),
        "matchCase": match_case,
        "wholeWord": whole_word,
        "semantic": !match_case && !whole_word,
    })
}

/// A key of the field that drives the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKey {
    Down,
    Up,
    Enter,
}

/// UI-only state of the panel.
#[derive(Clone, Debug, Default)]
pub struct SearchPanelState {
    /// What the field asks for now, and since when.
    wanted: Option<(Value, f64)>,
    /// The request last handed to the core.
    sent: Option<Value>,
    active: usize,
    /// Keys the toolbar field took this frame.
    pub keys: Vec<ListKey>,
    /// The pool size and ids of the answer shown, to put the cursor back on row 1 when the answer changes.
    shown: Vec<String>,
}

impl SearchPanelState {
    /// Takes this frame's wish and returns the request to run when the debounce is over. `None` for the wish forgets everything.
    pub fn debounce(&mut self, wish: Option<Value>, now: f64) -> Option<Value> {
        let Some(wish) = wish else {
            *self = Self::default();
            return None;
        };
        // A change starts the wait again.
        if self.wanted.as_ref().map(|(w, _)| w) != Some(&wish) {
            self.wanted = Some((wish.clone(), now));
        }
        let since = self.wanted.as_ref().map_or(now, |(_, at)| *at);
        if self.sent.as_ref() == Some(&wish) || now - since < DEBOUNCE_S {
            return None;
        }
        self.sent = Some(wish.clone());
        Some(wish)
    }

    /// Whether the field's wish is still waiting for its debounce.
    fn waiting(&self) -> bool {
        self.wanted.as_ref().map(|(w, _)| w) != self.sent.as_ref()
    }
}

/// What the toolbar field holds.
pub struct Field<'a> {
    pub query: &'a str,
    pub smart: bool,
    pub match_case: bool,
    pub whole_word: bool,
    pub branches: Branches,
}

/// Runs the search the field asks for and draws the panel at the top of `area`. Returns the panel's height and the commit to reveal.
pub fn show(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut SearchPanelState,
    field: &Field<'_>,
    area: Rect,
    out: &mut Vec<Intent>,
) -> (f32, Option<String>) {
    let active = is_active(field.smart, field.query);
    let now = ui.input(|i| i.time);
    let wish = active.then(|| request(field.query, field.match_case, field.whole_word, field.branches));
    if let Some(params) = state.debounce(wish, now) {
        out.push(Intent::Run {
            id: "search.run".to_owned(),
            params,
            repo: Some(session.0),
        });
    }
    if !active {
        return (0.0, None);
    }
    if state.waiting() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(60));
    }
    let search = view.session::<SearchState>(session);
    let searching = state.waiting() || search.is_some_and(SearchState::is_searching);
    let error = search.and_then(SearchState::error).filter(|_| !searching);
    let response = search.and_then(SearchState::response);
    let hits: &[SearchHit] = response
        .filter(|_| error.is_none())
        .map_or(&[], |r| r.hits.as_slice());
    // A new answer puts the cursor back on the first row.
    let shown: Vec<String> = hits.iter().map(|h| h.object_id.as_str().to_owned()).collect();
    if state.shown != shown {
        state.shown = shown;
        state.active = 0;
    }
    let mut picked = None;
    for key in std::mem::take(&mut state.keys) {
        match key {
            ListKey::Down => state.active = move_active(state.active, 1, hits.len()),
            ListKey::Up => state.active = move_active(state.active, -1, hits.len()),
            ListKey::Enter => picked = hits.get(state.active).map(|h| h.object_id.as_str().to_owned()),
        }
    }
    let d = Design::of(ui.visuals().dark_mode);
    let draw = Draw {
        d: &d,
        dark: ui.visuals().dark_mode,
    };
    let top = draw.head(ui, area, error, response, searching);
    let height = draw.list(
        ui,
        area,
        top,
        state,
        hits,
        searching,
        error.is_some(),
        &mut picked,
    );
    (height, picked)
}

/// A test and accessibility node over something painted; it senses nothing, so clicks still reach what is under it.
fn node(ui: &Ui, rect: Rect, id: &str, label: &str) {
    let response = ui.interact(
        rect,
        Id::new(("search-panel", id, rect.min.y as i32)),
        Sense::hover(),
    );
    a11y::tag(ui.ctx(), &response, Some(id));
    a11y::name(ui.ctx(), &response, label);
}

struct Draw<'a> {
    d: &'a Design,
    dark: bool,
}

/// `.search-status`, `.search-notices li`: a 12 px line.
const LINE: f32 = 15.0;
const PAD_X: f32 = 8.0;

impl Draw<'_> {
    fn text(&self, ui: &Ui, at: Pos2, id: &str, text: &str, size: f32, color: Color32) -> Rect {
        let rect = ui.painter().text(
            at,
            Align2::LEFT_TOP,
            text,
            FontId::new(size, weight_family(400)),
            color,
        );
        node(ui, rect, id, text);
        rect
    }

    /// The status line and the notices; returns the y under them.
    fn head(
        &self,
        ui: &mut Ui,
        area: Rect,
        error: Option<&str>,
        response: Option<&SearchResponse>,
        searching: bool,
    ) -> f32 {
        let mut y = area.min.y;
        let status = match (error, searching, response) {
            (Some(message), ..) => Some((format!("Search failed: {message}"), self.d.danger)),
            (None, _, None) => None,
            (None, true, Some(_)) => Some(("Searching…".to_owned(), self.d.label_2)),
            (None, false, Some(response)) => Some((describe_status(response), self.d.label_2)),
        };
        let notices: Vec<String> = response
            .filter(|_| error.is_none())
            .map_or_else(Vec::new, |r| r.notices.iter().map(describe_notice).collect());
        // The surface behind both.
        let lines = usize::from(status.is_some()) + notices.len();
        let height = (LINE + 4.0) * lines as f32;
        ui.painter().rect_filled(
            Rect::from_min_size(area.min, Vec2::new(area.width(), height)),
            0.0,
            self.d.window,
        );
        if let Some((text, color)) = status {
            self.text(
                ui,
                Pos2::new(area.min.x + PAD_X, y),
                "search-status",
                &text,
                12.0,
                color,
            );
            y += LINE + 4.0;
        }
        for (index, notice) in notices.iter().enumerate() {
            self.text(
                ui,
                Pos2::new(area.min.x + 24.0, y),
                &format!("search-notice-{index}"),
                notice,
                12.0,
                self.d.label_2,
            );
            y += LINE + 4.0;
        }
        y
    }

    /// The hits (or "No commits match."), scrolled inside what is left of the panel's share; returns the panel's height.
    #[allow(clippy::too_many_arguments)]
    fn list(
        &self,
        ui: &mut Ui,
        area: Rect,
        top: f32,
        state: &mut SearchPanelState,
        hits: &[SearchHit],
        searching: bool,
        failed: bool,
        picked: &mut Option<String>,
    ) -> f32 {
        let done = |bottom: f32, ui: &Ui| {
            let y = bottom.round();
            ui.painter()
                .hline(area.x_range(), y - 0.5, Stroke::new(1.0_f32, self.d.separator));
            y - area.min.y
        };
        // A failed search, or nothing answered yet: a single line at most.
        if failed || (hits.is_empty() && searching) {
            return if top > area.min.y {
                done(top + 1.0, ui)
            } else {
                0.0
            };
        }
        if hits.is_empty() {
            let rect = Rect::from_min_size(Pos2::new(area.min.x, top), Vec2::new(area.width(), 32.0));
            ui.painter().rect_filled(rect, 0.0, self.d.window);
            self.text(
                ui,
                rect.min + Vec2::new(PAD_X, 8.0),
                "search-empty",
                "No commits match.",
                13.0,
                self.d.label_2,
            );
            return done(rect.max.y + 1.0, ui);
        }
        let row_height =
            |hit: &SearchHit| 8.0 + 16.0 + if hit.snippet.is_some() { LINE } else { 0.0 } + LINE + 1.0;
        let wanted: f32 = hits.iter().map(row_height).sum();
        let room = (area.height() * MAX_SHARE - (top - area.min.y)).max(0.0);
        let rect = Rect::from_min_size(
            Pos2::new(area.min.x, top),
            Vec2::new(area.width(), wanted.min(room)),
        );
        ui.painter().rect_filled(rect, 0.0, self.d.content);
        ui.painter()
            .hline(area.x_range(), top + 0.5, Stroke::new(1.0_f32, self.d.separator));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical()
            .id_salt(Id::new("search-results"))
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (index, hit) in hits.iter().enumerate() {
                    let (row, response) =
                        ui.allocate_exact_size(Vec2::new(rect.width(), row_height(hit)), Sense::click());
                    gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::ListBoxOption);
                    // The pointer moving over a row puts the cursor on it.
                    if response.hovered() && ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
                        state.active = index;
                    }
                    if response.clicked() {
                        *picked = Some(hit.object_id.as_str().to_owned());
                    }
                    self.row(ui, row, index, hit, index == state.active);
                }
            });
        done(rect.max.y + 1.0, ui)
    }

    fn row(&self, ui: &Ui, row: Rect, index: usize, hit: &SearchHit, active: bool) {
        if active {
            ui.painter()
                .rect_filled(row, CornerRadius::ZERO, self.d.selection_tint);
        }
        ui.painter().hline(
            row.x_range(),
            row.max.y - 0.5,
            Stroke::new(1.0_f32, self.d.separator),
        );
        let painter = ui.painter().with_clip_rect(row.intersect(ui.clip_rect()));
        let mut y = row.min.y + 4.0;
        let line = |text: &str, ranges: &[TextRange], size: f32, color: Color32, y: f32| {
            let galley = painter.layout_job(highlighted(text, ranges, size, color, self.dark));
            painter.galley(Pos2::new(row.min.x + PAD_X, y), galley, color);
        };
        line(&hit.subject, &hit.subject_ranges, 13.0, self.d.label, y);
        y += 16.0;
        if let Some(snippet) = &hit.snippet {
            line(&snippet.text, &snippet.ranges, 12.0, self.d.label_2, y);
            y += LINE;
        }
        let meta = [
            hit.author.clone().unwrap_or_default(),
            hit_date(hit.unix_time),
            short_id(hit.object_id.as_str()).to_owned(),
        ];
        let mut x = row.min.x + PAD_X;
        for text in meta.iter().filter(|t| !t.is_empty()) {
            let at = painter.text(
                Pos2::new(x, y),
                Align2::LEFT_TOP,
                text,
                FontId::new(12.0, weight_family(400)),
                self.d.label_2,
            );
            x = at.max.x + 10.0;
        }
        // The badges sit at the right, in the order the core gave them.
        let mut right = row.max.x - PAD_X;
        for signal in hit.matched_by.iter().rev() {
            let label = signal_label(*signal);
            let galley = painter.layout_no_wrap(
                label.to_owned(),
                FontId::new(11.0, weight_family(400)),
                self.d.label,
            );
            let size = Vec2::new(galley.size().x + 12.0, galley.size().y);
            let badge = Rect::from_min_size(Pos2::new(right - size.x, y), size);
            let fill = match signal {
                SearchSignal::Exact => self.d.selection_tint,
                SearchSignal::Semantic => Color32::from_rgba_unmultiplied(142, 68, 173, 51),
                SearchSignal::Lexical => self.d.separator,
            };
            painter.rect_filled(badge, CornerRadius::same(8), fill);
            painter.galley(badge.min + Vec2::new(6.0, 0.0), galley, self.d.label);
            node(
                ui,
                badge,
                &format!("search-badge-{index}-{label}"),
                &signal_title(*signal, hit.signals.get(signal)),
            );
            right = badge.min.x - 4.0;
        }
        // The row is named by what it shows, so a test and a screen reader can read it; the cursor's row says so.
        let id = if active { "search-hit-active" } else { "search-hit" };
        node(
            ui,
            row,
            id,
            &format!("{} {}", short_id(hit.object_id.as_str()), hit.subject),
        );
    }
}

/// One line of text with its matches on the highlight colour (`.search-hit mark`), cut with an ellipsis by the clip.
fn highlighted(text: &str, ranges: &[TextRange], size: f32, color: Color32, dark: bool) -> LayoutJob {
    let mark = if dark {
        Color32::from_rgba_unmultiplied(255, 213, 0, 90)
    } else {
        Color32::from_rgba_unmultiplied(255, 213, 0, 140)
    };
    let mut job = LayoutJob::default();
    for (piece, is_match) in split_highlight(text, ranges) {
        let mut format = TextFormat::simple(FontId::new(size, weight_family(400)), color);
        if is_match {
            format.background = mark;
        }
        job.append(&piece, 0.0, format);
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_git_model::SearchIndexStatus;

    fn range(start: u32, end: u32) -> TextRange {
        TextRange { start, end }
    }
    fn pieces(text: &str, ranges: &[TextRange]) -> Vec<(String, bool)> {
        split_highlight(text, ranges)
    }
    fn p(text: &str, is_match: bool) -> (String, bool) {
        (text.to_owned(), is_match)
    }

    // Spec `splitHighlight`: plain without ranges; cut; start and end; merge; clamp; empty text; UTF-16 offsets.
    #[test]
    fn highlights_follow_the_ranges() {
        assert_eq!(pieces("fix crash", &[]), [p("fix crash", false)]);
        assert_eq!(
            pieces("fix: Retry the fetch", &[range(5, 10)]),
            [p("fix: ", false), p("Retry", true), p(" the fetch", false)]
        );
        assert_eq!(
            pieces("retry now", &[range(0, 5), range(6, 9)]),
            [p("retry", true), p(" ", false), p("now", true)]
        );
        assert_eq!(
            pieces("abcdef", &[range(3, 5), range(1, 4)]),
            [p("a", false), p("bcde", true), p("f", false)]
        );
        assert_eq!(
            pieces("abc", &[range(0, 2), range(2, 99), range(1, 1)]),
            [p("abc", true)]
        );
        assert_eq!(pieces("abc", &[range(50, 60)]), [p("abc", false)]);
        assert_eq!(pieces("", &[range(0, 3)]), []);
        // The emoji is two UTF-16 units: "fix" after it starts at 3.
        assert_eq!(
            pieces("😀 fix", &[range(3, 6)]),
            [p("😀 ", false), p("fix", true)]
        );
    }

    // Spec "signal labels".
    #[test]
    fn signals_are_named_and_explained() {
        assert_eq!(signal_label(SearchSignal::Lexical), "keyword");
        let detail = |rank, score, contribution| SearchSignalDetail {
            rank,
            score,
            contribution,
        };
        assert_eq!(
            signal_title(SearchSignal::Lexical, Some(&detail(2, 4.321, 0.016_129))),
            "keyword: rank 2, score 4.32, adds 0.0161"
        );
        assert_eq!(
            signal_title(SearchSignal::Semantic, Some(&detail(1, 0.5, 0.0164))),
            "semantic: rank 1, similarity 0.50, adds 0.0164"
        );
        assert_eq!(
            signal_title(SearchSignal::Exact, Some(&detail(1, 1.0, 0.0656))),
            "exact: rank 1, adds 0.0656"
        );
        assert_eq!(signal_title(SearchSignal::Lexical, None), "keyword");
    }

    // Spec "formatting".
    #[test]
    fn ids_and_dates_are_short() {
        assert_eq!(short_id("0123456789abcdef"), "01234567");
        let noon = chrono::Local
            .with_ymd_and_hms(2026, 1, 5, 12, 0, 0)
            .single()
            .map(|d| d.timestamp());
        assert_eq!(noon.map(hit_date).as_deref(), Some("2026-01-05"));
        assert_eq!(hit_date(0), "");
    }

    fn response(hits: usize, pool: u32, indexed: u32, coverage: Option<f64>) -> SearchResponse {
        let hit: SearchHit = SearchHit {
            object_id: gx_git_model::ObjectId::work_tree(),
            subject: String::new(),
            author: None,
            unix_time: 0,
            score: 0.0,
            matched_by: Vec::new(),
            signals: Default::default(),
            subject_ranges: Vec::new(),
            snippet: None,
        };
        SearchResponse {
            hits: vec![hit; hits],
            pool_size: pool,
            status: SearchIndexStatus {
                indexed_commits: indexed,
                window_limit: 20_000,
                is_window_truncated: false,
                semantic_model_id: coverage.map(|_| "m".to_owned()),
                semantic_coverage: coverage.unwrap_or(0.0),
            },
            notices: Vec::new(),
        }
    }

    // Spec `describeStatus`.
    #[test]
    fn the_status_line_counts_and_mentions_partial_coverage_only() {
        assert_eq!(
            describe_status(&response(1, 1, 12_345, None)),
            "1 result · 12,345 commits searched"
        );
        assert!(describe_status(&response(50, 200, 1, None)).contains("50 results (of 200)"));
        assert!(describe_status(&response(0, 0, 1, Some(0.42))).contains("semantic 42%"));
        assert!(!describe_status(&response(0, 0, 1, Some(1.0))).contains("semantic"));
    }

    // Spec `describeNotice`.
    #[test]
    fn every_notice_has_a_sentence_with_the_offending_value() {
        use SearchNoticeKind as K;
        for kind in [
            K::QueryTruncated,
            K::TermsDropped,
            K::ExclusionsOnly,
            K::InvalidDate,
            K::InvalidPath,
            K::SemanticUnavailable,
            K::WindowTruncated,
        ] {
            assert!(describe_notice(&SearchNotice { kind, detail: None }).len() > 10);
        }
        for (kind, detail) in [(K::InvalidDate, "since:soon"), (K::InvalidPath, "../x")] {
            let notice = SearchNotice {
                kind,
                detail: Some(detail.to_owned()),
            };
            assert!(describe_notice(&notice).contains(detail));
        }
    }

    // Spec "keyboard", `isSmartSearchActive`, `getSmartSearchScope`, `buildSmartSearchRequest`.
    #[test]
    fn the_cursor_stays_inside_and_the_request_follows_the_toggles() {
        assert_eq!(move_active(0, 1, 5), 1);
        assert_eq!(move_active(4, 1, 5), 4);
        assert_eq!(move_active(0, -1, 5), 0);
        assert_eq!(move_active(3, 10, 5), 4);
        assert_eq!(move_active(0, 1, 0), 0);
        assert!(is_active(true, "retry") && !is_active(true, "   ") && !is_active(false, "retry"));
        assert_eq!(scope(Branches::All), "all-branches");
        assert_eq!(scope(Branches::Current), "current-branch");
        assert_eq!(scope(Branches::Filtered), "current-branch");
        assert_eq!(
            request("retry author:ana", false, false, Branches::Current),
            json!({ "query": "retry author:ana", "scope": "current-branch", "matchCase": false, "wholeWord": false, "semantic": true })
        );
        assert_eq!(request("retry", true, false, Branches::All)["semantic"], false);
        assert_eq!(request("retry", false, true, Branches::All)["semantic"], false);
    }

    // Spec: 180 ms after the last change, once; a change starts the wait again; no wish forgets.
    #[test]
    fn a_search_is_asked_once_after_the_text_rests() {
        let mut state = SearchPanelState::default();
        assert_eq!(state.debounce(Some(json!("r")), 1.0), None);
        assert_eq!(state.debounce(Some(json!("re")), 1.1), None);
        assert_eq!(state.debounce(Some(json!("re")), 1.2), None);
        assert_eq!(state.debounce(Some(json!("re")), 1.29), Some(json!("re")));
        assert_eq!(state.debounce(Some(json!("re")), 2.0), None);
        assert_eq!(state.debounce(None, 2.1), None);
        assert_eq!(state.debounce(Some(json!("re")), 3.0), None);
        assert_eq!(state.debounce(Some(json!("re")), 3.2), Some(json!("re")));
    }
}
