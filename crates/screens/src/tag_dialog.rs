//! The Create tag dialog (spec: `dialogs/tag-dialogs.tsx` `CreateTagDialog`, `TAG_KIND_OPTIONS`, `dialogs/pickers.tsx` `CommitPicker` /
//! `CommitSummary`, `skins/mac.css` `.ui-dialog-sheet .ui-form-row`, `.ui-textarea`, `.ui-dialog-icon-tag`): a 520 px sheet with the tag
//! colour on its icon. "Tag name" (it has the keyboard), "Create from" with the card of that commit, a kind select (Lightweight tag,
//! Annotated tag, Sign with default GPG, Sign with specific GPG) beside "Force", "Specific Key Id" (only for the specific key), "Message"
//! (4 rows, not for a lightweight tag) and "Push tag to '<remote>'". Cancel / "Create Tag". The tag is created at the commit the text names
//! (resolved first, as `resolveRevision` does); with "Push tag" ticked the push follows as its own operation in the process sheet.
//!
//! The card's "Choose…" button opens the commit chooser (`choose_commit_dialog.rs`, P7-03b); its pick fills the box.

use egui::{Context, Pos2, Rect, Ui, Vec2};
use gx_feature_refs::RefsState;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::form::{
    choice_enabled, choice_width, select_box, text_area, text_box_hinted, CHOICE_SIZE, FIELD_HEIGHT,
};
use gx_ui_kit::widgets::popover_menu::{self, Entry, Lead, Row};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::branch_dialogs::{draw_card_choosing, lookup_answer, Card, Lookup};
use crate::choose_commit_dialog::{self, Chooser};
use crate::operation_dialog::{
    caption, error_box, Ended, Run, BODY_GAP, CAPTION_GAP, CAPTION_LINE, CHOICE_ROW,
};
use crate::process_sheet::{self, SheetState};
use crate::Intent;

/// `<OperationDialog width={520}>`; the body is the width less the borders and the 20 px sides.
const WIDTH: f32 = 520.0;
const BODY_WIDTH: f32 = WIDTH - 42.0;
/// `rows={4}` of a 13 px text on `line-height: 1.4`, with 5 px above and below and a 1 px border.
const MESSAGE_HEIGHT: f32 = 4.0 * 13.0 * 1.4 + 2.0 * 5.0 + 2.0;
/// `.ui-form-field { gap: 6px }`: between the select and "Force".
const FIELD_GAP: f32 = 6.0;

/// How the tag is made (`TAG_KIND_OPTIONS`), in the order the select lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagKind {
    Lightweight,
    Annotate,
    SignDefault,
    SignSpecific,
}

impl TagKind {
    /// The select's options, in order.
    pub const ALL: [TagKind; 4] = [
        TagKind::Lightweight,
        TagKind::Annotate,
        TagKind::SignDefault,
        TagKind::SignSpecific,
    ];

    /// The value core reads (`operation`).
    pub fn word(self) -> &'static str {
        match self {
            TagKind::Lightweight => "lightweight",
            TagKind::Annotate => "annotate",
            TagKind::SignDefault => "sign-default-key",
            TagKind::SignSpecific => "sign-specific-key",
        }
    }

    /// The option's label.
    pub fn label(self) -> &'static str {
        match self {
            TagKind::Lightweight => "Lightweight tag",
            TagKind::Annotate => "Annotated tag",
            TagKind::SignDefault => "Sign with default GPG",
            TagKind::SignSpecific => "Sign with specific GPG",
        }
    }

    /// Whether the kind carries a message (`kind !== "lightweight"`).
    pub fn needs_message(self) -> bool {
        self != TagKind::Lightweight
    }

    /// Whether the kind names the key to sign with.
    pub fn needs_key(self) -> bool {
        self == TagKind::SignSpecific
    }
}

/// The remote the "Push tag" box names: `origin` unless the repository has remotes and `origin` is not among them (the first one then).
pub fn default_remote(remotes: &[String]) -> String {
    // 1. `origin` stays when it is listed, and while no remote is known; otherwise the first remote.
    if remotes.is_empty() || remotes.iter().any(|r| r == "origin") {
        return "origin".to_owned();
    }
    remotes[0].clone()
}

/// The label of the push box (`Push tag to '<remote>'`).
pub fn push_label(remote: &str) -> String {
    format!("Push tag to '{remote}'")
}

/// What the sheet says instead of sending, if anything: no commit behind "Create from", a name git would read as an option, a message
/// missing where the kind carries one (core refuses all three without starting git, and the window ignores a refused command).
pub fn refusal(name: &str, kind: TagKind, message: &str, commit: Option<&str>) -> Option<String> {
    // 1. The revision first, as the original resolves it before anything else.
    if commit.is_none() {
        return Some("Select 1 revision to create the tag on.".to_owned());
    }
    // 2. A name that starts with a dash would be an option to git: core never starts git for it.
    let trimmed = name.trim();
    if trimmed.starts_with('-') {
        return Some(format!("\"{trimmed}\" is not a valid tag name."));
    }
    // 3. A kind with a message needs one (core's own sentence, `branches.tagMessage`).
    if kind.needs_message() && message.trim().is_empty() {
        return Some("A tag with a message needs the message".to_owned());
    }
    None
}

/// The command that creates the tag (`createTag(name.trim(), objectId, { operation, force, signKeyId?, message? })`).
pub fn create_params(
    name: &str,
    object_id: &str,
    kind: TagKind,
    force: bool,
    key_id: &str,
    message: &str,
) -> Value {
    // 1. The options: the kind and Force always, the key only for the specific key.
    let mut options = json!({ "operation": kind.word(), "force": force });
    if kind.needs_key() {
        options["signKeyId"] = json!(key_id);
    }
    let mut params = json!({ "name": name.trim(), "objectId": object_id, "options": options });
    // 2. The message only when the kind has one and it is not blank (sent as typed).
    if kind.needs_message() && !message.trim().is_empty() {
        params["message"] = json!(message);
    }
    params
}

/// The push of the tag that was made (`pushTags(remote, { tag })`).
pub fn push_params(remote: &str, tag: &str) -> Value {
    json!({ "remote": remote, "tag": tag })
}

/// Whether Create Tag can be pressed: a name typed, nothing being looked up or sent.
pub fn can_create(name: &str, resolving: bool, busy: bool) -> bool {
    !name.trim().is_empty() && !resolving && !busy
}

/// The sheet's fields and what is going on.
#[derive(Clone, Debug)]
pub struct TagState {
    name: String,
    revision: String,
    kind: TagKind,
    message: String,
    key_id: String,
    force: bool,
    push: bool,
    run: Run,
    error: Option<String>,
    /// The tag that was created and the remote to push it to, while the sheet waits for the operation.
    pushing: Option<(String, String)>,
    /// The name box asks for the keyboard until it has it.
    opening: bool,
    lookup: Lookup,
    /// The "Choose…" panel, while it is open.
    chooser: Option<Chooser>,
    /// The kind select's list is showing, and where the select was drawn last frame.
    list_open: bool,
    select_anchor: Option<Rect>,
}

impl TagState {
    /// The fields as the original starts them: an annotated tag at `revision` (`HEAD` unless opened at one).
    pub fn new(revision: String) -> Self {
        Self {
            name: String::new(),
            lookup: Lookup::new(&revision),
            revision,
            kind: TagKind::Annotate,
            message: String::new(),
            key_id: String::new(),
            force: false,
            push: false,
            run: Run::default(),
            error: None,
            pushing: None,
            opening: true,
            chooser: None,
            list_open: false,
            select_anchor: None,
        }
    }
}

/// The repository's remote names.
fn remotes_of(view: &ReadView<'_>, session: SessionId) -> Vec<String> {
    view.session::<RefsState>(session)
        .and_then(RefsState::overview)
        .map(|o| o.remotes.iter().map(|r| r.name.clone()).collect())
        .unwrap_or_default()
}

/// Draws the sheet (if open) and sends what it was asked to do.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<TagState>,
    sheet: &mut SheetState,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    let remotes = remotes_of(view, session);
    let remote = default_remote(&remotes);
    // 1. The tag was created: close, and push it when that box was ticked (its own operation, shown in the process sheet).
    match st.run.settle(view, session) {
        Some(Ended::Succeeded) => {
            if let Some((tag_name, to)) = st.pushing.take() {
                process_sheet::begin(sheet, view, session, &format!("Push tag {tag_name}"));
                out.push(Intent::Run {
                    id: "remote.pushTags".to_owned(),
                    params: push_params(&to, &tag_name),
                    repo: Some(session.0),
                });
            }
            return;
        }
        Some(Ended::Failed(words)) => {
            st.error = Some(words);
            st.pushing = None;
        }
        None => {}
    }
    // 2. The commit chooser, when it is open, is drawn first so that it takes Escape and Enter before the sheet does; a pick fills the box.
    if let Some(id) = choose_commit_dialog::show(ctx, view, session, &mut st.chooser, out) {
        st.revision = id;
    }
    //    The card of "Create from".
    st.lookup.step(ctx, session, &st.revision, out);
    let (card, commit) = lookup_answer(view, session, &st.revision);
    let resolving = matches!(card, Card::Empty("Resolving…"));
    let can = can_create(&st.name, resolving, st.run.is_busy());
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Create Tag",
            test_id: "dialog-ok",
            primary: true,
            enabled: can,
        },
    ];
    let spec = SheetSpec {
        test_id: "create-tag-dialog",
        title: "Create tag",
        icon: "tag",
        tint: Tint::Tag,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: false,
    };
    let outcome = show_sheet(ctx, &spec, |ui| {
        draw(ui, &mut st, &card, &remote, !remotes.is_empty())
    });
    if st.list_open {
        show_kind_list(ctx, &mut st);
    }
    // 3. Cancel, Escape and the close control close it; Create Tag and Enter send it.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return;
    }
    if (pressed == Some("dialog-ok") || outcome.enter) && can {
        send(view, session, &mut st, commit.as_deref(), &remote, out);
    }
    *slot = Some(st);
}

/// Sends the command, or says in the red box why it cannot go (`submit`).
fn send(
    view: &ReadView<'_>,
    session: SessionId,
    st: &mut TagState,
    commit: Option<&str>,
    remote: &str,
    out: &mut Vec<Intent>,
) {
    st.error = None;
    if let Some(sentence) = refusal(&st.name, st.kind, &st.message, commit) {
        st.error = Some(sentence);
        return;
    }
    let Some(object_id) = commit else {
        return;
    };
    st.pushing = st.push.then(|| (st.name.trim().to_owned(), remote.to_owned()));
    out.push(Intent::Run {
        id: "branches.createTag".to_owned(),
        params: create_params(&st.name, object_id, st.kind, st.force, &st.key_id, &st.message),
        repo: Some(session.0),
    });
    st.run.start(view, session);
}

/// The list of the kind select, above the sheet: the four kinds, the current one checked.
fn show_kind_list(ctx: &Context, st: &mut TagState) {
    let Some(anchor) = st.select_anchor else {
        return;
    };
    let entries: Vec<Entry> = TagKind::ALL
        .iter()
        .map(|kind| {
            Entry::Row(Row {
                id: kind.word().to_owned(),
                test_id: "tag-kind-option".to_owned(),
                label: kind.label().to_owned(),
                lead: Lead::Check(*kind == st.kind),
                shortcut: None,
                enabled: true,
                tooltip: None,
            })
        })
        .collect();
    let outcome = popover_menu::show_ordered(
        ctx,
        "tag-kind-list",
        anchor,
        anchor.width(),
        &entries,
        &mut [],
        false,
        egui::Order::Debug,
    );
    if let Some(chosen) = outcome.chosen {
        if let Some(kind) = TagKind::ALL.iter().find(|k| k.word() == chosen) {
            st.kind = *kind;
        }
        st.list_open = false;
    } else if outcome.close {
        st.list_open = false;
    }
}

/// The fields, the card and the red box.
fn draw(ui: &mut Ui, st: &mut TagState, card: &Card, remote: &str, has_remotes: bool) {
    let _ = Design::of(ui.ctx().style().visuals.dark_mode);
    let origin = ui.cursor().min;
    let at = |y: f32| Pos2::new(origin.x, origin.y + y);
    let field = |y: f32| Rect::from_min_size(at(y), Vec2::new(BODY_WIDTH, FIELD_HEIGHT));
    // 1. "Tag name": the caption, 4 px, the box; it asks for the keyboard until it has it.
    caption(ui, at(0.0), BODY_WIDTH, "Tag name");
    let name_y = CAPTION_LINE + CAPTION_GAP;
    let name_box = text_box_hinted(ui, field(name_y), &mut st.name, true, Some("tag-name"), "");
    if st.opening {
        if name_box.has_focus() {
            st.opening = false;
        } else {
            name_box.request_focus();
        }
    }
    // 2. "Create from" and the card of that commit.
    let start_top = name_y + FIELD_HEIGHT + BODY_GAP;
    caption(ui, at(start_top), BODY_WIDTH, "Create from");
    let start_y = start_top + CAPTION_LINE + CAPTION_GAP;
    text_box_hinted(
        ui,
        field(start_y),
        &mut st.revision,
        true,
        Some("tag-revision"),
        "Commit hash, branch or tag",
    );
    let card_top = start_y + FIELD_HEIGHT + BODY_GAP;
    let (card_height, choose) = draw_card_choosing(ui, at(card_top), BODY_WIDTH, card, true);
    if choose {
        st.chooser = Some(Chooser::new());
    }
    // 3. The kind select and "Force" on one line: the select takes what the box leaves.
    let row_top = card_top + card_height + BODY_GAP;
    let force_width = choice_width(ui, "Force");
    let select_rect = Rect::from_min_size(
        at(row_top),
        Vec2::new(BODY_WIDTH - FIELD_GAP - force_width, FIELD_HEIGHT),
    );
    st.select_anchor = Some(select_rect);
    let select = select_box(ui, select_rect, st.kind.label(), true, "tag-kind");
    if select.clicked() {
        st.list_open = !st.list_open;
    }
    let force = choice_enabled(
        ui,
        Pos2::new(
            select_rect.max.x + FIELD_GAP,
            select_rect.min.y + (FIELD_HEIGHT - CHOICE_SIZE) / 2.0,
        ),
        "Force",
        st.force,
        "tag-force",
        true,
    );
    if force.clicked() {
        st.force = !st.force;
    }
    // 4. "Specific Key Id": only the specific key needs it.
    let key_top = row_top + FIELD_HEIGHT + BODY_GAP;
    caption(ui, at(key_top), BODY_WIDTH, "Specific Key Id");
    let key_y = key_top + CAPTION_LINE + CAPTION_GAP;
    text_box_hinted(
        ui,
        field(key_y),
        &mut st.key_id,
        st.kind.needs_key(),
        Some("tag-key-id"),
        "",
    );
    // 5. "Message": four rows, not for a lightweight tag.
    let message_top = key_y + FIELD_HEIGHT + BODY_GAP;
    caption(ui, at(message_top), BODY_WIDTH, "Message");
    let message_y = message_top + CAPTION_LINE + CAPTION_GAP;
    text_area(
        ui,
        Rect::from_min_size(at(message_y), Vec2::new(BODY_WIDTH, MESSAGE_HEIGHT)),
        &mut st.message,
        st.kind.needs_message(),
        Some("tag-message"),
    );
    // 6. "Push tag to '<remote>'": off while the repository has no remote.
    let push_top = message_y + MESSAGE_HEIGHT + BODY_GAP;
    let push = choice_enabled(
        ui,
        at(push_top + (CHOICE_ROW - CHOICE_SIZE) / 2.0),
        &push_label(remote),
        st.push,
        "tag-push",
        has_remotes,
    );
    if push.clicked() {
        st.push = !st.push;
    }
    // 7. git's words, 12 px under the last row.
    let error_top = push_top + CHOICE_ROW + BODY_GAP;
    let error_height = error_box(ui, at(error_top), BODY_WIDTH, st.error.as_deref());
    let total = push_top
        + CHOICE_ROW
        + if error_height > 0.0 {
            BODY_GAP + error_height
        } else {
            0.0
        };
    ui.allocate_space(Vec2::new(BODY_WIDTH, total));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(of: &[&str]) -> Vec<String> {
        of.iter().map(|s| (*s).to_owned()).collect()
    }

    /// The select lists the four kinds in the original's order, each with the word core reads.
    #[test]
    fn the_four_kinds_are_listed_with_the_words_core_reads() {
        let all: Vec<(&str, &str)> = TagKind::ALL.iter().map(|k| (k.label(), k.word())).collect();
        assert_eq!(
            all,
            [
                ("Lightweight tag", "lightweight"),
                ("Annotated tag", "annotate"),
                ("Sign with default GPG", "sign-default-key"),
                ("Sign with specific GPG", "sign-specific-key"),
            ]
        );
        assert!(!TagKind::Lightweight.needs_message());
        assert!(TagKind::Annotate.needs_message() && TagKind::SignDefault.needs_message());
        assert!(TagKind::SignSpecific.needs_key() && !TagKind::SignDefault.needs_key());
    }

    /// `useState("origin")` and the effect that takes the first remote when `origin` is not among them.
    #[test]
    fn the_push_box_names_origin_or_else_the_first_remote() {
        assert_eq!(
            default_remote(&[]),
            "origin",
            "no remote known: the original's start value"
        );
        assert_eq!(default_remote(&names(&["upstream", "origin"])), "origin");
        assert_eq!(default_remote(&names(&["upstream", "fork"])), "upstream");
        assert_eq!(push_label("origin"), "Push tag to 'origin'");
    }

    /// The original resolves the revision first ("Select 1 revision to create the tag on."); core refuses an empty message for a kind that
    /// carries one and a name that starts with a dash, and the window ignores a refused command, so the sheet says it itself.
    #[test]
    fn the_sheet_refuses_what_core_would_refuse() {
        let ok = Some("abc123");
        assert_eq!(refusal("v1", TagKind::Annotate, "Release", ok), None);
        assert_eq!(
            refusal("v1", TagKind::Annotate, "Release", None).as_deref(),
            Some("Select 1 revision to create the tag on.")
        );
        assert_eq!(
            refusal("v1", TagKind::Annotate, "  \n ", ok).as_deref(),
            Some("A tag with a message needs the message")
        );
        assert_eq!(
            refusal("v1", TagKind::SignDefault, "", ok).as_deref(),
            Some("A tag with a message needs the message")
        );
        assert_eq!(
            refusal("v1", TagKind::Lightweight, "", ok),
            None,
            "no message needed"
        );
        assert_eq!(
            refusal("-x", TagKind::Lightweight, "", ok).as_deref(),
            Some("\"-x\" is not a valid tag name.")
        );
        // The revision is asked about first, as in the original.
        assert_eq!(
            refusal("-x", TagKind::Annotate, "", None).as_deref(),
            Some("Select 1 revision to create the tag on.")
        );
    }

    /// `{ operation, force, signKeyId only for the specific key, message only when the kind has one and it is not blank }`.
    #[test]
    fn the_params_carry_what_the_kind_uses() {
        assert_eq!(
            create_params("  v1 ", "abc", TagKind::Annotate, true, "KEY", "Release 1"),
            json!({ "name": "v1", "objectId": "abc", "options": { "operation": "annotate", "force": true }, "message": "Release 1" })
        );
        assert_eq!(
            create_params(
                "v1",
                "abc",
                TagKind::Lightweight,
                false,
                "",
                "typed then switched"
            ),
            json!({ "name": "v1", "objectId": "abc", "options": { "operation": "lightweight", "force": false } })
        );
        assert_eq!(
            create_params("v1", "abc", TagKind::SignSpecific, false, "KEY", "m"),
            json!({ "name": "v1", "objectId": "abc", "options": { "operation": "sign-specific-key", "force": false, "signKeyId": "KEY" }, "message": "m" })
        );
        assert_eq!(
            create_params("v1", "abc", TagKind::SignDefault, false, "KEY", "  "),
            json!({ "name": "v1", "objectId": "abc", "options": { "operation": "sign-default-key", "force": false } }),
            "no key for the default one, no blank message"
        );
    }

    #[test]
    fn the_push_goes_to_the_remote_with_the_tag_name() {
        assert_eq!(
            push_params("origin", "v1"),
            json!({ "remote": "origin", "tag": "v1" })
        );
    }

    #[test]
    fn create_tag_waits_for_a_name_the_lookup_and_an_idle_sheet() {
        assert!(can_create("v1", false, false));
        assert!(!can_create("   ", false, false), "no name");
        assert!(!can_create("v1", true, false), "the revision is being resolved");
        assert!(!can_create("v1", false, true), "a command is running");
    }
}
