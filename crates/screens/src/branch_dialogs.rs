//! The branch dialogs (spec: `dialogs/branch-dialogs.tsx`, `dialogs/pickers.tsx` `CommitPicker` / `CommitSummary`, `branch-names.ts`,
//! `mac.css` `.commit-summary-card`, `styles.css` `.dialog-error`): the Create branch sheet is 560 px wide with the branch-green icon, a
//! "Branch name" box that has the keyboard, a "Create from" box holding `HEAD` (or the revision it was opened at) under a card with that
//! commit's subject and `branch · hash`, "Checkout after create" and Cancel / "Create Branch". The name is normalised the way git's
//! `check-ref-format` wants it (a space becomes `_`) before it is sent; git's refusal shows in the red box with the input kept.
//!
//! The card's "Choose…" button opens the commit chooser (`choose_commit_dialog.rs`, P7-03b).
//!
//! Not built: the hand-over to the conflict banner (P7), and the Checkout, Rename and Delete sheets of this file, which come with
//! their entry points.
//!
//! No reference picture exists for it (the 42 captured states have none), so its geometry comes from the CSS and is tested against
//! those numbers, not against a photograph.

use egui::{
    Align2, Context, CornerRadius, FontFamily, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2,
};
use gx_feature_revisions::{CommitSummary, RevisionsState};
use gx_git_model::{normalise_branch_name, GitBranchNameOptions};
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice, text_box_hinted, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{
    button_auto_width, native_button_at, NativeButton, Tone, DIALOG_LABEL_DY, TEXT_NUDGE_Y,
};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};

use crate::operation_dialog::{caption, error_box, Ended, Run, BODY_GAP, CAPTION_GAP, CAPTION_LINE};
use crate::Intent;

/// `<OperationDialog width={560}>`.
const WIDTH: f32 = 560.0;
/// The sheet's inner width: 560 less the two borders and the 20 px sides.
const BODY_WIDTH: f32 = WIDTH - 42.0;
/// `.commit-summary-card`: 8 px above and below, 10 px at the sides, a 1 px border, 10 px corners, 8 px between its parts; the subject is
/// 12.5 px and the meta line 11 px, both on the page's 1.35 line height.
const CARD_PAD: Vec2 = Vec2::new(10.0, 8.0);
const CARD_RADIUS: u8 = 10;
/// `.ui-button-sm`: 26 px high.
const CHOOSE_HEIGHT: f32 = 26.0;
const SUBJECT_FONT: f32 = 12.5;
const SUBJECT_LINE: f32 = 16.875;
const META_FONT: f32 = 11.0;
const META_LINE: f32 = 14.85;
/// The "Checkout after create" row: the 13 px label on the page's 1.35 line height.
const CHECK_ROW: f32 = 17.55;
/// The summary waits this long after the last keystroke before it asks (`window.setTimeout(.., 150)`).
const RESOLVE_AFTER: f64 = 0.15;
/// The id shows its first eight characters (`shortId`).
const SHORT_ID: usize = 8;

/// The branch name as it is sent: trimmed and normalised (`normalizeBranchName`).
pub fn normalised(name: &str) -> String {
    normalise_branch_name(
        Some(name.trim()),
        &GitBranchNameOptions {
            replacement_token: "_".to_owned(),
            allow_trailing_slash: false,
        },
    )
}

/// Why the name cannot be used, if it cannot (`getBranchNameError`): nothing is said about an empty name.
pub fn name_error(name: &str) -> Option<String> {
    // 1. Nothing is said before something is typed.
    if name.trim().is_empty() {
        return None;
    }
    // 2. The cleaned name must be one git accepts as it is (`isValidBranchName`): not empty, and cleaning it again changes nothing.
    //    A dash first is refused as well: git would read it as an option and core never starts git for it.
    let clean = normalised(name);
    if clean.is_empty() || clean.starts_with('-') || normalised(&clean) != clean {
        return Some(format!("\"{name}\" is not a valid branch name."));
    }
    None
}

/// Why the sheet cannot send the revision, if it cannot: nothing typed, or a dash first (the card's own sentences).
pub fn start_error(start: &str) -> Option<&'static str> {
    let start = start.trim();
    if start.is_empty() {
        return Some("No revision selected.");
    }
    // A revision that starts with a dash is an option to git: core refuses to start it, and the card already says it is not valid.
    start.starts_with('-').then_some("Not a valid revision.")
}

/// The command that creates the branch (`createBranch(normalizeBranchName(name), startPoint.trim(), checkout)`).
pub fn create_params(name: &str, start_point: &str, checkout: bool) -> serde_json::Value {
    serde_json::json!({ "name": normalised(name), "startPoint": start_point.trim(), "checkout": checkout })
}

/// What the card under the "Create from" box says (`getEmptySummaryText`, `renderCardMeta`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Card {
    /// No revision typed, one being looked up, or what was typed names no commit: the dashed card with its one line.
    Empty(&'static str),
    /// The commit: its subject, and `ref · ` (the first branch, else the first tag) before the short id.
    Commit {
        subject: String,
        reference: Option<String>,
        id: String,
    },
}

/// The card for what is typed, given the answer of the last lookup (`None` while it has not come).
pub fn card_for(expression: &str, answer: Option<(&str, Option<&str>, Option<&CommitSummary>)>) -> Card {
    // 1. Nothing typed.
    if expression.trim().is_empty() {
        return Card::Empty("No revision selected.");
    }
    // 2. No answer for exactly this text yet: the lookup is under way.
    let Some((asked, object_id, summary)) = answer.filter(|(asked, _, _)| *asked == expression) else {
        return Card::Empty("Resolving…");
    };
    let _ = asked;
    // 3. An answer without a commit, or a commit whose details could not be read, is no valid revision.
    let (Some(object_id), Some(summary)) = (object_id, summary) else {
        return Card::Empty("Not a valid revision.");
    };
    Card::Commit {
        subject: summary.subject.clone(),
        reference: summary.branches.first().or(summary.tags.first()).cloned(),
        id: object_id.chars().take(SHORT_ID).collect(),
    }
}

/// What a dialog of this file is asked to open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// The Create branch sheet, its "Create from" box holding `start` (`HEAD`, or the revision it was opened at).
    Create {
        start: String,
    },
    /// The Checkout branch sheet.
    Checkout(crate::checkout_dialog::Opening),
    /// The Rename branch sheet for this branch.
    Rename {
        branch: String,
    },
    /// The Delete branch sheet with these branches ticked.
    Delete {
        selected: Vec<String>,
    },
    /// The Delete remote branch sheet with these remote branches ticked.
    DeleteRemote {
        selected: Vec<String>,
    },
    /// The Stash dialog (`more` popover's "Stash…").
    Stash,
    /// The Create tag sheet, its "Create from" box holding `revision`.
    CreateTag {
        revision: String,
    },
    /// The Delete tag sheet with `tag` typed.
    DeleteTag {
        tag: String,
    },
    /// The Merge branches sheet with `branch` typed.
    Merge {
        branch: String,
    },
    /// The Cherry pick sheet with `revision` typed.
    CherryPick {
        revision: String,
    },
    /// The Revert commit sheet for `revision`.
    Revert {
        revision: String,
    },
    /// The Rebase panel with `onto` typed (empty: nothing typed).
    Rebase {
        onto: String,
    },
    /// The Reset current branch sheet for `revision` (a commit id or a branch name).
    ResetCurrent {
        revision: String,
    },
    /// The Reset another branch sheet with the branch to reset still to be chosen; it will point at `revision`.
    ResetAnother {
        revision: String,
    },
    /// The Reset changes sheet for these files (`None`: every change in the working tree).
    ResetChanges {
        paths: Option<Vec<String>>,
    },
    /// The Checkout revision sheet with `revision` typed (a commit id, or a tag's name).
    CheckoutRevision {
        revision: String,
    },
    /// The Go to commit sheet.
    GoToCommit,
    /// The Compare dialog, BASE `first` against `second`.
    Compare {
        first: String,
        second: String,
    },
    /// The Compare to branch sheet for `commit`; Compare opens the Compare dialog for it and the branch.
    CompareToBranch {
        commit: String,
    },
    /// The Grep dialog over the files of `revision`.
    Grep {
        revision: String,
    },
    /// The Archive revision dialog with `revision` typed (empty: `HEAD`).
    Archive {
        revision: String,
    },
    /// "Format patch", "Apply patch" and "View patch file".
    FormatPatch,
    ApplyPatch,
    ViewPatch,
    /// "Recover lost objects".
    Verify,
    /// "Cleanup repository".
    Cleanup,
    /// "Sparse working copy".
    Sparse,
    /// "Bisect".
    Bisect,
    /// "Reflog".
    Reflog,
    /// "Add files".
    AddFiles,
    /// The editor of one of git's own text files.
    EditRepoFile(crate::repo_tools_dialogs::RepoFile),
    /// "Add file(s) to .gitignore" for these files.
    Ignore {
        paths: Vec<String>,
    },
    /// The Submodules dialog ("Manage submodules…").
    Submodules,
    /// The Add submodule sheet ("Add Submodule…").
    AddSubmodule,
    /// The Worktrees dialog ("Manage worktrees…").
    Worktrees,
    /// The Create worktree sheet ("Add Worktree…").
    AddWorktree,
}

/// The Create branch sheet's fields and what is going on.
#[derive(Clone, Debug)]
struct CreateState {
    name: String,
    start: String,
    checkout: bool,
    /// The operation the sheet sent, while it runs.
    run: Run,
    /// Git's words, or the sheet's own sentence, in the red box.
    error: Option<String>,
    /// The first frames: the name box asks for the keyboard until it has it (`autoFocus`).
    opening: bool,
    lookup: Lookup,
    /// The "Choose…" panel, while it is open.
    chooser: Option<crate::choose_commit_dialog::Chooser>,
}

/// The lookup behind the card under a "Create from" box: the summary is asked 150 ms after the last keystroke and again whenever the
/// text changes.
#[derive(Clone, Debug, Default)]
pub struct Lookup {
    /// The text as of the last frame, the time it last changed, and the text the summary was last asked for.
    seen: String,
    typed_at: f64,
    asked: Option<String>,
    /// Which of core's resolve slots this box asks in (empty: the one a dialog with a single box uses).
    slot: String,
}

impl Lookup {
    /// A lookup for a box that starts with `text`.
    pub fn new(text: &str) -> Self {
        Self::in_slot(text, "")
    }

    /// A lookup for a box that starts with `text` and asks in its own resolve `slot`, for a dialog with several boxes.
    pub fn in_slot(text: &str, slot: &str) -> Self {
        Self {
            seen: text.to_owned(),
            typed_at: 0.0,
            asked: None,
            slot: slot.to_owned(),
        }
    }

    /// One frame: notes a change, asks once the text has rested, and keeps the frames coming until it has.
    pub fn step(&mut self, ctx: &Context, session: SessionId, text: &str, out: &mut Vec<Intent>) {
        let now = ctx.input(|i| i.time);
        if text != self.seen {
            self.seen = text.to_owned();
            self.typed_at = now;
        }
        let pending = self.asked.as_deref() != Some(text) && !text.trim().is_empty();
        if !pending {
            return;
        }
        if now - self.typed_at >= RESOLVE_AFTER {
            out.push(Intent::Run {
                id: "revisions.resolve".to_owned(),
                params: serde_json::json!({ "expression": text, "slot": self.slot }),
                repo: Some(session.0),
            });
            self.asked = Some(text.to_owned());
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
}

/// What the lookup of `text` has answered: the card, and the full id of the commit when there is one.
pub fn lookup_answer(view: &ReadView<'_>, session: SessionId, text: &str) -> (Card, Option<String>) {
    lookup_answer_in(view, session, "", text)
}

/// [`lookup_answer`] for a box that asks in its own resolve `slot`.
pub fn lookup_answer_in(
    view: &ReadView<'_>,
    session: SessionId,
    slot: &str,
    text: &str,
) -> (Card, Option<String>) {
    let answer = view
        .session::<RevisionsState>(session)
        .and_then(|s| s.resolved_in(slot));
    let card = card_for(
        text,
        answer.map(|a| (a.expression.as_str(), a.object_id.as_deref(), a.summary.as_ref())),
    );
    // The id counts only when the answer is for exactly this text and a commit came with it (the card says "Commit").
    let id = match (&card, answer) {
        (Card::Commit { .. }, Some(a)) => a.object_id.clone(),
        _ => None,
    };
    (card, id)
}

/// UI-only state of the branch dialogs: the one that is open, if any.
#[derive(Clone, Debug, Default)]
pub struct BranchDialogs {
    create: Option<CreateState>,
    checkout: Option<crate::checkout_dialog::CheckoutState>,
    rename: Option<crate::rename_dialog::RenameState>,
    delete: Option<crate::delete_branch_dialog::DeleteState>,
    delete_remote: Option<crate::delete_remote_dialog::DeleteRemoteState>,
    tag: Option<crate::tag_dialog::TagState>,
    delete_tag: Option<crate::delete_tag_dialog::DeleteTagState>,
    stash: Option<crate::stash_dialog::StashDialogState>,
    merge: Option<crate::merge_dialog::MergeState>,
    cherry_pick: Option<crate::cherry_pick_dialog::PickState>,
    revert: Option<crate::cherry_pick_dialog::RevertState>,
    rebase: Option<crate::rebase_dialog::RebaseState>,
    reset_current: Option<crate::reset_dialogs::ResetBranchState>,
    reset_another: Option<crate::reset_dialogs::ResetAnotherState>,
    reset_changes: Option<crate::reset_changes_dialog::ResetChangesState>,
    checkout_revision: Option<crate::checkout_revision_dialog::CheckoutRevisionState>,
    go_to: Option<crate::go_to_commit_dialog::GoToState>,
    compare: Option<crate::compare_dialog::CompareState>,
    compare_branch: Option<crate::compare_branch_dialog::CompareBranchState>,
    grep: Option<crate::grep_dialog::GrepState>,
    archive: Option<crate::archive_dialog::ArchiveState>,
    format_patch: Option<crate::patch_dialogs::FormatState>,
    apply_patch: Option<crate::patch_dialogs::ApplyState>,
    view_patch: Option<crate::patch_dialogs::ViewState>,
    verify: Option<crate::patch_dialogs::VerifyState>,
    cleanup: Option<crate::menu_dialogs::CleanupState>,
    sparse: Option<crate::menu_dialogs::SparseState>,
    bisect: bool,
    reflog: Option<crate::menu_dialogs::ReflogState>,
    add_files: Option<crate::repo_tools_dialogs::AddFilesState>,
    edit_file: Option<crate::repo_tools_dialogs::EditFileState>,
    ignore: Option<crate::repo_tools_dialogs::IgnoreState>,
    submodules: Option<crate::submodules_dialog::SubmodulesState>,
    add_submodule: Option<crate::submodules_dialog::AddState>,
    worktrees: Option<crate::worktrees_dialog::WorktreesState>,
    create_worktree: Option<crate::worktrees_dialog::CreateState>,
    /// The commit the Go to commit sheet resolved; the window hands it to the grid.
    pub go_to_target: Option<String>,
}

impl BranchDialogs {
    /// Opens the dialog `request` names; its fields start as the original's do.
    pub fn open(&mut self, request: Request) {
        match request {
            Request::Stash => {
                self.stash = Some(crate::stash_dialog::StashDialogState::new());
            }
            Request::Merge { branch } => {
                self.merge = Some(crate::merge_dialog::MergeState::new(branch));
            }
            Request::CherryPick { revision } => {
                self.cherry_pick = Some(crate::cherry_pick_dialog::PickState::new(revision));
            }
            Request::Revert { revision } => {
                self.revert = Some(crate::cherry_pick_dialog::RevertState::new(revision));
            }
            Request::Rebase { onto } => {
                self.rebase = Some(crate::rebase_dialog::RebaseState::new(onto));
            }
            Request::ResetCurrent { revision } => {
                self.reset_current = Some(crate::reset_dialogs::ResetBranchState::new(revision));
            }
            Request::ResetAnother { revision } => {
                self.reset_another = Some(crate::reset_dialogs::ResetAnotherState::new(revision));
            }
            Request::CheckoutRevision { revision } => {
                self.checkout_revision = Some(crate::checkout_revision_dialog::CheckoutRevisionState::new(
                    revision,
                ));
            }
            Request::GoToCommit => {
                self.go_to = Some(crate::go_to_commit_dialog::GoToState::new());
            }
            Request::Compare { first, second } => {
                self.compare = Some(crate::compare_dialog::CompareState::new(first, second));
            }
            Request::CompareToBranch { commit } => {
                self.compare_branch = Some(crate::compare_branch_dialog::CompareBranchState::new(commit));
            }
            Request::Grep { revision } => {
                self.grep = Some(crate::grep_dialog::GrepState::new(&revision));
            }
            Request::Archive { revision } => {
                self.archive = Some(crate::archive_dialog::ArchiveState::new(revision, None));
            }
            Request::FormatPatch => self.format_patch = Some(Default::default()),
            Request::ApplyPatch => self.apply_patch = Some(Default::default()),
            Request::ViewPatch => self.view_patch = Some(Default::default()),
            Request::Verify => self.verify = Some(Default::default()),
            Request::Cleanup => self.cleanup = Some(Default::default()),
            Request::Sparse => self.sparse = Some(Default::default()),
            Request::Bisect => self.bisect = true,
            Request::Reflog => self.reflog = Some(Default::default()),
            Request::AddFiles => self.add_files = Some(Default::default()),
            Request::EditRepoFile(file) => {
                self.edit_file = Some(crate::repo_tools_dialogs::EditFileState::new(file));
            }
            Request::Ignore { paths } => {
                self.ignore = Some(crate::repo_tools_dialogs::IgnoreState::new(&paths));
            }
            Request::Submodules => {
                self.submodules = Some(crate::submodules_dialog::SubmodulesState::new());
            }
            Request::AddSubmodule => {
                self.add_submodule = Some(crate::submodules_dialog::AddState::new());
            }
            Request::Worktrees => {
                self.worktrees = Some(crate::worktrees_dialog::WorktreesState::new());
            }
            Request::AddWorktree => {
                self.create_worktree = Some(crate::worktrees_dialog::CreateState::new());
            }
            Request::ResetChanges { paths } => {
                self.reset_changes = Some(crate::reset_changes_dialog::ResetChangesState::new(paths));
            }
            Request::CreateTag { revision } => {
                self.tag = Some(crate::tag_dialog::TagState::new(revision));
            }
            Request::DeleteTag { tag } => {
                self.delete_tag = Some(crate::delete_tag_dialog::DeleteTagState::new(tag));
            }
            Request::Rename { branch } => {
                self.rename = Some(crate::rename_dialog::RenameState::new(branch));
            }
            Request::Delete { selected } => {
                self.delete = Some(crate::delete_branch_dialog::DeleteState::new(selected));
            }
            Request::DeleteRemote { selected } => {
                self.delete_remote = Some(crate::delete_remote_dialog::DeleteRemoteState::new(selected));
            }
            Request::Checkout(opening) => {
                self.checkout = Some(crate::checkout_dialog::CheckoutState::new(opening));
            }
            Request::Create { start } => {
                let start_text = start.clone();
                self.create = Some(CreateState {
                    name: String::new(),
                    start,
                    checkout: true,
                    run: Run::default(),
                    error: None,
                    opening: true,
                    lookup: Lookup::new(&start_text),
                    chooser: None,
                });
            }
        }
    }

    /// Whether a dialog of this file is open.
    pub fn is_open(&self) -> bool {
        self.create.is_some()
            || self.checkout.is_some()
            || self.rename.is_some()
            || self.delete.is_some()
            || self.delete_remote.is_some()
            || self.tag.is_some()
            || self.delete_tag.is_some()
            || self.stash.is_some()
            || self.merge.is_some()
            || self.cherry_pick.is_some()
            || self.revert.is_some()
            || self.rebase.is_some()
            || self.reset_current.is_some()
            || self.reset_another.is_some()
            || self.reset_changes.is_some()
            || self.checkout_revision.is_some()
            || self.compare.is_some()
            || self.compare_branch.is_some()
            || self.grep.is_some()
            || self.archive.is_some()
            || self.format_patch.is_some()
            || self.apply_patch.is_some()
            || self.view_patch.is_some()
            || self.verify.is_some()
            || self.cleanup.is_some()
            || self.sparse.is_some()
            || self.bisect
            || self.reflog.is_some()
            || self.add_files.is_some()
            || self.edit_file.is_some()
            || self.ignore.is_some()
            || self.submodules.is_some()
            || self.add_submodule.is_some()
            || self.worktrees.is_some()
            || self.create_worktree.is_some()
    }

    /// The folder of the repository the dialogs act on, which the Archive dialog names its file after.
    pub fn set_repository(&mut self, path: Option<String>) {
        if let Some(archive) = self.archive.as_mut() {
            archive.set_repository(path);
        }
    }

    /// The app's answer to the question for a file to write (`None`: cancelled).
    pub fn deliver_save_file(&mut self, path: Option<String>) {
        if let Some(archive) = self.archive.as_mut() {
            archive.deliver(path);
        }
    }

    /// The app's answer to a "Browse" of the Create worktree sheet (`None`: cancelled).
    /// What a patch dialog's Browse picked.
    pub fn deliver_patch(&mut self, path: Option<String>) {
        let Some(path) = path else {
            return;
        };
        if let Some(dialog) = self.format_patch.as_mut() {
            dialog.output = path;
        } else if let Some(dialog) = self.apply_patch.as_mut() {
            dialog.set_path(path);
        } else if let Some(dialog) = self.view_patch.as_mut() {
            dialog.browsed(path);
        }
    }

    pub fn deliver_folder(&mut self, path: Option<String>) {
        if let Some(create) = self.create_worktree.as_mut() {
            create.deliver_folder(path);
        }
    }
}

/// Draws the open dialog (above the page) and sends what it was asked to do.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut BranchDialogs,
    confirm: &mut crate::confirm_dialog::ConfirmState,
    sheet: &mut crate::process_sheet::SheetState,
    out: &mut Vec<Intent>,
) {
    crate::checkout_dialog::show(ctx, view, session, &mut state.checkout, out);
    crate::merge_dialog::show(ctx, view, session, &mut state.merge, out);
    crate::rebase_dialog::show(ctx, view, session, &mut state.rebase, sheet, out);
    crate::reset_dialogs::show_current(ctx, view, session, &mut state.reset_current, out);
    crate::reset_dialogs::show_another(ctx, view, session, &mut state.reset_another, out);
    crate::reset_changes_dialog::show(ctx, view, session, &mut state.reset_changes, out);
    crate::checkout_revision_dialog::show(ctx, view, session, &mut state.checkout_revision, out);
    if let Some(id) = crate::go_to_commit_dialog::show(ctx, view, session, &mut state.go_to, out) {
        state.go_to_target = Some(id);
    }
    // The Compare to branch sheet hands its branch on: the sheet closes and the Compare dialog opens for the commit and that branch.
    if let Some((commit, branch)) =
        crate::compare_branch_dialog::show(ctx, view, session, &mut state.compare_branch)
    {
        state.compare = Some(crate::compare_dialog::CompareState::new(commit, branch));
    }
    crate::compare_dialog::show(ctx, view, session, &mut state.compare, out);
    crate::grep_dialog::show(ctx, view, session, &mut state.grep, out);
    crate::archive_dialog::show(ctx, view, session, &mut state.archive, sheet, out);
    crate::cherry_pick_dialog::show_pick(ctx, view, session, &mut state.cherry_pick, sheet, out);
    crate::cherry_pick_dialog::show_revert(ctx, view, session, &mut state.revert, sheet, out);
    crate::tag_dialog::show(ctx, view, session, &mut state.tag, sheet, out);
    crate::delete_tag_dialog::show(ctx, view, session, &mut state.delete_tag, sheet, out);
    crate::rename_dialog::show(ctx, view, session, &mut state.rename, out);
    crate::delete_branch_dialog::show(ctx, view, session, &mut state.delete, confirm, out);
    crate::delete_remote_dialog::show(ctx, view, session, &mut state.delete_remote, out);
    crate::stash_dialog::show(ctx, view, session, &mut state.stash, confirm, out);
    {
        use crate::patch_dialogs::{show_apply, show_format, show_verify, show_view};
        state
            .format_patch
            .take_if(|dialog| !show_format(ctx, view, session, dialog, sheet, out));
        state
            .apply_patch
            .take_if(|dialog| !show_apply(ctx, view, session, dialog, sheet, out));
        state
            .view_patch
            .take_if(|dialog| !show_view(ctx, view, session, dialog, out));
        state
            .verify
            .take_if(|dialog| !show_verify(ctx, view, session, dialog, confirm, out));
    }
    // The menu's dialogs; a row of the Reflog hands its commit to another dialog.
    {
        use crate::menu_dialogs::{show_bisect, show_cleanup, show_reflog, show_sparse, ReflogAsk};
        state
            .cleanup
            .take_if(|dialog| !show_cleanup(ctx, view, session, dialog, confirm, out));
        state
            .sparse
            .take_if(|dialog| !show_sparse(ctx, view, session, dialog, out));
        state.bisect = state.bisect && show_bisect(ctx, view, session, sheet, out);
        let mut asks = Vec::new();
        state
            .reflog
            .take_if(|dialog| !show_reflog(ctx, view, session, dialog, &mut asks, out));
        for ask in asks {
            state.open(match ask {
                ReflogAsk::CreateBranch(start) => Request::Create { start },
                ReflogAsk::ResetTo(revision) => Request::ResetCurrent { revision },
            });
        }
    }
    // The repository tools' dialogs say when they are done.
    {
        use crate::repo_tools_dialogs::{show_add_files, show_edit_file, show_ignore};
        state
            .add_files
            .take_if(|dialog| !show_add_files(ctx, view, session, dialog, out));
        state
            .edit_file
            .take_if(|dialog| !show_edit_file(ctx, view, session, dialog, out));
        state
            .ignore
            .take_if(|dialog| !show_ignore(ctx, view, session, dialog, out));
    }
    // The Submodules dialog; its "Add submodule" opens the sheet over it.
    let add_open = state.add_submodule.is_some();
    if crate::submodules_dialog::show(
        ctx,
        view,
        session,
        &mut state.submodules,
        sheet,
        confirm,
        add_open,
        out,
    ) {
        state.add_submodule = Some(crate::submodules_dialog::AddState::new());
    }
    crate::submodules_dialog::show_add(ctx, view, session, &mut state.add_submodule, out);
    // The Worktrees dialog; its "Create…" opens the sheet over it.
    let create_open = state.create_worktree.is_some();
    if crate::worktrees_dialog::show(
        ctx,
        view,
        session,
        &mut state.worktrees,
        confirm,
        create_open,
        out,
    ) {
        state.create_worktree = Some(crate::worktrees_dialog::CreateState::new());
    }
    crate::worktrees_dialog::show_create(ctx, view, session, &mut state.create_worktree, out);
    let Some(mut create) = state.create.take() else {
        return;
    };
    // 1. The operation it sent ended: success closes the sheet, git's refusal stays in the red box and the fields are kept.
    match create.run.settle(view, session) {
        Some(Ended::Succeeded) => return,
        Some(Ended::Failed(words)) => create.error = Some(words),
        None => {}
    }
    // 2. The commit chooser, when it is open, is drawn first so that it takes Escape and Enter before the sheet does; a pick fills the box.
    if let Some(id) = crate::choose_commit_dialog::show(ctx, view, session, &mut create.chooser, out) {
        create.start = id;
    }
    //    The summary of what "Create from" holds is asked 150 ms after the last keystroke, and again when it changes.
    create.lookup.step(ctx, session, &create.start, out);
    let (card, _) = lookup_answer(view, session, &create.start);
    // 3. The sheet.
    let busy = create.run.is_busy();
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Create Branch",
            test_id: "dialog-ok",
            primary: true,
            enabled: !create.name.trim().is_empty() && !busy,
        },
    ];
    let spec = SheetSpec {
        test_id: "create-branch-dialog",
        title: "Create branch",
        icon: "branch-create",
        tint: Tint::Branch,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: false,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw_create(ui, &mut create, &card));
    // 4. What was done: Cancel, Escape and the close control close it; Create Branch and Enter send it.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return;
    }
    let submit = pressed == Some("dialog-ok") || outcome.enter;
    if submit && !create.name.trim().is_empty() && !busy {
        send_create(view, session, &mut create, out);
    }
    state.create = Some(create);
}

/// Sends the command, or says in the red box why it cannot go (`submit`).
fn send_create(view: &ReadView<'_>, session: SessionId, create: &mut CreateState, out: &mut Vec<Intent>) {
    create.error = None;
    // 1. A name that cannot be made valid is refused here, with the original's sentence.
    if let Some(sentence) = name_error(&create.name) {
        create.error = Some(sentence);
        return;
    }
    // 2. Without a usable revision there is nothing to create the branch at (the card says so).
    if let Some(sentence) = start_error(&create.start) {
        create.error = Some(sentence.to_owned());
        return;
    }
    out.push(Intent::Run {
        id: "branches.createBranch".to_owned(),
        params: create_params(&create.name, &create.start, create.checkout),
        repo: Some(session.0),
    });
    create.run.start(view, session);
}

/// The fields, the card and the red box.
fn draw_create(ui: &mut Ui, create: &mut CreateState, card: &Card) {
    let origin = ui.cursor().min;
    let at = |y: f32| Pos2::new(origin.x, origin.y + y);
    let field = |y: f32| Rect::from_min_size(at(y), Vec2::new(BODY_WIDTH, FIELD_HEIGHT));
    // 1. "Branch name": the caption, 4 px, the box; it asks for the keyboard until it has it.
    caption(ui, at(0.0), BODY_WIDTH, "Branch name");
    let name_y = CAPTION_LINE + CAPTION_GAP;
    let name_box = text_box_hinted(ui, field(name_y), &mut create.name, true, Some("branch-name"), "");
    if create.opening {
        if name_box.has_focus() {
            create.opening = false;
        } else {
            name_box.request_focus();
        }
    }
    // 2. "Create from": the revision, 12 px under the first box.
    let start_top = name_y + FIELD_HEIGHT + BODY_GAP;
    caption(ui, at(start_top), BODY_WIDTH, "Create from");
    let start_y = start_top + CAPTION_LINE + CAPTION_GAP;
    text_box_hinted(
        ui,
        field(start_y),
        &mut create.start,
        true,
        Some("branch-start-point"),
        "Commit hash, branch or tag",
    );
    // 3. The card for that revision.
    let card_top = start_y + FIELD_HEIGHT + BODY_GAP;
    let (card_height, choose) = draw_card_choosing(ui, at(card_top), BODY_WIDTH, card, true);
    if choose {
        create.chooser = Some(crate::choose_commit_dialog::Chooser::new());
    }
    // 4. "Checkout after create".
    let check_top = card_top + card_height + BODY_GAP;
    if choice(
        ui,
        at(check_top),
        "Checkout after create",
        create.checkout,
        false,
        "branch-checkout",
    )
    .clicked()
    {
        create.checkout = !create.checkout;
    }
    // 5. git's words, 12 px under the last row (and the box's own 8 px margin).
    let error_top = check_top + CHECK_ROW + BODY_GAP;
    let error_height = error_box(ui, at(error_top), BODY_WIDTH, create.error.as_deref());
    let total = check_top
        + CHECK_ROW
        + if error_height > 0.0 {
            BODY_GAP + error_height
        } else {
            0.0
        };
    ui.allocate_space(Vec2::new(BODY_WIDTH, total));
}

/// The summary card (`.commit-summary-card`), as wide as its sheet's body; returns its height.
pub(crate) fn draw_card(ui: &mut Ui, top_left: Pos2, width: f32, card: &Card) -> f32 {
    draw_card_choosing(ui, top_left, width, card, false).0
}

/// The card with the mac skin's "Choose…" button at its right (`onChoose` given): returns the card's height and whether the button was
/// pressed. The button is a small one (26 px, 13 px text, 11 px at the sides), centred on the card, 8 px from the text.
pub(crate) fn draw_card_choosing(
    ui: &mut Ui,
    top_left: Pos2,
    width: f32,
    card: &Card,
    choose: bool,
) -> (f32, bool) {
    draw_card_as(ui, top_left, width, card, choose, &CardIds::DEFAULT)
}

/// The node ids of a card: a dialog with two cards (Compare) gives each its own.
pub(crate) struct CardIds {
    pub(crate) summary: &'static str,
    pub(crate) meta: &'static str,
    pub(crate) choose: &'static str,
}

impl CardIds {
    /// The ids of the card of a dialog that has one.
    pub(crate) const DEFAULT: CardIds = CardIds {
        summary: "commit-summary",
        meta: "commit-summary-meta",
        choose: "commit-summary-choose",
    };
}

/// [`draw_card_choosing`] with the node ids of `ids`.
pub(crate) fn draw_card_as(
    ui: &mut Ui,
    top_left: Pos2,
    width: f32,
    card: &Card,
    choose: bool,
    ids: &CardIds,
) -> (f32, bool) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let (height, text_dy) = card_metrics(card, choose);
    let rect = Rect::from_min_size(top_left, Vec2::new(width, height));
    ui.painter()
        .rect_filled(rect, CornerRadius::same(CARD_RADIUS), d.content);
    let text_left = rect.min.x + 1.0 + CARD_PAD.x;
    let mut text_width = width - 2.0 - 2.0 * CARD_PAD.x;
    // The button first: it takes its width off the text's.
    let mut pressed = false;
    if choose {
        let spec = NativeButton {
            label: Some("Choose\u{2026}"),
            tone: Tone::Default,
            height: CHOOSE_HEIGHT,
            font_size: 13.0,
            padding_x: 11.0,
            label_dy: DIALOG_LABEL_DY,
            test_id: Some(ids.choose),
            ..NativeButton::default()
        };
        let button_width = button_auto_width(ui, &spec);
        let button = Rect::from_min_size(
            Pos2::new(
                rect.max.x - 1.0 - CARD_PAD.x - button_width,
                rect.center().y - CHOOSE_HEIGHT / 2.0,
            ),
            Vec2::new(button_width, CHOOSE_HEIGHT),
        );
        pressed = native_button_at(ui, button, &spec).clicked();
        text_width -= button_width + 8.0;
    }
    let node = ui.interact(rect, ui.id().with(ids.summary), Sense::hover());
    tag(ui.ctx(), &node, Some(ids.summary));
    match card {
        Card::Empty(sentence) => {
            // Dashed, in the strong separator colour; the sentence in the secondary colour.
            let stroke = Stroke::new(1.0_f32, d.separator_strong);
            for (a, b) in [
                (rect.left_top(), rect.right_top()),
                (rect.right_top(), rect.right_bottom()),
                (rect.right_bottom(), rect.left_bottom()),
                (rect.left_bottom(), rect.left_top()),
            ] {
                ui.painter()
                    .extend(egui::Shape::dashed_line(&[a, b], stroke, 4.0, 3.0));
            }
            name(ui.ctx(), &node, sentence);
            paint_line(
                ui,
                Pos2::new(text_left, rect.min.y + 1.0 + CARD_PAD.y + text_dy),
                text_width,
                sentence,
                SUBJECT_FONT,
                SUBJECT_LINE,
                d.label_2,
            );
        }
        Card::Commit {
            subject,
            reference,
            id,
        } => {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(CARD_RADIUS),
                Stroke::new(1.0_f32, d.separator),
                StrokeKind::Inside,
            );
            name(ui.ctx(), &node, subject);
            let top = rect.min.y + 1.0 + CARD_PAD.y + text_dy;
            paint_line(
                ui,
                Pos2::new(text_left, top),
                text_width,
                subject,
                SUBJECT_FONT,
                SUBJECT_LINE,
                d.label,
            );
            // The meta line: `main · ` in the interface font, the id in the mono one.
            let meta_top = top + SUBJECT_LINE;
            let lead = reference.as_ref().map_or(String::new(), |r| format!("{r} · "));
            let meta_node = ui.interact(
                Rect::from_min_size(Pos2::new(text_left, meta_top), Vec2::new(text_width, META_LINE)),
                ui.id().with(ids.meta),
                Sense::hover(),
            );
            tag(ui.ctx(), &meta_node, Some(ids.meta));
            name(ui.ctx(), &meta_node, &format!("{lead}{id}"));
            let centre = meta_top + META_LINE / 2.0 + TEXT_NUDGE_Y;
            // A meta line longer than the room left of the button is cut at the text's edge (the original wraps it onto a second line).
            let meta_painter = ui.painter().with_clip_rect(Rect::from_min_size(
                Pos2::new(text_left, meta_top),
                Vec2::new(text_width, META_LINE),
            ));
            let lead_width = if lead.is_empty() {
                0.0
            } else {
                meta_painter
                    .text(
                        Pos2::new(text_left, centre),
                        Align2::LEFT_CENTER,
                        &lead,
                        FontId::new(META_FONT, weight_family(400)),
                        d.label_2,
                    )
                    .width()
            };
            meta_painter.text(
                Pos2::new(text_left + lead_width, centre),
                Align2::LEFT_CENTER,
                id,
                FontId::new(META_FONT, FontFamily::Monospace),
                d.label_2,
            );
        }
    }
    (height, pressed)
}

/// The card's height and how far its text sits below the top of the padding box. The card is a flex row with `align-items: center`: its
/// height is the taller of the text (the subject, and the meta line when there is a commit) and the "Choose…" button, plus the padding
/// and the border; the text is centred in what is left over (a one-line sentence beside the 26 px button).
pub(crate) fn card_metrics(card: &Card, choose: bool) -> (f32, f32) {
    let text = match card {
        Card::Empty(_) => SUBJECT_LINE,
        Card::Commit { .. } => SUBJECT_LINE + META_LINE,
    };
    let content = if choose { text.max(CHOOSE_HEIGHT) } else { text };
    (content + 2.0 * CARD_PAD.y + 2.0, (content - text) / 2.0)
}

/// One line of text cut with an ellipsis where it does not fit (`white-space: nowrap; text-overflow: ellipsis`).
fn paint_line(
    ui: &mut Ui,
    top_left: Pos2,
    width: f32,
    text: &str,
    font: f32,
    line: f32,
    colour: egui::Color32,
) {
    let mut job = egui::text::LayoutJob {
        wrap: egui::text::TextWrapping {
            max_width: width,
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        },
        ..egui::text::LayoutJob::default()
    };
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: FontId::new(font, weight_family(400)),
            color: colour,
            line_height: Some(line),
            ..egui::TextFormat::default()
        },
    );
    let galley = ui.painter().layout_job(job);
    ui.painter()
        .galley(Pos2::new(top_left.x, top_left.y + TEXT_NUDGE_Y), galley, colour);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `mac.css` `.commit-summary-card { display: flex; align-items: center; padding: 8px 10px; border: 1px }` with a 26 px
    /// `.ui-button-sm`: the card is the taller of its text and the button, plus 16 and 2; the one-line sentence of the empty card is centred
    /// beside the button (44 px high), the two-line commit card is taller than the button (49.725 px, text at the top).
    #[test]
    fn the_card_is_as_tall_as_its_text_or_the_choose_button_whichever_is_taller() {
        let empty = Card::Empty("Nothing");
        let commit = Card::Commit {
            subject: "Base".to_owned(),
            reference: None,
            id: "a1b2c3d4".to_owned(),
        };
        // Without the button nothing changed: 16.875 + 16 + 2, and 16.875 + 14.85 + 16 + 2.
        assert_eq!(card_metrics(&empty, false), (34.875, 0.0));
        assert_eq!(card_metrics(&commit, false), (49.725, 0.0));
        // With it: 26 + 16 + 2 = 44, the sentence centred in the 26 px; the commit card is taller than the button already.
        let (height, dy) = card_metrics(&empty, true);
        assert!((height - 44.0).abs() < 1e-4, "{height}");
        assert!((dy - (26.0 - 16.875) / 2.0).abs() < 1e-4, "{dy}");
        assert_eq!(card_metrics(&commit, true), (49.725, 0.0));
    }

    /// `normalizeBranchName`: a space becomes `_`, the ends are trimmed; a name git accepts is left as it is.
    #[test]
    fn a_name_is_trimmed_and_made_a_valid_ref() {
        assert_eq!(normalised("  feature/login page "), "feature/login_page");
        assert_eq!(normalised("feature/ok-1"), "feature/ok-1");
        assert_eq!(normalised("a..b"), "a_b");
    }

    /// `getBranchNameError`: nothing for an empty name (the button is disabled instead); the original's sentence when the name
    /// cannot be made valid.
    #[test]
    fn an_empty_name_has_no_error_and_an_impossible_one_has_the_sentence() {
        assert_eq!(name_error(""), None);
        assert_eq!(name_error("   "), None);
        assert_eq!(
            name_error("feature/login page"),
            None,
            "a space is fixed, not refused"
        );
        assert_eq!(
            name_error("///").as_deref(),
            Some("\"///\" is not a valid branch name.")
        );
        // A leading dash would be read by git as an option; core refuses it, so the sheet says so itself (git's own
        // `check-ref-format --branch` refuses it too) instead of waiting for an operation that never starts.
        assert_eq!(
            name_error("-x").as_deref(),
            Some("\"-x\" is not a valid branch name.")
        );
    }

    /// Core never starts git for a revision that begins with a dash (it would be read as an option); the sheet must not wait for it.
    #[test]
    fn a_start_point_git_would_read_as_an_option_is_refused_by_the_sheet() {
        assert_eq!(start_error("-D"), Some("Not a valid revision."));
        assert_eq!(start_error("  -D"), Some("Not a valid revision."));
        assert_eq!(start_error("HEAD~1"), None);
        assert_eq!(start_error(""), Some("No revision selected."));
    }

    #[test]
    fn the_command_carries_the_clean_name_the_trimmed_start_and_the_choice() {
        assert_eq!(
            create_params(" feature/login page ", "  HEAD~1 ", true),
            serde_json::json!({ "name": "feature/login_page", "startPoint": "HEAD~1", "checkout": true })
        );
        assert_eq!(
            create_params("x", "HEAD", false),
            serde_json::json!({ "name": "x", "startPoint": "HEAD", "checkout": false })
        );
    }

    fn summary(subject: &str, branches: &[&str], tags: &[&str]) -> CommitSummary {
        CommitSummary {
            parents: Vec::new(),
            subject: subject.to_owned(),
            branches: branches.iter().map(|s| (*s).to_owned()).collect(),
            tags: tags.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    /// `getEmptySummaryText`: nothing typed, a lookup under way, a lookup that found nothing.
    #[test]
    fn the_card_says_why_it_is_empty() {
        assert_eq!(card_for("", None), Card::Empty("No revision selected."));
        assert_eq!(card_for("  ", None), Card::Empty("No revision selected."));
        assert_eq!(card_for("HEAD", None), Card::Empty("Resolving…"));
        assert_eq!(
            card_for("HEAD", Some(("HEAD", Some("abc"), None))),
            Card::Empty("Not a valid revision."),
            "a commit whose details could not be read is no valid revision (the original's catch)"
        );
        assert_eq!(
            card_for("nope", Some(("nope", None, None))),
            Card::Empty("Not a valid revision.")
        );
        assert_eq!(
            card_for("HEAD~1", Some(("HEAD", Some("abc"), None))),
            Card::Empty("Resolving…"),
            "the answer is for an older expression"
        );
    }

    /// `renderCardMeta`: the first branch, else the first tag, then the first eight characters of the id.
    #[test]
    fn the_card_names_the_first_branch_else_the_first_tag() {
        let id = "0123456789abcdef0123456789abcdef01234567";
        let both = summary("Fix login", &["main", "origin/main"], &["v1"]);
        assert_eq!(
            card_for("HEAD", Some(("HEAD", Some(id), Some(&both)))),
            Card::Commit {
                subject: "Fix login".to_owned(),
                reference: Some("main".to_owned()),
                id: "01234567".to_owned()
            }
        );
        let tagged = summary("Fix login", &[], &["v1", "v2"]);
        assert_eq!(
            card_for("v1", Some(("v1", Some(id), Some(&tagged)))),
            Card::Commit {
                subject: "Fix login".to_owned(),
                reference: Some("v1".to_owned()),
                id: "01234567".to_owned()
            }
        );
        let bare = summary("Fix login", &[], &[]);
        assert_eq!(
            card_for("abc", Some(("abc", Some(id), Some(&bare)))),
            Card::Commit {
                subject: "Fix login".to_owned(),
                reference: None,
                id: "01234567".to_owned()
            }
        );
    }
}
