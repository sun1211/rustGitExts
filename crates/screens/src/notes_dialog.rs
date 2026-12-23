//! The Edit notes dialog (spec: `dialogs/notes-dialog.tsx` `EditNotesDialog`, `dialogs/dialog-kit.tsx` `OperationDialog`): a 520 px sheet
//! titled "Edit notes" with one 8-row box holding the commit's `git notes` text, and Cancel / "Save notes". The box waits for the
//! note ("Loading notes…"): the commit's details are read afresh when the dialog opens, and typing before they landed would be
//! overwritten. "Save notes" stays off while the box is blank or the note has not arrived.
//!
//! Not built: the failed read of the details (the original's `renderAsync` error view); here the box keeps saying "Loading notes…".

use egui::{Context, FontId, Pos2, Rect, Sense, Ui, Vec2};
use gx_feature_refs::RefsState;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::{designed_width, weight_family};
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::text_area;
use gx_ui_kit::widgets::sheet::{keep_enter, show_sheet, FooterButton, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::operation_dialog::{error_box, Ended, Run, BODY_GAP};
use crate::Intent;

/// `width={520}`; the body is that less the borders and the 20 px sides.
pub const WIDTH: f32 = 520.0;
const BODY_WIDTH: f32 = WIDTH - 42.0;
/// `<TextArea rows={8}>`: eight lines of the 13 px text at `line-height: 1.4`, 5 px of padding above and below, a 1 px border.
const AREA_HEIGHT: f32 = 8.0 * 13.0 * 1.4 + 10.0 + 2.0;
/// `.loading-block { min-height: 48px }`: the spinner and its words, centred.
const LOADING_HEIGHT: f32 = 48.0;
/// The spinner's size (`<Spinner size={16} />`) and the gap after it.
const SPINNER: f32 = 16.0;
const LOADING_GAP: f32 = 8.0;
const TEST_ID: &str = "notes-dialog";

/// Whether "Save notes" can be pressed: something other than blanks is typed and the note has arrived.
pub fn can_save(text: &str, loaded: bool) -> bool {
    !text.trim().is_empty() && loaded
}

/// What the box starts with: the commit's note, or nothing.
pub fn initial_text(note: Option<&str>) -> String {
    note.unwrap_or_default().to_owned()
}

/// The command that saves the note (`editNotes(objectId, text)`): the text goes in as typed.
pub fn save_params(object_id: &str, text: &str) -> Value {
    json!({ "action": "editNotes", "objectId": object_id, "message": text })
}

/// What the dialog's frame ended with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    /// Still open.
    Open,
    /// Cancel, Escape or the close control.
    Cancelled,
    /// The note was saved (the sheet closed itself).
    Saved,
}

/// The dialog's fields and what is going on.
#[derive(Clone, Debug)]
pub struct NotesState {
    object_id: String,
    /// How many details answers `RefsState` had taken in when the dialog opened: the note is read from the first one after that.
    answers_at_open: u64,
    /// The box's text; `None` until the note arrived.
    text: Option<String>,
    run: Run,
    error: Option<String>,
}

impl NotesState {
    /// A dialog for `object_id`, opened when `answers_at_open` details answers had been taken in.
    pub fn new(object_id: String, answers_at_open: u64) -> Self {
        Self {
            object_id,
            answers_at_open,
            text: None,
            run: Run::default(),
            error: None,
        }
    }
}

/// Draws the dialog (if open), takes in the note when it arrives and sends what it was asked to do.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<NotesState>,
    out: &mut Vec<Intent>,
) -> After {
    let Some(mut st) = slot.take() else {
        return After::Open;
    };
    // 1. The operation it sent ended: success closes the sheet, git's refusal stays in the red box with the text kept.
    match st.run.settle(view, session) {
        Some(Ended::Succeeded) => return After::Saved,
        Some(Ended::Failed(words)) => st.error = Some(words),
        None => {}
    }
    // 2. The note: the first answer after the dialog opened that is about this commit fills the box (once).
    if st.text.is_none() {
        let fresh = view
            .session::<RefsState>(session)
            .filter(|refs| refs.details_answers() > st.answers_at_open)
            .and_then(|refs| refs.details())
            .filter(|details| details.object_id == st.object_id);
        if let Some(details) = fresh {
            let note = details.revision.as_ref().and_then(|r| r.notes.as_deref());
            st.text = Some(initial_text(note));
        }
    }
    let busy = st.run.is_busy();
    let can = can_save(st.text.as_deref().unwrap_or_default(), st.text.is_some()) && !busy;
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Save notes",
            test_id: "dialog-ok",
            primary: true,
            enabled: can,
        },
    ];
    let spec = SheetSpec {
        test_id: TEST_ID,
        title: "Edit notes",
        // The original passes no icon: the title bar keeps the blank slot.
        icon: "",
        tint: Tint::Accent,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: false,
    };
    let mut typing = false;
    let outcome = show_sheet(ctx, &spec, |ui| draw(ui, &mut st, &mut typing));
    // The box keeps Enter for itself while it has the keyboard (a line break, not OK); the next frame's sheet reads this.
    keep_enter(ctx, TEST_ID, typing);
    // 3. Cancel, Escape and the close control close it; Save notes sends it.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return After::Cancelled;
    }
    if (pressed == Some("dialog-ok") || (outcome.enter && !typing)) && can {
        st.error = None;
        out.push(Intent::Run {
            id: "repoTools.git".to_owned(),
            params: save_params(&st.object_id, st.text.as_deref().unwrap_or_default()),
            repo: Some(session.0),
        });
        st.run.start(view, session);
    }
    // 4. While the note is on its way or the command runs, the next frame must come without an input.
    if st.text.is_none() || busy {
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
    *slot = Some(st);
    After::Open
}

/// The box (or the loading block in its place), then git's words.
fn draw(ui: &mut Ui, st: &mut NotesState, typing: &mut bool) {
    let origin = ui.cursor().min;
    let at = |y: f32| Pos2::new(origin.x, origin.y + y);
    let mut y = match st.text.as_mut() {
        Some(text) => {
            let area = text_area(
                ui,
                Rect::from_min_size(at(0.0), Vec2::new(BODY_WIDTH, AREA_HEIGHT)),
                text,
                true,
                Some("notes-text"),
            );
            *typing = area.has_focus();
            AREA_HEIGHT
        }
        None => {
            loading(
                ui,
                Rect::from_min_size(at(0.0), Vec2::new(BODY_WIDTH, LOADING_HEIGHT)),
            );
            LOADING_HEIGHT
        }
    };
    let height = error_box(ui, at(y + BODY_GAP), BODY_WIDTH, st.error.as_deref());
    if height > 0.0 {
        y += BODY_GAP + height;
    }
    ui.allocate_space(Vec2::new(BODY_WIDTH, y));
}

/// "Loading notes…" (`LoadingBlock`): a spinner and the words, centred in the block.
fn loading(ui: &mut Ui, rect: Rect) {
    let d = Design::of(ui.visuals().dark_mode);
    let font = FontId::new(13.0, weight_family(400));
    let galley = ui
        .painter()
        .layout_no_wrap("Loading notes…".to_owned(), font.clone(), d.label_2);
    let text_width = designed_width(galley.size().x, font.size, ui.ctx().pixels_per_point());
    // 1. The spinner and the words are one group, centred as a whole.
    let left = rect.center().x - (SPINNER + LOADING_GAP + text_width) / 2.0;
    let spinner = Rect::from_center_size(
        Pos2::new(left + SPINNER / 2.0, rect.center().y),
        Vec2::splat(SPINNER),
    );
    ui.put(spinner, egui::Spinner::new().size(SPINNER));
    ui.painter().galley(
        Pos2::new(
            left + SPINNER + LOADING_GAP,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        d.label_2,
    );
    // 2. A node for the tests and the screen reader.
    let response = ui.interact(rect, ui.id().with("notes-loading"), Sense::hover());
    tag(ui.ctx(), &response, Some("notes-loading"));
    name(ui.ctx(), &response, "Loading notes…");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec (`okDisabled={anyOf(text.trim().length === 0, details.data === undefined)}`): Save notes waits for the note to load and for
    /// something other than blanks.
    #[test]
    fn save_notes_needs_a_loaded_note_and_some_text() {
        assert!(!can_save("", true));
        assert!(!can_save("  \n\t", true));
        assert!(!can_save("a note", false));
        assert!(can_save("a note", true));
    }

    /// Spec (`setText(details.data.revision?.notes ?? "")`): the box starts with the commit's note, or empty.
    #[test]
    fn the_box_starts_with_the_existing_note() {
        assert_eq!(initial_text(Some("Reviewed")), "Reviewed");
        assert_eq!(initial_text(None), "");
    }

    /// Spec (`editNotes(objectId, text)`): the command core runs, the text as typed.
    #[test]
    fn the_command_names_the_commit_and_carries_the_text_as_typed() {
        assert_eq!(
            save_params("abc", "line one\nline two\n"),
            serde_json::json!({ "action": "editNotes", "objectId": "abc", "message": "line one\nline two\n" })
        );
    }

    /// `<TextArea rows={8}>`: eight lines of 13 px text at `line-height: 1.4`, 5 px of padding above and below, a 1 px border; the loading
    /// block is `min-height: 48px`.
    #[test]
    fn the_box_is_eight_rows_high_and_the_loading_block_forty_eight() {
        assert_eq!(AREA_HEIGHT, 8.0 * 13.0 * 1.4 + 10.0 + 2.0);
        assert_eq!(LOADING_HEIGHT, 48.0);
    }
}
