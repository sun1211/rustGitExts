//! The Delete tag dialog (spec: `dialogs/tag-dialogs.tsx` `DeleteTagDialog`, `dialogs/pickers.tsx` `RemoteSelect`, `styles.css`
//! `p { margin: 4px 0 }` and `.muted`, `skins/mac.css` `.ui-dialog-icon-danger`): a 500 px sheet with "Select tag" (a box that offers
//! the repository's tags, as the browser's `<datalist>` does), the sentence "This will delete the selected tag from the (local)
//! repository.", the box "Delete tag also from the following remote(s):" and the select of the remotes. Cancel / "Delete" (red).
//! Delete removes the tag here (`git tag -d`); with the box ticked the removal on the remote follows as its own operation in the process
//! sheet (`git push <remote> :refs/tags/<tag>`, labelled "Delete tag <tag> from <remote>").

use egui::{Context, FontId, Pos2, Rect, Ui, Vec2};
use gx_feature_refs::RefsState;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice_enabled, select_box, text_box_hinted, CHOICE_SIZE, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::TEXT_NUDGE_Y;
use gx_ui_kit::widgets::popover_menu::{self, Entry, Lead, Row};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::checkout_dialog::matching;
use crate::delete_branch_dialog::P_MARGIN;
use crate::operation_dialog::{
    caption, error_box, Ended, Run, BODY_GAP, CAPTION_GAP, CAPTION_LINE, CHOICE_ROW,
};
use crate::process_sheet::{self, SheetState};
use crate::tag_dialog::default_remote;
use crate::Intent;

/// `<OperationDialog width={500}>`; the body is the width less the borders and the 20 px sides.
const WIDTH: f32 = 500.0;
const BODY_WIDTH: f32 = WIDTH - 42.0;
const SUGGEST_ID: &str = "delete-tag-suggestions";
const REMOTE_LIST_ID: &str = "delete-tag-remote-list";

/// Whether Delete can be pressed: a tag typed and nothing running (`okDisabled={tag.trim().length === 0}`).
pub fn can_delete(tag: &str, busy: bool) -> bool {
    !tag.trim().is_empty() && !busy
}

/// What the sheet says instead of sending: core never starts git for a name that starts with a dash (the window ignores a refused command).
pub fn refusal(tag: &str) -> Option<String> {
    // A name that starts with a dash would be an option to git: core never starts git for it.
    let trimmed = tag.trim();
    trimmed
        .starts_with('-')
        .then(|| format!("\"{trimmed}\" is not a valid tag name."))
}

/// The command that deletes the tag here (`deleteTags([tag.trim()])`).
pub fn delete_params(tag: &str) -> Value {
    json!({ "names": [tag.trim()] })
}

/// The command that deletes it on the remote: a deleting ref with no local side (`pushMultiple(remote, [{ localBranch: "", remoteBranch:
/// "refs/tags/<tag>", delete: true }])`).
pub fn remote_delete_params(remote: &str, tag: &str) -> Value {
    json!({
        "remote": remote,
        "refs": [{ "localBranch": "", "remoteBranch": format!("refs/tags/{}", tag.trim()), "delete": true }],
    })
}

/// The command's parameters with the person's yes.
fn consented(mut params: Value) -> Value {
    params["confirmed"] = Value::Bool(true);
    params
}

/// The name of that operation in the process sheet (`Delete tag <tag> from <remote>`).
pub fn remote_label(tag: &str, remote: &str) -> String {
    format!("Delete tag {} from {remote}", tag.trim())
}

/// The sheet's fields and what is going on.
#[derive(Clone, Debug)]
pub struct DeleteTagState {
    tag: String,
    delete_remote: bool,
    /// The remote the select shows; `None` until the repository's remotes are known (the select then reads `origin`).
    remote: Option<String>,
    run: Run,
    error: Option<String>,
    /// The tag that was deleted here and the remote to delete it from, while the sheet waits for the operation.
    pending_remote: Option<(String, String)>,
    opening: bool,
    suggesting: bool,
    name_box: Option<Rect>,
    list_open: bool,
    select_anchor: Option<Rect>,
}

impl DeleteTagState {
    /// The fields as the original starts them: `tag` typed (empty from the menu bar), the remote box off.
    pub fn new(tag: String) -> Self {
        Self {
            tag,
            delete_remote: false,
            remote: None,
            run: Run::default(),
            error: None,
            pending_remote: None,
            opening: true,
            suggesting: false,
            name_box: None,
            list_open: false,
            select_anchor: None,
        }
    }
}

/// What the repository tells the sheet: its tags (without peeled entries) and its remotes.
struct Facts {
    tags: Vec<String>,
    remotes: Vec<String>,
}

fn facts(view: &ReadView<'_>, session: SessionId) -> Facts {
    let refs = view.session::<RefsState>(session);
    let mut tags: Vec<String> = refs
        .map(|r| {
            r.tags()
                .into_iter()
                .filter(|t| !t.is_dereference)
                .map(|t| t.name.clone())
                .collect()
        })
        .unwrap_or_default();
    tags.sort();
    Facts {
        tags,
        remotes: refs
            .and_then(RefsState::overview)
            .map(|o| o.remotes.iter().map(|r| r.name.clone()).collect())
            .unwrap_or_default(),
    }
}

/// Draws the sheet (if open) and sends what it was asked to do.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<DeleteTagState>,
    sheet: &mut SheetState,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    let facts = facts(view, session);
    // 1. The select follows the repository's remotes (`origin`, or the first one when `origin` is not among them) until it is chosen.
    let remote = st
        .remote
        .clone()
        .filter(|r| facts.remotes.contains(r))
        .unwrap_or_else(|| default_remote(&facts.remotes));
    // 2. The tag is gone here: close, and delete it on the remote when that box was ticked (its own operation, shown in the process sheet).
    match st.run.settle(view, session) {
        Some(Ended::Succeeded) => {
            if let Some((tag_name, from)) = st.pending_remote.take() {
                process_sheet::begin(sheet, view, session, &remote_label(&tag_name, &from));
                out.push(Intent::Run {
                    id: "remote.pushRefs".to_owned(),
                    // Why `confirmed`: core asks before any remote delete; the person ticked the box and pressed Delete.
                    params: consented(remote_delete_params(&from, &tag_name)),
                    repo: Some(session.0),
                });
            }
            return;
        }
        Some(Ended::Failed(words)) => {
            st.error = Some(words);
            st.pending_remote = None;
        }
        None => {}
    }
    let can = can_delete(&st.tag, st.run.is_busy());
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Delete",
            test_id: "dialog-ok",
            primary: true,
            enabled: can,
        },
    ];
    let spec = SheetSpec {
        test_id: "delete-tag-dialog",
        title: "Delete tag",
        icon: "delete-file",
        tint: Tint::Danger,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: true,
        above_dialogs: false,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw(ui, &mut st, &remote));
    show_suggestions(ctx, &mut st, &facts);
    if st.list_open {
        show_remote_list(ctx, &mut st, &facts);
    }
    // 3. Cancel, Escape and the close control close it; Delete and Enter send it.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return;
    }
    if (pressed == Some("dialog-ok") || outcome.enter) && can {
        send(view, session, &mut st, &remote, out);
    }
    *slot = Some(st);
}

/// Sends the command, or says in the red box why it cannot go (`submit`).
fn send(
    view: &ReadView<'_>,
    session: SessionId,
    st: &mut DeleteTagState,
    remote: &str,
    out: &mut Vec<Intent>,
) {
    st.error = None;
    st.suggesting = false;
    if let Some(sentence) = refusal(&st.tag) {
        st.error = Some(sentence);
        return;
    }
    st.pending_remote = st
        .delete_remote
        .then(|| (st.tag.trim().to_owned(), remote.to_owned()));
    out.push(Intent::Run {
        id: "branches.deleteTags".to_owned(),
        params: delete_params(&st.tag),
        repo: Some(session.0),
    });
    st.run.start(view, session);
}

/// The tags that contain what was typed, as a list under the box (the browser's `<datalist>`): a press on one fills the box.
fn show_suggestions(ctx: &Context, st: &mut DeleteTagState, facts: &Facts) {
    let (Some(anchor), true) = (st.name_box, st.suggesting) else {
        return;
    };
    let rows: Vec<Entry> = matching(&facts.tags, &st.tag)
        .into_iter()
        .map(|name| {
            Entry::Row(Row {
                id: name.clone(),
                test_id: "delete-tag-option".to_owned(),
                label: name,
                lead: Lead::Check(false),
                shortcut: None,
                enabled: true,
                tooltip: None,
            })
        })
        .collect();
    if rows.is_empty() {
        st.suggesting = false;
        return;
    }
    let outcome = popover_menu::show_ordered(
        ctx,
        SUGGEST_ID,
        anchor,
        anchor.width(),
        &rows,
        &mut [],
        false,
        egui::Order::Debug,
    );
    if let Some(chosen) = outcome.chosen {
        st.tag = chosen;
        st.suggesting = false;
    } else if outcome.close {
        st.suggesting = false;
    }
}

/// The list of the remote select, above the sheet: the remotes, the shown one checked.
fn show_remote_list(ctx: &Context, st: &mut DeleteTagState, facts: &Facts) {
    let Some(anchor) = st.select_anchor else {
        return;
    };
    let shown = st
        .remote
        .clone()
        .filter(|r| facts.remotes.contains(r))
        .unwrap_or_else(|| default_remote(&facts.remotes));
    let rows: Vec<Entry> = facts
        .remotes
        .iter()
        .map(|remote| {
            Entry::Row(Row {
                id: remote.clone(),
                test_id: "delete-tag-remote-option".to_owned(),
                label: remote.clone(),
                lead: Lead::Check(*remote == shown),
                shortcut: None,
                enabled: true,
                tooltip: None,
            })
        })
        .collect();
    let outcome = popover_menu::show_ordered(
        ctx,
        REMOTE_LIST_ID,
        anchor,
        anchor.width(),
        &rows,
        &mut [],
        false,
        egui::Order::Debug,
    );
    if let Some(chosen) = outcome.chosen {
        st.remote = Some(chosen);
        st.list_open = false;
    } else if outcome.close || rows.is_empty() {
        st.list_open = false;
    }
}

/// The fields, the paragraph, the box and the select.
fn draw(ui: &mut Ui, st: &mut DeleteTagState, remote: &str) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let origin = ui.cursor().min;
    let at = |y: f32| Pos2::new(origin.x, origin.y + y);
    // 1. "Select tag": the caption, 4 px, the box; it asks for the keyboard until it has it, and offers the tags while it is used.
    caption(ui, at(0.0), BODY_WIDTH, "Select tag");
    let box_y = CAPTION_LINE + CAPTION_GAP;
    let box_rect = Rect::from_min_size(at(box_y), Vec2::new(BODY_WIDTH, FIELD_HEIGHT));
    let before = st.tag.clone();
    let response = text_box_hinted(ui, box_rect, &mut st.tag, true, Some("delete-tag-name"), "");
    st.name_box = Some(box_rect);
    if st.opening {
        if response.has_focus() {
            st.opening = false;
        } else {
            response.request_focus();
        }
    }
    if response.clicked() || st.tag != before {
        st.suggesting = true;
    }
    // 2. `<p className="muted">`: 12 px under the row, 4 px margins, one line.
    let p_top = box_y + FIELD_HEIGHT + BODY_GAP + P_MARGIN;
    let galley = ui.painter().layout_no_wrap(
        "This will delete the selected tag from the (local) repository.".to_owned(),
        FontId::new(13.0, weight_family(400)),
        d.label_2,
    );
    let text_height = galley.size().y.min(CHOICE_ROW);
    ui.painter().galley(
        Pos2::new(
            origin.x,
            origin.y + p_top + TEXT_NUDGE_Y + (CHOICE_ROW - text_height) / 2.0,
        ),
        galley,
        d.label_2,
    );
    // 3. The box, 4 px margin and 12 px gap under the paragraph.
    let remote_top = p_top + CHOICE_ROW + P_MARGIN + BODY_GAP;
    let tick = choice_enabled(
        ui,
        at(remote_top + (CHOICE_ROW - CHOICE_SIZE) / 2.0),
        "Delete tag also from the following remote(s):",
        st.delete_remote,
        "delete-tag-remote",
        true,
    );
    if tick.clicked() {
        st.delete_remote = !st.delete_remote;
    }
    // 4. The remote select, 12 px under the box, as wide as the body.
    let select_top = remote_top + CHOICE_ROW + BODY_GAP;
    let select_rect = Rect::from_min_size(at(select_top), Vec2::new(BODY_WIDTH, FIELD_HEIGHT));
    st.select_anchor = Some(select_rect);
    if select_box(ui, select_rect, remote, true, "delete-tag-remote-select").clicked() {
        st.list_open = !st.list_open;
    }
    // 5. git's words, 12 px under the select.
    let error_top = select_top + FIELD_HEIGHT + BODY_GAP;
    let error_height = error_box(ui, at(error_top), BODY_WIDTH, st.error.as_deref());
    let total = select_top
        + FIELD_HEIGHT
        + if error_height > 0.0 {
            BODY_GAP + error_height
        } else {
            0.0
        };
    ui.allocate_space(Vec2::new(BODY_WIDTH, total));
    let _ = (name, tag);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delete_waits_for_a_tag_and_an_idle_sheet() {
        assert!(can_delete("v1", false));
        assert!(!can_delete("  ", false), "no tag typed");
        assert!(!can_delete("v1", true), "a command is running");
    }

    /// Core refuses a name that starts with a dash without starting git; the sheet says so itself.
    #[test]
    fn a_name_git_would_read_as_an_option_is_refused_in_the_sheet() {
        assert_eq!(refusal("v1"), None);
        assert_eq!(refusal(" v1 "), None);
        assert_eq!(
            refusal(" -x ").as_deref(),
            Some("\"-x\" is not a valid tag name.")
        );
    }

    /// `deleteTags([tag.trim()])`.
    #[test]
    fn the_tag_is_deleted_here_by_its_trimmed_name() {
        assert_eq!(delete_params("  v1 "), json!({ "names": ["v1"] }));
    }

    /// `pushMultiple(remote, [{ localBranch: "", remoteBranch: "refs/tags/<tag>", delete: true }])`, labelled `Delete tag <tag> from <remote>`.
    #[test]
    fn the_tag_is_deleted_on_the_remote_by_a_deleting_ref() {
        assert_eq!(
            remote_delete_params("origin", " v1 "),
            json!({ "remote": "origin", "refs": [{ "localBranch": "", "remoteBranch": "refs/tags/v1", "delete": true }] })
        );
        assert_eq!(remote_label("v1", "origin"), "Delete tag v1 from origin");
        assert_eq!(consented(remote_delete_params("origin", "v1"))["confirmed"], true);
    }
}
