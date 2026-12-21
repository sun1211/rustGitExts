//! The "Open repositories" dialog and the way to it (spec: `dialogs/pick-repositories-dialog.tsx` `openRepositoryOrOfferScan`, `openAll`;
//! `styles.css` `.pick-repositories-*`; `skins/mac.css` `.ui-dialog-sheet`, `.ui-banner-warning`, `.ui-search`, `.ui-checkbox`, `.ui-link`).
//!
//! A folder that is not a repository but holds some (a "projects" folder) is not refused with an alert: the folder is searched and
//! what was found is offered in a sheet, with a filter, "Select all" / "Select none" and the repositories to tick. "Open" opens the
//! ticked ones one after another (one that cannot be opened does not stop the rest) and leaves the first listed one on screen.
//! When nothing is found the original refusal is told as before.
//!
//! No reference picture exists for it (the 42 captured states have none), so its geometry comes from the CSS numbers and is tested
//! against those, not against a photograph.

use std::collections::{BTreeSet, VecDeque};

use egui::{
    Align, Align2, Color32, Context, FontId, Layout, Pos2, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};
use gx_feature_workspace::{find_session, FoundRepo, WorkspaceState};
use gx_kernel::ReadView;
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice_wrapped, choice_wrapped_height, CHOICE_GAP, CHOICE_SIZE};
use gx_ui_kit::widgets::native::{search_input_boxed, EditBox, TEXT_NUDGE_Y};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};

use crate::alert_dialog::{watch_with, AlertState};
use crate::confirm_dialog::lay_out;
use crate::pick_model::{
    filter_repositories, found_label, initial_selection, open_label, paths_to_open, set_visible_selected,
    truncation_message,
};
use crate::Intent;

/// `<Dialog width={640}>`.
const WIDTH: f32 = 640.0;
/// The sheet's inner width: 640 less the two borders and the 20 px sides.
const BODY_WIDTH: f32 = WIDTH - 42.0;
/// 13 px text on the page's 1.35 line height.
const FONT: f32 = 13.0;
const LINE: f32 = 17.55;
/// `p { margin: 4px 0 }` (`styles.css`): the intro and the "no match" line.
const P_MARGIN: f32 = 4.0;
/// `.ui-dialog-body { gap: 12px }`.
const GAP: f32 = 12.0;
/// `.pick-repositories-tools` and `.pick-repositories-list` start 8 px lower than the gap puts them.
const TOP_MARGIN: f32 = 8.0;
/// `.ui-banner`: 12.5 px text, 10 px above and below, 12 px at the sides, a 1 px border, radius 8.
const BANNER_FONT: f32 = 12.5;
const BANNER_LINE: f32 = 16.875;
const BANNER_PAD: Vec2 = Vec2::new(12.0, 10.0);
const BANNER_RADIUS: u8 = 8;
/// `.pick-repositories-tools { gap: 10px }`; the field is 24 px high in a sheet (`.ui-dialog-sheet .ui-search`).
const TOOLS_GAP: f32 = 10.0;
const FIELD_HEIGHT: f32 = 24.0;
/// Where the edit sits in the field: after the 8 px padding, the 13 px icon and the 6 px gap; 8 px short of the right edge.
const FIELD_EDIT: EditBox = EditBox {
    left: 27.0,
    right: 8.0,
    height: 18.0,
};
/// `.pick-repositories-list { gap: 6px; max-height: 320px; overflow: auto }`.
const LIST_GAP: f32 = 6.0;
const LIST_MAX: f32 = 320.0;
/// `--c-link` of the light and dark skins (`skins/mac.css`).
const LINK_LIGHT: Color32 = Color32::from_rgb(0x09, 0x69, 0xda);
const LINK_DARK: Color32 = Color32::from_rgb(0x1f, 0x6f, 0xeb);

/// The dialog while it is open.
#[derive(Clone, Debug)]
pub struct PickDialog {
    folder: String,
    repositories: Vec<FoundRepo>,
    truncated_by: Option<String>,
    selected: BTreeSet<String>,
    filter: String,
    /// How high each repository's row is (its label wraps at the list's width), measured once on the first draw.
    heights: Vec<f32>,
}

impl PickDialog {
    /// A dialog for what a scan of `folder` found: a small folder starts fully ticked, a big one empty.
    pub fn new(folder: &str, repositories: Vec<FoundRepo>, truncated_by: Option<String>) -> Self {
        let selected = initial_selection(&repositories);
        Self {
            folder: folder.to_owned(),
            repositories,
            truncated_by,
            selected,
            filter: String::new(),
            heights: Vec::new(),
        }
    }
}

/// A refused open whose folder is being searched: the answer is the scan after `finished_before` scans were answered.
#[derive(Clone, Debug)]
struct Awaiting {
    path: String,
    key: String,
    finished_before: u64,
}

/// The repositories "Open" opens, one at a time: the next is asked for when the one before it is open or was refused.
#[derive(Clone, Debug, Default)]
struct OpenQueue {
    pending: VecDeque<String>,
    /// The folder asked for and how many refusals there were then.
    in_flight: Option<(String, u64)>,
    /// What opened so far, in list order.
    opened: Vec<String>,
    /// True from "Open" until the last one answered and the first listed one was brought back to the front.
    running: bool,
}

impl OpenQueue {
    fn start(&mut self, paths: Vec<String>) {
        self.pending = paths.into();
        self.opened.clear();
        self.in_flight = None;
        self.running = true;
    }

    /// The folder being opened by this queue (its refusal is not a reason to search it).
    fn owned(&self) -> Option<&str> {
        self.in_flight.as_ref().map(|(path, _)| path.as_str())
    }

    /// One step: collect the answer of the open in flight, then ask for the next, or bring the first listed one to the front.
    fn step(&mut self, view: &ReadView<'_>, out: &mut Vec<Intent>) {
        if !self.running {
            return;
        }
        let refused = view
            .slice::<WorkspaceState>()
            .map_or(0, WorkspaceState::open_failures);
        // 1. The open in flight answered: it is a session now, or it was refused (the alert told it).
        if let Some((path, refused_before)) = self.in_flight.clone() {
            if find_session(view, &path).is_some() {
                self.opened.push(path);
            } else if refused <= refused_before {
                // Not yet.
                return;
            }
            self.in_flight = None;
        }
        // 2. The next one.
        if let Some(path) = self.pending.pop_front() {
            out.push(Intent::run("workspace.open", serde_json::json!({ "path": path })));
            self.in_flight = Some((path, refused));
            return;
        }
        // 3. All answered: each open made its own session current, so the first listed one that opened is brought back to the front
        //    (opening a folder that is open focuses it).
        if self.opened.len() > 1 {
            out.push(Intent::run(
                "workspace.open",
                serde_json::json!({ "path": self.opened[0] }),
            ));
        }
        self.running = false;
    }
}

/// UI-only state: the dialog, the search it waits for and the opening of the ticked repositories.
#[derive(Clone, Debug, Default)]
pub struct PickState {
    dialog: Option<PickDialog>,
    awaiting: Option<Awaiting>,
    queue: OpenQueue,
}

impl PickState {
    /// The dialog that is open.
    pub fn dialog(&self) -> Option<&PickDialog> {
        self.dialog.as_ref()
    }
}

/// Called every frame, before anything is drawn: a refusal "not a git repository" starts the search of that folder instead of the
/// alert; the search's answer opens the dialog, or (nothing found) tells the refusal; the ticked repositories are opened in turn.
pub fn watch(view: &ReadView<'_>, alerts: &mut AlertState, state: &mut PickState, out: &mut Vec<Intent>) {
    // 1. The answer of the search that was asked for.
    settle_scan(view, alerts, state);
    // 2. A new refusal: a folder that exists but is not a repository is searched (a folder that is gone has nothing to search);
    //    the refusal of one of the repositories "Open" is opening is told as it is.
    let owned = state.queue.owned().map(str::to_owned);
    let mut searched: Option<(String, String)> = None;
    watch_with(view, alerts, |path, key| {
        if key == "workspace.notARepository" && owned.as_deref() != Some(path) {
            searched = Some((path.to_owned(), key.to_owned()));
            return true;
        }
        false
    });
    if let Some((path, key)) = searched {
        let finished_before = view
            .slice::<WorkspaceState>()
            .map_or(0, WorkspaceState::scans_finished);
        out.push(Intent::run("workspace.scan", serde_json::json!({ "path": path })));
        state.awaiting = Some(Awaiting {
            path,
            key,
            finished_before,
        });
    }
    // 3. The repositories that were ticked.
    state.queue.step(view, out);
}

/// The search answered: repositories found open the dialog, nothing found tells the refusal that started it.
fn settle_scan(view: &ReadView<'_>, alerts: &mut AlertState, state: &mut PickState) {
    let Some(awaiting) = state.awaiting.clone() else {
        return;
    };
    let Some(workspace) = view.slice::<WorkspaceState>() else {
        return;
    };
    // 1. Not answered yet, or the answer is the one of an older search.
    let Some(scan) = workspace.scan() else {
        return;
    };
    if workspace.scans_finished() <= awaiting.finished_before || scan.root != awaiting.path {
        return;
    }
    state.awaiting = None;
    // 2. Nothing in it (or it could not be read): the original error explains it.
    if scan.repositories.is_empty() {
        alerts.ask(crate::alert_dialog::for_open_failure(
            &awaiting.key,
            &awaiting.path,
        ));
        return;
    }
    state.dialog = Some(PickDialog::new(
        &awaiting.path,
        scan.repositories.clone(),
        scan.truncated_by.clone(),
    ));
}

/// What a frame of the dialog decided.
enum Decision {
    Stay,
    Close,
    Open(Vec<String>),
}

/// Draws the dialog when it is open.
pub fn show(ctx: &Context, state: &mut PickState) {
    let Some(mut dialog) = state.dialog.take() else {
        return;
    };
    let can_open = !dialog.selected.is_empty();
    let ok_label = open_label(dialog.selected.len());
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: &ok_label,
            test_id: "dialog-ok",
            primary: true,
            enabled: can_open,
        },
    ];
    let spec = SheetSpec {
        test_id: "pick-repositories-dialog",
        title: "Open repositories",
        icon: "repo-open",
        tint: Tint::Accent,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: false,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw_body(ui, &mut dialog));
    // Cancel, Escape and the close control close it; OK and Enter open what is ticked (nothing ticked: nothing happens).
    let pressed = outcome.pressed.as_deref();
    let decision = if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        Decision::Close
    } else if (pressed == Some("dialog-ok") || outcome.enter) && can_open {
        Decision::Open(paths_to_open(&dialog.repositories, &dialog.selected))
    } else {
        Decision::Stay
    };
    match decision {
        Decision::Stay => state.dialog = Some(dialog),
        Decision::Close => {}
        Decision::Open(paths) => state.queue.start(paths),
    }
}

/// The body: the intro, the warning when the list is cut, the filter row, the list.
fn draw_body(ui: &mut Ui, dialog: &mut PickDialog) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    // 1. The intro: where the search was made and how many it found.
    let found = found_label(dialog.repositories.len(), dialog.truncated_by.as_deref());
    let intro = format!(
        "\"{}\" is not a git repository, but {found} inside it. Choose the ones to open.",
        dialog.folder
    );
    draw_paragraph(ui, &d, &intro, "pick-repositories-intro");
    // 2. The warning that the list may be incomplete.
    if let Some(message) = truncation_message(dialog.truncated_by.as_deref()) {
        ui.add_space(GAP);
        draw_banner(ui, &d, message);
    }
    // 3. The filter row, once the list is long enough to need it.
    let total = dialog.repositories.len();
    if total >= 2 {
        ui.add_space(GAP + TOP_MARGIN);
        draw_tools(ui, &d, dialog);
    }
    // 4. The list.
    ui.add_space(GAP + TOP_MARGIN);
    draw_list(ui, &d, dialog);
}

/// A `<p>` (4 px above and below) of 13 px text wrapped at the body's width; a node so a test and a screen reader can read it.
fn draw_paragraph(ui: &mut Ui, d: &Design, text: &str, test_id: &str) {
    let galley = lay_out(
        ui,
        text,
        FontId::new(FONT, weight_family(400)),
        d.label,
        0.0,
        LINE,
        BODY_WIDTH,
    );
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(BODY_WIDTH, galley.size().y + 2.0 * P_MARGIN),
        Sense::hover(),
    );
    ui.painter()
        .galley(Pos2::new(rect.min.x, rect.min.y + P_MARGIN), galley, d.label);
    let node = ui.interact(rect, ui.id().with(test_id), Sense::hover());
    tag(ui.ctx(), &node, Some(test_id));
    name(ui.ctx(), &node, text);
}

/// `<Banner tone="warning">`: the warning ink on its tint and border, radius 8, no icon.
fn draw_banner(ui: &mut Ui, d: &Design, message: &str) {
    let galley = lay_out(
        ui,
        message,
        FontId::new(BANNER_FONT, weight_family(400)),
        d.warning,
        0.0,
        BANNER_LINE,
        BODY_WIDTH - 2.0 - 2.0 * BANNER_PAD.x,
    );
    let height = galley.size().y + 2.0 * BANNER_PAD.y + 2.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(BODY_WIDTH, height), Sense::hover());
    let radius = egui::CornerRadius::same(BANNER_RADIUS);
    ui.painter().rect_filled(rect, radius, tint_of(d.warning, 0.14));
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, tint_of(d.warning, 0.30)),
        StrokeKind::Inside,
    );
    ui.painter().galley(
        Pos2::new(rect.min.x + 1.0 + BANNER_PAD.x, rect.min.y + 1.0 + BANNER_PAD.y),
        galley,
        d.warning,
    );
    let node = ui.interact(rect, ui.id().with("pick-repositories-truncated"), Sense::hover());
    tag(ui.ctx(), &node, Some("pick-repositories-truncated"));
    name(ui.ctx(), &node, message);
}

/// The colour at an opacity (`rgba(…, a)` of the skin's tint and border tokens).
fn tint_of(colour: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), (alpha * 255.0) as u8)
}

/// The filter field, "n of m" and the two links, on one row 10 px apart; the field takes what the others leave.
fn draw_tools(ui: &mut Ui, d: &Design, dialog: &mut PickDialog) {
    let visible_count = filter_repositories(&dialog.repositories, &dialog.filter).len();
    let count_text = format!("{visible_count} of {}", dialog.repositories.len());
    let font = FontId::new(FONT, weight_family(400));
    let width_of = |ui: &Ui, text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), d.label)
            .size()
            .x
    };
    let (count_w, all_w, none_w) = (
        width_of(ui, &count_text),
        width_of(ui, "Select all"),
        width_of(ui, "Select none"),
    );
    let (row, _) = ui.allocate_exact_size(Vec2::new(BODY_WIDTH, FIELD_HEIGHT), Sense::hover());
    let mut cells = ui.new_child(
        UiBuilder::new()
            .max_rect(row)
            .layout(Layout::left_to_right(Align::Center)),
    );
    cells.spacing_mut().item_spacing = Vec2::new(TOOLS_GAP, 0.0);
    // 1. The field: the filter changes what the list shows, never what is ticked.
    let field_w = BODY_WIDTH - count_w - all_w - none_w - 3.0 * TOOLS_GAP;
    search_input_boxed(
        &mut cells,
        &mut dialog.filter,
        "Filter repositories",
        Vec2::new(field_w, FIELD_HEIGHT),
        FIELD_EDIT,
        Some("pick-repositories-filter"),
        false,
    );
    // 2. "n of m" in the secondary ink.
    let (count_rect, _) = cells.allocate_exact_size(Vec2::new(count_w, LINE), Sense::hover());
    cells.painter().text(
        Pos2::new(count_rect.min.x, count_rect.center().y + TEXT_NUDGE_Y),
        Align2::LEFT_CENTER,
        &count_text,
        font.clone(),
        d.label_2,
    );
    let node = cells.interact(
        count_rect,
        cells.id().with("pick-repositories-count"),
        Sense::hover(),
    );
    tag(cells.ctx(), &node, Some("pick-repositories-count"));
    name(cells.ctx(), &node, &count_text);
    // 3. The links act on the repositories the filter shows now.
    let visible: Vec<&FoundRepo> = filter_repositories(&dialog.repositories, &dialog.filter);
    let all = link(&mut cells, "Select all", all_w, "pick-repositories-select-all");
    let none = link(&mut cells, "Select none", none_w, "pick-repositories-select-none");
    if all {
        set_visible_selected(&mut dialog.selected, &visible, true);
    }
    if none {
        set_visible_selected(&mut dialog.selected, &visible, false);
    }
}

/// A text button drawn as a link (`.ui-link`: the link colour, underlined, 20 % brighter under the pointer).
fn link(ui: &mut Ui, text: &str, width: f32, test_id: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, LINE), Sense::click());
    let base = if ui.visuals().dark_mode {
        LINK_DARK
    } else {
        LINK_LIGHT
    };
    let colour = if response.hovered() {
        brighter(base, 1.2)
    } else {
        base
    };
    let font = FontId::new(FONT, weight_family(400));
    ui.painter().text(
        Pos2::new(rect.min.x, rect.center().y + TEXT_NUDGE_Y),
        Align2::LEFT_CENTER,
        text,
        font,
        colour,
    );
    let underline = rect.center().y + 7.0;
    ui.painter().line_segment(
        [Pos2::new(rect.min.x, underline), Pos2::new(rect.max.x, underline)],
        Stroke::new(1.0_f32, colour),
    );
    tag(ui.ctx(), &response, Some(test_id));
    name(ui.ctx(), &response, text);
    response.clicked()
}

/// `filter: brightness(k)`: every channel times `k`, at most 255.
fn brighter(colour: Color32, k: f32) -> Color32 {
    let scale = |c: u8| (f32::from(c) * k).round().min(255.0) as u8;
    Color32::from_rgb(scale(colour.r()), scale(colour.g()), scale(colour.b()))
}

/// The text of a repository's row: its name, an em dash and its path, as the original sets it.
fn row_label(repo: &FoundRepo) -> String {
    format!("{}  \u{2014}  {}", repo.name, repo.path)
}

/// The width the label of a row wraps at: the list's, less the box and its gap.
const LABEL_WIDTH: f32 = BODY_WIDTH - CHOICE_SIZE - CHOICE_GAP;

/// The list of found repositories: a check box per repository, 6 px apart, at most 320 px high and scrolling beyond that. A label
/// longer than the list wraps onto more lines. Only the rows in view are drawn, so a list of a thousand costs what a screenful does.
fn draw_list(ui: &mut Ui, d: &Design, dialog: &mut PickDialog) {
    // 1. How high each row is: measured once, since the labels and the width never change while the dialog is open.
    if dialog.heights.len() != dialog.repositories.len() {
        dialog.heights = dialog
            .repositories
            .iter()
            .map(|repo| choice_wrapped_height(ui, &row_label(repo), LABEL_WIDTH, LINE))
            .collect();
    }
    // 2. What the filter shows, with each row's height.
    let shown: Vec<usize> = dialog
        .repositories
        .iter()
        .enumerate()
        .filter(|(_, repo)| !filter_repositories(std::slice::from_ref(repo), &dialog.filter).is_empty())
        .map(|(index, _)| index)
        .collect();
    let heights: Vec<f32> = shown.iter().map(|&index| dialog.heights[index]).collect();
    let content = list_height(&heights);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(BODY_WIDTH, content.min(LIST_MAX)), Sense::hover());
    let mut inner = ui.new_child(UiBuilder::new().max_rect(rect));
    // 3. Nothing matches the filter: one line says so.
    if shown.is_empty() {
        let text = "No repository matches the filter.";
        let (line, _) =
            inner.allocate_exact_size(Vec2::new(BODY_WIDTH, LINE + 2.0 * P_MARGIN), Sense::hover());
        inner.painter().text(
            Pos2::new(line.min.x, line.min.y + P_MARGIN + LINE / 2.0 + TEXT_NUDGE_Y),
            Align2::LEFT_CENTER,
            text,
            FontId::new(FONT, weight_family(400)),
            d.label,
        );
        let node = inner.interact(line, inner.id().with("pick-repositories-empty"), Sense::hover());
        tag(inner.ctx(), &node, Some("pick-repositories-empty"));
        name(inner.ctx(), &node, text);
    } else {
        // 4. The rows in view: each at its own offset in the content, which is as high as all of them.
        egui::ScrollArea::vertical()
            .id_salt("pick-repositories-scroll")
            .max_height(LIST_MAX)
            .auto_shrink([false, false])
            .show_viewport(&mut inner, |ui, viewport| {
                let (area, _) = ui.allocate_exact_size(Vec2::new(BODY_WIDTH, content), Sense::hover());
                let mut top = 0.0;
                for (&index, &height) in shown.iter().zip(&heights) {
                    // Above the view: skipped; below it: the rest is skipped.
                    if top > viewport.max.y {
                        break;
                    }
                    if top + height >= viewport.min.y {
                        let repo = &dialog.repositories[index];
                        let checked = dialog.selected.contains(&repo.path);
                        let response = choice_wrapped(
                            ui,
                            Pos2::new(area.min.x, area.min.y + top),
                            &row_label(repo),
                            checked,
                            &format!("pick-repository-{}", repo.name),
                            LABEL_WIDTH,
                            LINE,
                        );
                        if response.clicked() {
                            if checked {
                                dialog.selected.remove(&repo.path);
                            } else {
                                dialog.selected.insert(repo.path.clone());
                            }
                        }
                    }
                    top += height + LIST_GAP;
                }
            });
    }
    let node = ui.interact(rect, ui.id().with("pick-repositories-list"), Sense::hover());
    tag(ui.ctx(), &node, Some("pick-repositories-list"));
}

/// What the list takes for rows of these heights: the rows and the 6 px between them, or the "no match" line.
fn list_height(heights: &[f32]) -> f32 {
    if heights.is_empty() {
        return LINE + 2.0 * P_MARGIN;
    }
    heights.iter().sum::<f32>() + (heights.len() - 1) as f32 * LIST_GAP
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `.pick-repositories-list`: rows 6 px apart, up to 320 px; the empty list is the 4 px-margined line.
    #[test]
    fn the_list_is_as_high_as_its_rows_and_their_gaps() {
        assert!((list_height(&[LINE]) - LINE).abs() < 1e-4);
        assert!((list_height(&[LINE, 2.0 * LINE, LINE]) - (4.0 * LINE + 2.0 * LIST_GAP)).abs() < 1e-4);
        assert!((list_height(&[]) - (LINE + 8.0)).abs() < 1e-4);
    }

    /// `brightness(1.2)` multiplies each channel and stops at white.
    #[test]
    fn a_link_under_the_pointer_is_twenty_percent_brighter() {
        assert_eq!(
            brighter(Color32::from_rgb(100, 200, 250), 1.2),
            Color32::from_rgb(120, 240, 255)
        );
    }

    fn found(path: &str) -> FoundRepo {
        FoundRepo {
            path: path.to_owned(),
            name: path.rsplit('/').next().unwrap_or(path).to_owned(),
        }
    }

    /// A folder with up to 50 repositories starts ticked, one with more starts empty; the filter and the ticks begin clean.
    #[test]
    fn a_new_dialog_starts_with_the_preselection_and_an_empty_filter() {
        let small = PickDialog::new("/p", vec![found("/p/a"), found("/p/b")], None);
        assert_eq!(small.selected.len(), 2);
        assert!(small.filter.is_empty());
        let many: Vec<FoundRepo> = (0..51).map(|i| found(&format!("/p/r{i}"))).collect();
        assert!(PickDialog::new("/p", many, None).selected.is_empty());
    }

    /// The queue asks for one folder at a time, in list order.
    #[test]
    fn opening_starts_with_the_first_listed_folder_and_waits_for_it() {
        let mut queue = OpenQueue::default();
        queue.start(vec!["/p/a".to_owned(), "/p/b".to_owned()]);
        assert!(queue.running);
        assert_eq!(queue.pending.front().map(String::as_str), Some("/p/a"));
        assert!(
            queue.owned().is_none(),
            "nothing is in flight before the first step"
        );
    }
}
