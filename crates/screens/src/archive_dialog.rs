//! The Archive revision dialog (spec: `dialogs/repo-tools-dialogs.tsx` `ArchiveDialog`, `dialogs/pickers.tsx` `CommitPicker` /
//! `CommitSummary`, `dialogs/dialog-kit.tsx` `OperationDialog`, `ui-dom` `GroupBox` / `TextArea` / `RadioGroup`, the mac skin): a
//! resizable 640 x 600 window, so a panel (`resolvePresentation`: `resizable`), titled "Archive revision". It says "This revision will be
//! archived:", a box for the revision with the commit's card and its "Choose…" under it, the group "Filter files" ("Archive specific paths
//! only" with a 3-row box that is off until it is ticked, and "Take the files that have changed from the revision above to this one and
//! archive only those" with a box for the other revision) and the group "Archive format" (zip, tar).
//!
//! "Save as…" (and Enter) works through `prepareAndArchive` one step at a time, each step waiting for its answer: the revision is looked
//! up ("No revision selected." when it names no commit), the app is asked for the file to write (the name suggested is
//! `<repository folder>-<first 8 characters of the id>.<format>`; a cancelled pick changes nothing), when the second box is ticked its
//! revision is looked up ("Choose the revision to compare with.") and the files between the two are read, and then the dialog closes and
//! `git archive` runs in the process window, which stays up to show its outcome (`showOutput: true`).
//!
//! Deviations (recorded in `parity/STATUS.md`): the panel is modal and fixed in size (the original's is resizable and not modal);
//! the paths box is as wide as the body (the original gives `.ui-textarea` no width, so the browser's default applies, which could not
//! be measured here); a revision that is not a commit cannot be archived (core's lookup answers commits only).

use egui::{Context, Pos2, Rect, Ui, Vec2};
use gx_feature_files::{FilesState, Output, Request};
use gx_feature_revisions::RevisionsState;
use gx_git_model::models::status::GitItemStatus;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::widgets::form::{choice_enabled, text_area, text_box_hinted, CHOICE_SIZE, FIELD_HEIGHT};
use gx_ui_kit::widgets::panel::{show_panel, PanelSpec};
use gx_ui_kit::widgets::sheet::{hold_keys, FooterButton};
use serde_json::{json, Value};

use crate::branch_dialogs::{card_metrics, draw_card_choosing, lookup_answer, Lookup};
use crate::choose_commit_dialog::{self, Chooser};
use crate::operation_dialog::{
    error_box, error_height, group_head, radio, CHOICE_ROW, GROUP_HEAD, RADIO_GAP_X,
};
use crate::process_sheet::{self, SheetState};
use crate::Intent;

/// The panel's size (`width={640} height={600}`); its body is the width less the 38 points of border and padding.
pub const WIDTH: f32 = 640.0;
pub const HEIGHT: f32 = 600.0;
const BODY_WIDTH: f32 = WIDTH - 38.0;
/// A `<p>` (13 px on the 1.35 line height, `margin: 4px 0`).
const PARAGRAPH: f32 = 4.0 + 17.55 + 4.0;
/// A check box directly in a group box (`.ui-groupbox > .ui-checkbox { margin: 3px 0 }`).
const CHECK_MARGIN: f32 = 3.0;
/// `<TextArea rows={3}>`: three lines of the 13 px text at `line-height: 1.4`, 5 px of padding above and below, a 1 px border.
const AREA_HEIGHT: f32 = 3.0 * 13.0 * 1.4 + 10.0 + 2.0;
/// The resolve slot of the second box (the first uses the dialog's own, empty one).
const FROM_SLOT: &str = "archive-from";
/// What the boxes say while empty.
const HINT: &str = "Commit hash, branch or tag";

/// The two formats `git archive` writes (`"zip" | "tar"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Zip,
    Tar,
}

impl Format {
    /// The word of the radio, the file's ending and core's `format`.
    fn word(self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::Tar => "tar",
        }
    }
}

/// What the dialog is doing about a press of Save as… (`isPreparing` is "not Idle").
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    /// The revision box is being looked up.
    Resolving,
    /// The app was asked for the file to write; its answer comes in `picked`.
    Choosing {
        object_id: String,
    },
    /// A file was chosen and the other revision decides the files: its box is looked up, then the files between are read.
    Reading {
        object_id: String,
        file: String,
        /// The other revision's id once it is known (the read was sent for it).
        from: Option<String>,
    },
}

/// What looking a box up has come to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolved {
    Waiting,
    Missing,
    Found(String),
}

/// `resolveRevision`: a blank box never names a commit; `answer` is what the lookup of exactly this text said (`None` before it said
/// anything, `Some(None)` when the text names no commit).
pub fn revision_step(text: &str, answer: Option<Option<&str>>) -> Resolved {
    if text.trim().is_empty() {
        return Resolved::Missing;
    }
    match answer {
        None => Resolved::Waiting,
        Some(None) => Resolved::Missing,
        Some(Some(id)) => Resolved::Found(id.to_owned()),
    }
}

/// Whether Save as… can be pressed (`okDisabled={isPreparing}`).
pub fn can_save(phase: &Phase) -> bool {
    matches!(phase, Phase::Idle)
}

/// `basename`: what follows the last separator once the trailing ones are dropped.
fn basename(path: &str) -> &str {
    let trimmed = path.trim_end_matches(['/', '\\']);
    match trimmed.rfind(['/', '\\']) {
        Some(index) => &trimmed[index + 1..],
        None => trimmed,
    }
}

/// The name suggested for the file: `<repository folder>-<first 8 characters of the id>.<format>`.
pub fn file_name(repo_path: Option<&str>, object_id: &str, format: Format) -> String {
    let short: String = object_id.chars().take(8).collect();
    format!(
        "{}-{short}.{}",
        basename(repo_path.unwrap_or("archive")),
        format.word()
    )
}

/// One path per non-blank line of the box, trimmed.
pub fn typed_paths(text: &str) -> Vec<String> {
    text.split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The paths the archive is limited to: none when nothing is ticked; the typed ones when "Archive specific paths only" is; the files
/// that changed between the two revisions, without the deleted ones, when the other box is ticked (it is applied last, so it wins).
pub fn chosen_paths(use_paths: bool, typed: &str, changed: Option<&[GitItemStatus]>) -> Option<Vec<String>> {
    if let Some(files) = changed {
        return Some(
            files
                .iter()
                .filter(|file| !file.is_deleted)
                .map(|file| file.name.clone())
                .collect(),
        );
    }
    use_paths.then(|| typed_paths(typed))
}

/// The `repoTools.git` parameters of `createArchive(objectId, outputFile, format, paths)`.
pub fn archive_params(
    object_id: &str,
    output_file: &str,
    format: Format,
    paths: Option<Vec<String>>,
) -> Value {
    json!({
        "action": "archive",
        "revision": object_id,
        "outputFile": output_file,
        "format": format.word(),
        "paths": paths.unwrap_or_default(),
    })
}

/// Where each part of the body starts, in block flow, measured from the body's top.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub revision_box: f32,
    pub card: f32,
    pub filter_group: f32,
    pub use_paths: f32,
    pub paths: f32,
    pub use_diff: f32,
    pub diff_box: f32,
    pub format_group: f32,
    pub radios: f32,
    pub total: f32,
}

/// The body's rows for a card `card_height` high and an error taking `error` (its margin included, 0 for none).
pub fn layout(card_height: f32, error: f32) -> Layout {
    let revision_box = PARAGRAPH;
    let card = revision_box + FIELD_HEIGHT;
    // The group's own margin above (10) is part of its head; the first check box starts under the legend's float (clearance takes its
    // 3 px margin), every later one is 3 px under what is above it.
    let filter_group = card + card_height;
    let use_paths = filter_group + GROUP_HEAD;
    let paths = use_paths + CHOICE_ROW + CHECK_MARGIN;
    let use_diff = paths + AREA_HEIGHT + CHECK_MARGIN;
    let diff_box = use_diff + CHOICE_ROW + CHECK_MARGIN;
    // The 4 px under the first group collapse into the 10 px above the second.
    let format_group = diff_box + FIELD_HEIGHT;
    let radios = format_group + GROUP_HEAD;
    Layout {
        revision_box,
        card,
        filter_group,
        use_paths,
        paths,
        use_diff,
        diff_box,
        format_group,
        radios,
        total: radios + CHOICE_ROW + error,
    }
}

/// The dialog's fields and where it is in a press of Save as….
#[derive(Clone, Debug)]
pub struct ArchiveState {
    revision: String,
    format: Format,
    use_paths: bool,
    paths: String,
    use_diff: bool,
    diff_revision: String,
    lookup: Lookup,
    diff_lookup: Lookup,
    chooser: Option<Chooser>,
    /// The revision box asks for the keyboard until it has it.
    opening: bool,
    /// The paths box has the keyboard: Enter is a new line there, not a press of Save as….
    typing: bool,
    phase: Phase,
    error: Option<String>,
    /// What the app answered to the question for a file: `None` before it did, `Some(None)` when the pick was cancelled.
    picked: Option<Option<String>>,
    /// The folder of the repository, for the name suggested.
    repo_path: Option<String>,
}

impl ArchiveState {
    /// The fields as the original starts them: the revision it was opened at, zip, nothing filtered.
    pub fn new(revision: String, repo_path: Option<String>) -> Self {
        Self {
            lookup: Lookup::new(&revision),
            revision,
            format: Format::Zip,
            use_paths: false,
            paths: String::new(),
            use_diff: false,
            diff_revision: String::new(),
            diff_lookup: Lookup::in_slot("", FROM_SLOT),
            chooser: None,
            opening: true,
            typing: false,
            phase: Phase::Idle,
            error: None,
            picked: None,
            repo_path,
        }
    }

    /// The folder of the repository, once the window knows it (the dialog is opened from a menu that does not).
    pub fn set_repository(&mut self, path: Option<String>) {
        if self.repo_path.is_none() {
            self.repo_path = path;
        }
    }

    /// Whether the app is waiting for the answer to its question for a file.
    pub fn waits_for_file(&self) -> bool {
        matches!(self.phase, Phase::Choosing { .. }) && self.picked.is_none()
    }

    /// The app's answer to the question for a file (`None`: the pick was cancelled).
    pub fn deliver(&mut self, path: Option<String>) {
        if self.waits_for_file() {
            self.picked = Some(path);
        }
    }
}

/// The id the lookup in `slot` answered for exactly `text`.
fn answer_in(view: &ReadView<'_>, session: SessionId, slot: &str, text: &str) -> Option<Option<String>> {
    view.session::<RevisionsState>(session)
        .and_then(|s| s.resolved_in(slot))
        .filter(|a| a.expression == text)
        .map(|a| a.object_id.clone())
}

/// The files the last `filesBetween` read answered for exactly this pair.
fn files_between(
    view: &ReadView<'_>,
    session: SessionId,
    from: &str,
    to: &str,
) -> Option<Result<Vec<GitItemStatus>, String>> {
    let answer = view
        .session::<FilesState>(session)?
        .answer("filesBetween")
        .filter(|a| matches!(&a.request, Request::FilesBetween { from: f, to: t } if f == from && t == to))?;
    Some(match &answer.result {
        Ok(Output::Files(files)) => Ok(files.clone()),
        Ok(_) => Ok(Vec::new()),
        Err(error) => Err(error.clone()),
    })
}

/// What a frame of a press came to.
enum Next {
    /// Nothing yet.
    Stay,
    /// Back to Idle (with the error that was set, if any).
    Stop,
    /// Everything is known: close and archive.
    Run {
        object_id: String,
        file: String,
        paths: Option<Vec<String>>,
    },
}

/// One step of `prepareAndArchive`, taken when its answer is in.
fn drive(
    st: &mut ArchiveState,
    view: &ReadView<'_>,
    session: SessionId,
    ctx: &Context,
    out: &mut Vec<Intent>,
) -> Next {
    match st.phase.clone() {
        Phase::Idle => Next::Stay,
        // 1. The revision: its lookup says what it names; a commit goes on to the question for a file.
        Phase::Resolving => {
            let answer = answer_in(view, session, "", &st.revision);
            match revision_step(&st.revision, answer.as_ref().map(|a| a.as_deref())) {
                Resolved::Waiting => Next::Stay,
                Resolved::Missing => {
                    st.error = Some("No revision selected.".to_owned());
                    st.phase = Phase::Idle;
                    Next::Stop
                }
                Resolved::Found(object_id) => {
                    out.push(Intent::SaveFile {
                        name: file_name(st.repo_path.as_deref(), &object_id, st.format),
                    });
                    st.picked = None;
                    st.phase = Phase::Choosing { object_id };
                    Next::Stay
                }
            }
        }
        // 2. The file: a cancelled pick ends the press quietly, a path goes on.
        Phase::Choosing { object_id } => {
            let Some(picked) = st.picked.take() else {
                return Next::Stay;
            };
            let Some(file) = picked else {
                st.phase = Phase::Idle;
                return Next::Stop;
            };
            if st.use_diff {
                st.phase = Phase::Reading {
                    object_id,
                    file,
                    from: None,
                };
                return Next::Stay;
            }
            Next::Run {
                object_id,
                file,
                paths: chosen_paths(st.use_paths, &st.paths, None),
            }
        }
        // 3. The other revision, then the files between the two.
        Phase::Reading {
            object_id,
            file,
            from,
        } => {
            let Some(from) = from else {
                st.diff_lookup.step(ctx, session, &st.diff_revision, out);
                let answer = answer_in(view, session, FROM_SLOT, &st.diff_revision);
                return match revision_step(&st.diff_revision, answer.as_ref().map(|a| a.as_deref())) {
                    Resolved::Waiting => Next::Stay,
                    Resolved::Missing => {
                        st.error = Some("Choose the revision to compare with.".to_owned());
                        st.phase = Phase::Idle;
                        Next::Stop
                    }
                    Resolved::Found(from) => {
                        out.push(crate::file_tree_tab::read_request(
                            session,
                            crate::compare_dialog::files_request(&from, &object_id),
                        ));
                        st.phase = Phase::Reading {
                            object_id,
                            file,
                            from: Some(from),
                        };
                        Next::Stay
                    }
                };
            };
            match files_between(view, session, &from, &object_id) {
                None => Next::Stay,
                Some(Err(error)) => {
                    st.error = Some(error);
                    st.phase = Phase::Idle;
                    Next::Stop
                }
                Some(Ok(files)) => Next::Run {
                    object_id,
                    file,
                    paths: chosen_paths(st.use_paths, &st.paths, Some(&files)),
                },
            }
        }
    }
}

/// Draws the dialog (if open) and sends what it was asked to do.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<ArchiveState>,
    sheet: &mut SheetState,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    // 1. The commit chooser, when it is open, is drawn first so that it takes Escape and Enter before the panel does; a pick fills the box.
    if let Some(id) = choose_commit_dialog::show(ctx, view, session, &mut st.chooser, out) {
        st.revision = id;
    }
    //    The card of the revision is asked 150 ms after the last keystroke.
    st.lookup.step(ctx, session, &st.revision, out);
    let (card, _) = lookup_answer(view, session, &st.revision);
    // 2. The panel.
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Save as…",
            test_id: "dialog-ok",
            primary: true,
            enabled: can_save(&st.phase),
        },
    ];
    let spec = PanelSpec {
        test_id: "archive-dialog",
        title: "Archive revision",
        icon: "file-archive",
        width: WIDTH,
        height: HEIGHT,
        buttons: &buttons,
        keys: true,
        plain_body: false,
        footer_strip: None,
        over_dialog: false,
        covered: st.chooser.is_some(),
    };
    hold_keys(ctx, "archive-dialog", st.typing);
    let mut typing = false;
    let outcome = show_panel(ctx, &spec, |ui| draw(ui, &mut st, &card, &mut typing));
    st.typing = typing;
    // 3. Cancel, Escape (also from the paths box) and the close control close it.
    let escape = outcome.escape || (st.typing && ctx.input(|i| i.key_pressed(egui::Key::Escape)));
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || escape || outcome.close {
        return;
    }
    // 4. Save as… and Enter start a press; every frame takes the step whose answer has come.
    if (pressed == Some("dialog-ok") || outcome.enter) && can_save(&st.phase) {
        st.error = None;
        st.phase = Phase::Resolving;
    }
    match drive(&mut st, view, session, ctx, out) {
        Next::Stay => {}
        Next::Stop => {}
        Next::Run {
            object_id,
            file,
            paths,
        } => {
            // The dialog is gone and the operation reports its own outcome, in the process window (`showOutput: true`).
            process_sheet::begin(sheet, view, session, "Archive");
            out.push(Intent::Run {
                id: "repoTools.git".to_owned(),
                params: archive_params(&object_id, &file, st.format, paths),
                repo: Some(session.0),
            });
            return;
        }
    }
    if !can_save(&st.phase) {
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
    *slot = Some(st);
}

/// A check box row at `top_left` (the box is centred in its row of [`CHOICE_ROW`]); returns whether it was pressed.
fn check_row(ui: &mut Ui, top_left: Pos2, label: &str, checked: bool, test_id: &str) -> bool {
    let at = Pos2::new(top_left.x, top_left.y + (CHOICE_ROW - CHOICE_SIZE) / 2.0);
    choice_enabled(ui, at, label, checked, test_id, true).clicked()
}

/// The body.
fn draw(ui: &mut Ui, st: &mut ArchiveState, card: &crate::branch_dialogs::Card, typing: &mut bool) {
    let origin = ui.cursor().min;
    let at = |y: f32| Pos2::new(origin.x, origin.y + y);
    let (card_height, _) = card_metrics(card, true);
    let message = error_height(ui, BODY_WIDTH, st.error.as_deref());
    let l = layout(card_height, message);
    // 1. "This revision will be archived:", the box (it has the keyboard) and the card with its "Choose…".
    crate::cherry_pick_dialog::paragraph(ui, at(0.0), "This revision will be archived:");
    let revision_box = text_box_hinted(
        ui,
        Rect::from_min_size(at(l.revision_box), Vec2::new(BODY_WIDTH, FIELD_HEIGHT)),
        &mut st.revision,
        true,
        Some("archive-revision"),
        HINT,
    );
    if st.opening {
        if revision_box.has_focus() {
            st.opening = false;
        } else {
            revision_box.request_focus();
        }
    }
    let (_, choose) = draw_card_choosing(ui, at(l.card), BODY_WIDTH, card, true);
    if choose {
        st.chooser = Some(Chooser::new());
    }
    // 2. "Filter files".
    group_head(
        ui,
        at(l.filter_group),
        BODY_WIDTH,
        "Filter files",
        "archive-filter-group",
    );
    if check_row(
        ui,
        at(l.use_paths),
        "Archive specific paths only",
        st.use_paths,
        "archive-use-paths",
    ) {
        st.use_paths = !st.use_paths;
    }
    let area = text_area(
        ui,
        Rect::from_min_size(at(l.paths), Vec2::new(BODY_WIDTH, AREA_HEIGHT)),
        &mut st.paths,
        st.use_paths,
        Some("archive-paths"),
    );
    *typing = area.has_focus();
    if check_row(
        ui,
        at(l.use_diff),
        "Take the files that have changed from the revision above to this one and archive only those",
        st.use_diff,
        "archive-use-diff",
    ) {
        st.use_diff = !st.use_diff;
    }
    text_box_hinted(
        ui,
        Rect::from_min_size(at(l.diff_box), Vec2::new(BODY_WIDTH, FIELD_HEIGHT)),
        &mut st.diff_revision,
        true,
        Some("archive-diff-revision"),
        HINT,
    );
    // 3. "Archive format".
    group_head(
        ui,
        at(l.format_group),
        BODY_WIDTH,
        "Archive format",
        "archive-format-group",
    );
    let mut x = 0.0;
    for (format, id) in [
        (Format::Zip, "archive-format-zip"),
        (Format::Tar, "archive-format-tar"),
    ] {
        let (pressed, width) = radio(
            ui,
            Pos2::new(origin.x + x, origin.y + l.radios),
            format.word(),
            st.format == format,
            id,
        );
        if pressed {
            st.format = format;
        }
        x += width + RADIO_GAP_X;
    }
    // 4. What went wrong (its margin is part of its height).
    error_box(ui, at(l.radios + CHOICE_ROW), BODY_WIDTH, st.error.as_deref());
    ui.allocate_space(Vec2::new(BODY_WIDTH, l.total));
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_git_model::models::status::GitItemStatus;

    /// Spec (`prepareAndArchive`): the file is suggested as `<basename of the repository>-<first 8 characters of the id>.<format>`
    /// (`basename` drops trailing separators and takes what follows the last `/` or `\`); without a repository it is `archive`.
    #[test]
    fn the_suggested_file_is_the_repository_name_the_short_id_and_the_format() {
        let id = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(
            file_name(Some("/work/proj"), id, Format::Zip),
            "proj-01234567.zip"
        );
        assert_eq!(
            file_name(Some("/work/proj/"), id, Format::Tar),
            "proj-01234567.tar"
        );
        assert_eq!(
            file_name(Some("C:\\work\\proj\\"), id, Format::Zip),
            "proj-01234567.zip"
        );
        assert_eq!(file_name(None, id, Format::Zip), "archive-01234567.zip");
    }

    /// Spec (`paths.split("\n").map(trim).filter(length > 0)`): one path per line, blanks dropped.
    #[test]
    fn the_paths_box_gives_one_path_per_non_blank_line() {
        assert_eq!(
            typed_paths("a.txt\n  b.txt \n\n   \nc/d\n"),
            ["a.txt", "b.txt", "c/d"]
        );
        assert!(typed_paths("").is_empty());
        assert!(typed_paths(" \n\t\n").is_empty());
    }

    fn item(name: &str, deleted: bool) -> GitItemStatus {
        GitItemStatus {
            name: name.to_owned(),
            is_deleted: deleted,
            ..GitItemStatus::default()
        }
    }

    /// Spec: which files go into the archive. Nothing ticked: no filter at all (`undefined`); "Archive specific paths only": the typed
    /// lines, even when there are none; "Take the files that have changed…": the files between the two revisions without the deleted
    /// ones (a deleted file is not in the revision), and this wins over typed paths (`selectedPaths = …` runs last).
    #[test]
    fn the_filter_is_off_the_typed_paths_or_the_changed_files() {
        assert_eq!(chosen_paths(false, "a", None), None);
        assert_eq!(
            chosen_paths(true, "a\n b ", None),
            Some(vec!["a".to_owned(), "b".to_owned()])
        );
        assert_eq!(chosen_paths(true, "", None), Some(Vec::new()));
        let changed = [
            item("kept.txt", false),
            item("gone.txt", true),
            item("new/x.rs", false),
        ];
        assert_eq!(
            chosen_paths(true, "typed", Some(&changed)),
            Some(vec!["kept.txt".to_owned(), "new/x.rs".to_owned()])
        );
        assert_eq!(
            chosen_paths(false, "", Some(&changed)),
            Some(vec!["kept.txt".to_owned(), "new/x.rs".to_owned()])
        );
    }

    /// Spec (`createArchive(objectId, outputFile, format, selectedPaths)`): the command core runs, with no `paths` key's worth of
    /// filter when none was chosen.
    #[test]
    fn the_command_names_the_commit_the_file_the_format_and_the_paths() {
        assert_eq!(
            archive_params("abc", "/out/r.tar", Format::Tar, Some(vec!["a".to_owned()])),
            serde_json::json!({
                "action": "archive", "revision": "abc", "outputFile": "/out/r.tar", "format": "tar", "paths": ["a"]
            })
        );
        assert_eq!(
            archive_params("abc", "/out/r.zip", Format::Zip, None),
            serde_json::json!({
                "action": "archive", "revision": "abc", "outputFile": "/out/r.zip", "format": "zip", "paths": []
            })
        );
    }

    /// Spec (`resolveRevision` → `undefined` → "No revision selected."; `from === undefined` → "Choose the revision to compare with."):
    /// a blank box never resolves; an answer that has no commit is a refusal; no answer yet is a wait.
    #[test]
    fn a_box_is_found_missing_or_still_being_looked_up() {
        assert_eq!(revision_step("", None), Resolved::Missing);
        assert_eq!(revision_step("  ", Some(Some("abc"))), Resolved::Missing);
        assert_eq!(revision_step("main", None), Resolved::Waiting);
        assert_eq!(revision_step("nope", Some(None)), Resolved::Missing);
        assert_eq!(
            revision_step("main", Some(Some("abc"))),
            Resolved::Found("abc".to_owned())
        );
    }

    /// The CSS arithmetic of the body, in block flow: a `<p>` (4 px margins) then the box and the card, the "Filter files" group (head, check
    /// box with 3 px margins, the 3-row text area, a second check box, the second box), the "Archive format" group a rule after it
    /// (the 4 px under the first group collapses into the second's 10 px above), the radios, and the error box last.
    #[test]
    fn the_body_stacks_as_the_css_does() {
        let l = layout(48.0, 0.0);
        assert_eq!(l.revision_box, 25.55);
        assert_eq!(l.card, 25.55 + 24.0);
        assert_eq!(l.filter_group, l.card + 48.0);
        assert_eq!(l.use_paths, l.filter_group + GROUP_HEAD);
        assert_eq!(l.paths, l.use_paths + CHOICE_ROW + 3.0);
        assert_eq!(l.use_diff, l.paths + 66.6 + 3.0);
        assert_eq!(l.diff_box, l.use_diff + CHOICE_ROW + 3.0);
        assert_eq!(l.format_group, l.diff_box + 24.0);
        assert_eq!(l.radios, l.format_group + GROUP_HEAD);
        assert_eq!(l.total, l.radios + CHOICE_ROW);
        // A message under the groups adds its own height (it carries its 8 px margin).
        assert_eq!(layout(48.0, 40.0).total, l.total + 40.0);
        // A taller card moves everything under it.
        assert_eq!(layout(60.0, 0.0).total, l.total + 12.0);
    }

    /// Spec (`okDisabled={isPreparing}`): Save as… waits while a press is being worked through.
    #[test]
    fn save_as_waits_while_a_press_is_being_prepared() {
        assert!(can_save(&Phase::Idle));
        assert!(!can_save(&Phase::Resolving));
        assert!(!can_save(&Phase::Choosing {
            object_id: "abc".to_owned()
        }));
    }
}
