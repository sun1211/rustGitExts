//! The Go to commit sheet (spec: `dialogs/revision-dialogs.tsx` `GoToCommitDialog`, `browse/commands.tsx` `goToCommitDialog` and
//! `goToRevision`): a 560 px sheet "Go to commit" with a box for a revision expression, a "Help" group, and two lists, "Go to tag" and
//! "Go to branch", whose pick goes at once. Go resolves the expression; a commit selects it in the grid and closes the sheet, anything
//! else says `"<text>" is not a valid revision.` under the lists and the sheet stays.
//!
//! Resolving is core's `revisions.resolve`. Its answers are numbered, so the sheet takes only an answer that arrived after its own
//! request (a `HEAD` typed twice across a new commit must not be answered with the old commit).
//!
//! Entry: the grid menu's Navigate ▸ "Go to commit…" (the original also has the Commands menu and Control+G: no host here).
//! Not built: the spinner on the button while it resolves (the button is disabled).

use egui::{Align2, Context, FontId, Pos2, Rect, Ui, Vec2};
use gx_feature_refs::RefsState;
use gx_feature_revisions::{ResolveAnswer, RevisionsState};
use gx_git_model::models::refs::{GitRef, RefKind};
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{select_box, text_box, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::TEXT_NUDGE_Y;
use gx_ui_kit::widgets::popover_menu::{self, Entry, Lead, Row};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};
use serde_json::json;

use crate::operation_dialog::{
    caption, group_head, BODY_GAP, CAPTION_GAP, CAPTION_LINE, GROUP_HEAD, GROUP_MARGIN_BOTTOM,
};
use crate::reset_dialogs::wrapped_muted;
use crate::Intent;

/// `width={560}`; the body is the sheet less its padding.
const WIDTH: f32 = 560.0;
const BODY_WIDTH: f32 = WIDTH - 42.0;
/// The Help group's text.
const HELP: &str = "Enter a complete or partial commit hash, a tag or branch name, or any git revision expression such as HEAD~3.";
/// `.field-error`: 11 px text on a 14.85 px line, 3 px above it.
const ERROR_FONT: f32 = 11.0;
const ERROR_LINE: f32 = 14.85;
const ERROR_TOP: f32 = 3.0;

/// Go is on once something is typed (`expression.trim().length === 0` disables it) and no resolve is under way.
pub fn can_go(expression: &str, resolving: bool) -> bool {
    !expression.trim().is_empty() && !resolving
}

/// What the sheet says when the text names no commit.
pub fn not_a_revision(target: &str) -> String {
    format!("\"{target}\" is not a valid revision.")
}

/// The two lists' options (`useRefLists`): the tags (peeled entries left out), and the local branches then the remote ones
/// (`origin/HEAD` is a pointer, not something to go to), each sorted by name.
pub fn ref_lists(refs: &[GitRef]) -> (Vec<String>, Vec<String>) {
    let sorted = |kind: RefKind, keep: &dyn Fn(&GitRef) -> bool| -> Vec<String> {
        let mut names: Vec<String> = refs
            .iter()
            .filter(|r| r.kind == kind && keep(r))
            .map(|r| r.name.clone())
            .collect();
        // `localeCompare`: letters regardless of case first, the exact text only as a tie-break.
        names.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then(a.cmp(b)));
        names
    };
    let tags = sorted(RefKind::Tag, &|r| !r.is_dereference);
    let mut branches = sorted(RefKind::Head, &|_| true);
    branches.extend(sorted(RefKind::Remote, &|r| !r.name.ends_with("/HEAD")));
    (tags, branches)
}

/// What was asked of core: the text, and the number of the answer that was there before (a newer one is the reply).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub target: String,
    pub before: u64,
}

/// What the answer in the slice says about a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// No reply yet.
    Wait,
    /// The commit the text names.
    Go(String),
    /// The text names no commit.
    Invalid,
}

/// The reply to `asked` in `answer`: only an answer that is newer than the one that was there at the request and is for the same text.
pub fn verdict(asked: &Asked, answer: Option<&ResolveAnswer>) -> Verdict {
    let Some(answer) = answer else {
        return Verdict::Wait;
    };
    // 1. An older answer, or one for another text (another sheet asked), is not the reply.
    if answer.seq <= asked.before || answer.expression != asked.target {
        return Verdict::Wait;
    }
    // 2. A commit goes; nothing is "not a valid revision".
    match &answer.object_id {
        Some(id) => Verdict::Go(id.clone()),
        None => Verdict::Invalid,
    }
}

/// Which of the two lists is showing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Listing {
    Tags,
    Branches,
}

/// The sheet's fields.
#[derive(Clone, Debug)]
pub struct GoToState {
    expression: String,
    error: Option<String>,
    asked: Option<Asked>,
    /// The box asks for the keyboard until it has it (`autoFocus`).
    opening: bool,
    listing: Option<Listing>,
    /// Where each select was drawn last frame (the lists open under them).
    anchors: [Option<Rect>; 2],
}

impl GoToState {
    /// The fields as the original starts them: nothing typed.
    pub fn new() -> Self {
        Self {
            expression: String::new(),
            error: None,
            asked: None,
            opening: true,
            listing: None,
            anchors: [None, None],
        }
    }

    /// Asks core to resolve `target`, unless a request is still under way (`isResolving`).
    fn go(&mut self, view: &ReadView<'_>, session: SessionId, target: &str, out: &mut Vec<Intent>) {
        if self.asked.is_some() {
            return;
        }
        self.error = None;
        let before = view
            .session::<RevisionsState>(session)
            .and_then(RevisionsState::resolved)
            .map_or(0, |a| a.seq);
        out.push(Intent::Run {
            id: "revisions.resolve".to_owned(),
            params: json!({ "expression": target }),
            repo: Some(session.0),
        });
        self.asked = Some(Asked {
            target: target.to_owned(),
            before,
        });
    }
}

impl Default for GoToState {
    fn default() -> Self {
        Self::new()
    }
}

/// Draws the sheet (if open). Returns the commit to go to, which also closes the sheet.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<GoToState>,
    out: &mut Vec<Intent>,
) -> Option<String> {
    let mut st = slot.take()?;
    // 1. The reply to the request that is under way.
    if let Some(asked) = st.asked.clone() {
        let answer = view
            .session::<RevisionsState>(session)
            .and_then(RevisionsState::resolved);
        match verdict(&asked, answer) {
            Verdict::Wait => {}
            Verdict::Go(id) => return Some(id),
            Verdict::Invalid => {
                st.error = Some(not_a_revision(&asked.target));
                st.asked = None;
            }
        }
    }
    // 2. The two lists of options, from the repository's refs.
    let refs: &[GitRef] = view.session::<RefsState>(session).map_or(&[], |s| s.refs());
    let (tags, branches) = ref_lists(refs);
    // 3. A list is drawn first so that it takes Escape before the sheet does; a pick goes at once.
    if let Some(target) = show_list(ctx, &mut st, &tags, &branches) {
        st.go(view, session, &target, out);
    }
    let resolving = st.asked.is_some();
    let can = can_go(&st.expression, resolving);
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Go",
            test_id: "dialog-ok",
            primary: true,
            enabled: can,
        },
    ];
    let spec = SheetSpec {
        test_id: "go-to-commit-dialog",
        title: "Go to commit",
        icon: "locate",
        tint: Tint::Accent,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: false,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw(ui, &mut st, &tags, &branches));
    // 4. Cancel, Escape and the close control close it; Go and Enter resolve what is typed.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return None;
    }
    if (pressed == Some("dialog-ok") || outcome.enter) && can {
        let target = st.expression.clone();
        st.go(view, session, &target, out);
    }
    *slot = Some(st);
    None
}

/// The open list of one select: an empty first option, then the names. Returns the name that was picked.
fn show_list(ctx: &Context, st: &mut GoToState, tags: &[String], branches: &[String]) -> Option<String> {
    let which = st.listing?;
    let (slot, names, id) = match which {
        Listing::Tags => (0, tags, "go-to-tag-list"),
        Listing::Branches => (1, branches, "go-to-branch-list"),
    };
    let anchor = st.anchors[slot]?;
    let row = |label: &str, value: &str| {
        Entry::Row(Row {
            id: value.to_owned(),
            test_id: format!("{id}-option"),
            label: label.to_owned(),
            lead: Lead::Check(false),
            shortcut: None,
            enabled: true,
            tooltip: None,
        })
    };
    let mut rows = vec![row("", "")];
    rows.extend(names.iter().map(|n| row(n, n)));
    let width = anchor.width().max(crate::commit_dialog::menu_width(ctx, &rows));
    let outcome =
        popover_menu::show_ordered(ctx, id, anchor, width, &rows, &mut [], false, egui::Order::Debug);
    if let Some(chosen) = outcome.chosen {
        st.listing = None;
        // The empty option is `go("")`'s no-op: nothing is typed to resolve.
        return if chosen.is_empty() { None } else { Some(chosen) };
    }
    if outcome.close {
        st.listing = None;
    }
    None
}

/// The sheet's body.
fn draw(ui: &mut Ui, st: &mut GoToState, _tags: &[String], _branches: &[String]) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let origin = ui.cursor().min;
    let at = |y: f32| Pos2::new(origin.x, origin.y + y);
    let field_top = CAPTION_LINE + CAPTION_GAP;
    // 1. "Commit expression" and its box, which has the keyboard when the sheet opens.
    caption(ui, at(0.0), BODY_WIDTH, "Commit expression");
    let box_rect = Rect::from_min_size(at(field_top), Vec2::new(BODY_WIDTH, FIELD_HEIGHT));
    let edit = text_box(ui, box_rect, &mut st.expression, true, Some("go-to-expression"));
    if st.opening {
        if edit.has_focus() {
            st.opening = false;
        } else {
            edit.request_focus();
        }
    }
    let mut y = field_top + FIELD_HEIGHT + BODY_GAP;
    // 2. The Help group.
    group_head(ui, at(y), BODY_WIDTH, "Help", "go-to-help");
    // The sentence starts 2 px into the head's space and ends 2 px before the group's (picture `mac-light-history-gocommit`).
    let sentence = wrapped_muted(ui, at(y + GROUP_HEAD - 2.0), BODY_WIDTH, HELP);
    y += GROUP_HEAD + sentence + GROUP_MARGIN_BOTTOM + BODY_GAP - 4.0;
    // 3. The two selects; they show nothing (`value=""`), a pick goes at once.
    for (slot, label, id, which) in [
        (0, "Go to tag", "go-to-tag", Listing::Tags),
        (1, "Go to branch", "go-to-branch", Listing::Branches),
    ] {
        caption(ui, at(y), BODY_WIDTH, label);
        let rect = Rect::from_min_size(at(y + field_top), Vec2::new(BODY_WIDTH, FIELD_HEIGHT));
        st.anchors[slot] = Some(rect);
        if select_box(ui, rect, "", true, id).clicked() {
            st.listing = if st.listing == Some(which) {
                None
            } else {
                Some(which)
            };
        }
        y += field_top + FIELD_HEIGHT + BODY_GAP;
    }
    // 4. The refusal (`.field-error`): the danger ink under the lists.
    if let Some(words) = st.error.as_deref() {
        let line = Rect::from_min_size(at(y - BODY_GAP + ERROR_TOP), Vec2::new(BODY_WIDTH, ERROR_LINE));
        ui.painter().text(
            Pos2::new(line.min.x, line.center().y + TEXT_NUDGE_Y),
            Align2::LEFT_CENTER,
            words,
            FontId::new(ERROR_FONT, weight_family(400)),
            d.danger,
        );
        let node = ui.interact(line, ui.id().with("go-to-error"), egui::Sense::hover());
        tag(ui.ctx(), &node, Some("go-to-error"));
        name(ui.ctx(), &node, words);
        y += ERROR_LINE;
    }
    // The refusal's place is there without one too: its margin and the gap before it.
    ui.allocate_space(Vec2::new(BODY_WIDTH, y + ERROR_TOP));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(expression: &str, id: Option<&str>, seq: u64) -> ResolveAnswer {
        ResolveAnswer {
            expression: expression.to_owned(),
            object_id: id.map(str::to_owned),
            summary: None,
            seq,
        }
    }

    fn asked(target: &str, before: u64) -> Asked {
        Asked {
            target: target.to_owned(),
            before,
        }
    }

    /// Spec `okDisabled={expression.trim().length === 0}` and `isResolving`: Go needs text, and waits while a resolve is under way.
    #[test]
    fn go_needs_something_typed_and_no_resolve_under_way() {
        assert!(!can_go("", false));
        assert!(!can_go("   ", false));
        assert!(can_go("HEAD~1", false));
        assert!(!can_go("HEAD~1", true));
    }

    /// Spec `setError(`"${target}" is not a valid revision.`)`.
    #[test]
    fn the_refusal_names_the_text_in_straight_quotes() {
        assert_eq!(not_a_revision("nope"), "\"nope\" is not a valid revision.");
    }

    fn named(name: &str, kind: RefKind, dereference: bool) -> GitRef {
        GitRef {
            object_id: gx_git_model::primitives::parse_object_id(&"a".repeat(40)).unwrap(),
            complete_name: name.to_owned(),
            name: name.to_owned(),
            kind,
            remote: String::new(),
            is_dereference: dereference,
        }
    }

    /// Spec `useRefLists` + the dialog's options: tags (peeled entries out), then branches: local first, remote after
    /// (`origin/HEAD` out), each sorted by name.
    #[test]
    fn the_lists_hold_tags_and_branches_local_before_remote_without_pointers() {
        let refs = [
            named("v2", RefKind::Tag, false),
            named("v2", RefKind::Tag, true),
            named("v1", RefKind::Tag, false),
            named("main", RefKind::Head, false),
            named("Zed", RefKind::Head, false),
            named("feature", RefKind::Head, false),
            named("origin/main", RefKind::Remote, false),
            named("origin/HEAD", RefKind::Remote, false),
        ];
        let (tags, branches) = ref_lists(&refs);
        assert_eq!(tags, ["v1", "v2"]);
        assert_eq!(branches, ["feature", "main", "Zed", "origin/main"]);
    }

    /// A reply is an answer that is newer than the one there at the request and for the same text; an answer of an earlier request for
    /// the very same text (`HEAD` before a new commit) is not it.
    #[test]
    fn only_a_newer_answer_for_the_same_text_is_the_reply() {
        let request = asked("HEAD", 3);
        assert_eq!(verdict(&request, None), Verdict::Wait);
        assert_eq!(
            verdict(&request, Some(&answer("HEAD", Some("old"), 3))),
            Verdict::Wait,
            "the answer that was already there"
        );
        assert_eq!(
            verdict(&request, Some(&answer("main", Some("other"), 4))),
            Verdict::Wait,
            "another text"
        );
        assert_eq!(
            verdict(&request, Some(&answer("HEAD", Some("new"), 4))),
            Verdict::Go("new".to_owned())
        );
        assert_eq!(
            verdict(&request, Some(&answer("HEAD", None, 4))),
            Verdict::Invalid
        );
    }
}
