//! The Commit dialog (reference states 020 and 029; spec: `commit-dialog.tsx`, `file-status-list.tsx`, `file-viewer.tsx`, `styles.css`
//! `.commit-*`, `mac.css` `.commit-*` / `.file-status-*` / `.ui-tree-row`; numbers from `020-toolbar-toolbar-commit.layout.json`).
//!
//! A panel of the kit (1080 x 720, a 15 px status strip as its footer) with two file lists on the left, the file viewer and the
//! message area on the right. The lists are the status snapshot of the open repository; Stage and Unstage and the Commit button run
//! core commands.

use std::collections::BTreeSet;

use egui::{Color32, Context, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, Vec2};
use gx_feature_commit::CommitState;
use gx_feature_files::{FilesState, Output, Request};
use gx_feature_hotkeys::HotkeyState;
use gx_feature_operations::{Finished, OperationsState, Outcome};
use gx_feature_settings::{ConfigView, SettingsState};
use gx_feature_status::StatusState;
use gx_feature_ui_prefs::UiPrefsState;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::{designed_width, weight_family};
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag, tag_in};
use gx_ui_kit::widgets::form::choice;
use gx_ui_kit::widgets::native::{
    button_auto_width, native_button_at, paint_icon_at, NativeButton, Tone, DIALOG_LABEL_DY, TEXT_NUDGE_Y,
};
use gx_ui_kit::widgets::panel::{show_panel_with_footer, PanelSpec};
use gx_ui_kit::widgets::popover_menu;

use crate::commit_context::{self, reset_question, ContextPick, RESET_MESSAGE};
use crate::commit_keys::{self, CommitKey};
use crate::commit_messages::{
    self, history_from_pref, history_rows, pick_of, remember, template_rows, templates_from_pref, Pick,
    Template,
};
use crate::commit_model::{
    amend_problem, caret_position, commit_problem, counter, heading, offers_conflict_button, patch_summary,
    rows, split, summary, wrap_row, Item, Place, Row,
};
use crate::commit_options::{self, choice_of, Choice, CommitOptions};
use crate::commit_patch;
use crate::confirm_dialog::{self, Answer, Asking, ConfirmState, Confirmation};
use crate::diff_model::FileStatus;
use crate::diff_tab::{
    list_head, patch_view, pill_letter, put, viewer_toolbar, DiffState, HINT_SIZE, TOOLBAR_HEIGHT,
};
use crate::file_grouping::{dense_key, menu_rows, mode_key, pref_of, Grouping};
use crate::operation_dialog::{failure_text_or, newest_operation, operation_number};
use crate::patch_apply::{self, Picked};
use crate::process_sheet::{self, SheetState};
use crate::prompt_dialog::{Prompt, PromptState};
use crate::push_dialog::{PushForm, PushInputs};
use crate::splits::{splitter, Bar, Resize, Split, Splits};
use crate::templates_dialog::TemplatesState;
use crate::Intent;
use gx_diff_model::{parse_unified_diff, ParsedDiff};

/// The panel's size.
const WIDTH: f32 = 1080.0;
const HEIGHT: f32 = 720.0;
/// The footer's strip.
const STRIP_HEIGHT: f32 = 15.0;
/// From the top of the unstaged pane to the top of the staged list: its height, the two rules and the staging strip (the strip's
/// 8 px, 32 px buttons, ...; 300 at the default 260).
const STAGED_GAP: f32 = 40.0;
/// The staging strip between the lists: two rows of rule, then a 6 px padding and the 32 px buttons; the staged list starts under it.
const STAGING_TOP: f32 = 8.0;
/// A list's rows, heading and summary.
const ROW: f32 = 24.0;
const HEADING_HEIGHT: f32 = 22.0;
const SUMMARY_HEIGHT: f32 = 36.0;
/// The tree ends one pixel above the space it is given (its dump rectangles are 131 and 247 high in 132 and 248).
const TREE_TRIM: f32 = 1.0;
/// A row's text.
const ROW_FONT: f32 = 12.5;
const ROW_RADIUS: u8 = 5;
const ROW_PAD_X: f32 = 8.0;
const ROW_INDENT: f32 = 16.0;
const ROW_LEAD: f32 = 4.0;
const TWISTY: f32 = 12.0;
const ROW_GAP: f32 = 6.0;
const ROW_ICON: f32 = 14.0;
const TWISTY_ICON: f32 = 10.0;
/// The right column: the viewer, the rows of its bottom border and of the splitter, then the message area, which is
/// `commit.messageHeight` high (210 at the start) and starts with its own top border: 428 + 2 + 210 is the body's 640.
const RULES: f32 = 2.0;
/// The message area's own top border, the first of its rows.
const AREA_BORDER: f32 = 1.0;
/// The message box's height at the starting message area; it takes what the area gains or loses (`.commit-message-box { flex: 1;
/// min-height: 60px }`).
const MESSAGE_HEIGHT: f32 = 67.0;
const MESSAGE_BOX_MIN: f32 = 60.0;
/// The viewer's empty hint: 13 px (the Diff tab's is 12; picture 020's sentence is 188 px wide, 6.8 % wider than at 12).
const VIEWER_HINT_SIZE: f32 = 13.0;
/// The headings' CSS letter spacing.
const HEADING_SPACING: f32 = 0.4;
/// The viewer toolbar's top padding in the dialog (the Diff tab's is 8: the dialog's viewer starts one pixel under its rule, picture 020).
const DIALOG_TOOLBAR_PAD: f32 = 7.0;
/// The Amend checkbox's box.
const AMEND_BOX: f32 = 15.0;
/// The gap inside a toolstrip button (icon, label, chevron).
const TOOLSTRIP_GAP: f32 = 6.0;
/// The room a toolstrip dropdown's caret takes.
const TOOLSTRIP_CARET: f32 = 11.0;
/// The status strip's text.
const STRIP_FONT: f32 = 11.0;
const STRIP_GAP: f32 = 16.0;

/// One list's UI state.
#[derive(Clone, Debug, Default)]
struct ListState {
    /// What the filter field holds.
    filter: String,
    /// The folders folded away, by id.
    collapsed: BTreeSet<String>,
    /// The selected rows, by key.
    selected: BTreeSet<String>,
    /// How the list is grouped (remembered between runs, read from the preferences every frame).
    grouping: Grouping,
}

/// The file whose diff the viewer shows.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Viewed {
    name: String,
    staged: bool,
    untracked: bool,
}

/// A commit that was asked for and has not ended yet. The box keeps its text until git says the commit worked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PendingCommit {
    /// The number of the newest operation that existed when it was asked for (`op-<n>`): the commit is a later one.
    after: u64,
    /// Push the current branch once the commit succeeded (Commit & push).
    push: bool,
    /// An amend waits for the answer to "Amend the last commit?" before git is asked for anything.
    confirming: bool,
}

/// UI-only state of the Commit dialog.
#[derive(Clone, Debug, Default)]
pub struct CommitDialogState {
    pub open: bool,
    /// "Solve merge conflicts" was pressed; the window takes it and opens the resolver over this dialog.
    pub solve_asked: bool,
    /// The unstaged list (0) and the staged one (1).
    lists: [ListState; 2],
    /// The commit message.
    pub message: String,
    /// What the last Stage, Unstage or Commit said went wrong, for the strip.
    pub error: Option<String>,
    /// The file in the viewer and the viewer's own options (context lines, unified or split).
    viewed: Option<Viewed>,
    viewer: DiffState,
    /// The first list's filter takes the keyboard when the dialog opens.
    focus_filter: bool,
    /// The message caret as `(line, column)`.
    cursor: (usize, usize),
    /// Which file diff was asked for last, so each is asked for once.
    diff_asked: Option<String>,
    /// The commit in flight, if any: a second press while it runs is ignored.
    pending: Option<PendingCommit>,
    /// Amend commit is ticked: Commit rewrites the last commit.
    amend: bool,
    /// The last commit's message was asked for and has not arrived (ticked and waiting).
    head_asked: bool,
    /// `commit.template` was asked for when the dialog opened and its answer has not arrived (`useEffect(..., [])`: once per opening).
    template_asked: bool,
    /// The number of the newest template answer the core held when the dialog opened: only a newer one is the answer to this opening's ask.
    template_after: u64,
    /// "Reset author" is ticked (it counts only while Amend is).
    reset_author: bool,
    /// The soft reset in flight, if any.
    reset: Option<PendingReset>,
    /// What the Options menu holds, read from the remembered preferences at the start of every frame.
    options: CommitOptions,
    /// The menu that is open (one of the three of the message area's row) and the button rectangle it hangs under.
    menu: Option<(Menu, Rect)>,
    /// The earlier messages and the templates, read from the remembered preferences at the start of every frame.
    history: Vec<String>,
    templates: Vec<Template>,
    /// The message that the commit in flight was asked with: it is what the history remembers when git says it worked.
    sent: String,
    /// The Amend shortcut was pressed with an empty box: the last commit's message was asked for and its answer starts the amend.
    forcing: bool,
    /// The sizes of the three splits as remembered (read from the preferences every frame).
    splits: Splits,
    /// A splitter being dragged, or just let go of and not yet remembered: its size shows meanwhile.
    resize: Option<Resize>,
    /// The patch the viewer shows, parsed (kept while the text is the same), and the lines of it that are ticked. A different text
    /// starts with nothing ticked (`useEffect(() => setSelected(new Set()), [props.diffText])`).
    parsed: Option<(String, ParsedDiff)>,
    picked: Picked,
    /// Lines or a hunk were sent (`commit.lines`): the newest operation that existed then. Its own is a later one; the diff is read
    /// again when it ends (`applyLines`: `isApplying`, then `loadDiff()`).
    applying: Option<u64>,
}

/// The three menus of the message area's row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    /// "Commit message": the earlier messages.
    Message,
    /// "Commit templates".
    Templates,
    /// "Options".
    Options,
    /// A list's "Group files" button (0 the unstaged list, 1 the staged one).
    Group(usize),
    /// A right click on a file row of a list.
    Context(usize),
}

/// A soft reset the dialog asked for: it is asked about, then runs, and the dialog follows its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PendingReset {
    /// The newest operation that existed when it was asked for: its own is a later one.
    after: u64,
    /// The question "Undo the last commit?" is still open.
    confirming: bool,
}

/// What a frame of the dialog asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    /// Move these paths into the index.
    Stage(Vec<String>),
    /// Move these paths out of the index.
    Unstage(Vec<String>),
    /// Create the commit.
    Commit,
    /// Create the commit and, once it succeeded, push the current branch.
    CommitAndPush,
    /// A right click on a row: the list's context menu opens at the pointer (again at a new place, never closing).
    OpenContext(usize, Rect),
    /// "Reset changes…": throw the working-tree changes of these files away, after asking.
    ResetFiles(Vec<String>),
    /// "Add to .gitignore".
    IgnoreFiles(Vec<String>),
    /// "Assume unchanged".
    AssumeFiles(Vec<String>),
    /// The Amend shortcut: commit as an amend whether Amend is ticked or not (`commitNow(false, true)`).
    ForceAmend,
    /// The Amend shortcut's amend, with the last commit's message that was fetched for an empty box.
    ForceAmendWith(String),
    /// Stash what is staged and nothing else (`git stash push -S`).
    StashStaged,
    /// Throw away every uncommitted change (`git reset --hard`), after asking.
    ResetAll,
    /// Tick or untick Amend commit.
    ToggleAmend,
    /// Tick or untick Reset author.
    ToggleResetAuthor,
    /// Undo the last commit and keep its changes staged (`git reset --soft HEAD~1`), after asking.
    ResetSoft,
    /// Open (or close) a menu under the button with this rectangle.
    OpenMenu(Menu, Rect),
    /// A row of the open menu was chosen (the row's id).
    ChooseRow(String),
}

/// Opens the dialog: everything starts empty, the first filter has the keyboard, and the merged config is asked for (the strip shows
/// the author from it) and so is the commit template (`readCommitTemplate`, the box starts from it).
pub fn open(
    state: &mut CommitDialogState,
    repo_path: Option<&str>,
    view: &ReadView<'_>,
    session: SessionId,
    out: &mut Vec<Intent>,
) {
    // The core still holds the answer of an earlier opening until it runs this ask; that one must not start this opening's box.
    let held = view
        .session::<CommitState>(session)
        .and_then(|c| c.template_answer())
        .map_or(0, |(seq, _)| seq);
    open_after(state, repo_path, held, session, out);
}

/// [`open`], given the number of the newest template answer the core holds.
fn open_after(
    state: &mut CommitDialogState,
    repo_path: Option<&str>,
    held: u64,
    session: SessionId,
    out: &mut Vec<Intent>,
) {
    *state = CommitDialogState {
        open: true,
        focus_filter: true,
        cursor: (1, 1),
        template_asked: true,
        template_after: held,
        ..CommitDialogState::default()
    };
    out.push(Intent::Run {
        id: "commit.readTemplate".to_owned(),
        params: serde_json::Value::Null,
        repo: Some(session.0),
    });
    let mut params = serde_json::json!({ "scope": "effective" });
    if let Some(path) = repo_path {
        params["repoPath"] = serde_json::json!(path);
    }
    out.push(Intent::run("settings.loadConfig", params));
}

/// The author the strip shows: the identity git would commit with (`readIdentity`, the last value of a key wins).
pub fn author_text(config: &ConfigView) -> String {
    // 1. Only the merged view says who git would commit as.
    let arrived = config.scope.as_deref() == Some("effective");
    let value = |key: &str| -> String {
        if !arrived {
            return String::new();
        }
        config
            .entries
            .iter()
            .rev()
            .find(|e| e.key == key)
            .map(|e| e.value.clone())
            .unwrap_or_default()
    };
    format!("{} <{}>", value("user.name"), value("user.email"))
}

/// What the strip in the footer shows.
struct StripInfo {
    error: String,
    author: String,
    branch: String,
    staged: usize,
    cursor: (usize, usize),
}

/// What one frame needs from the repository.
struct Lists<'a> {
    unstaged: &'a [Item],
    staged: &'a [Item],
}

/// What the dialog asks of the person besides its own buttons: a question to answer yes or no, a text to give.
pub struct Questions<'a> {
    pub confirm: &'a mut ConfirmState,
    pub prompt: &'a mut PromptState,
    pub templates: &'a mut TemplatesState,
}

/// Draws the dialog when it is open and applies what the user did.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut CommitDialogState,
    sheet: &mut SheetState,
    questions: Questions<'_>,
    out: &mut Vec<Intent>,
) {
    let Questions {
        confirm,
        prompt,
        templates,
    } = questions;
    if !state.open {
        return;
    }
    // 0a. What the Options menu holds comes from the remembered preferences, every frame (nothing remembered: the defaults).
    state.options = CommitOptions::from_pref(
        view.slice::<UiPrefsState>()
            .and_then(|prefs| prefs.get(commit_options::PREF_KEY)),
    );
    // 0a2. The earlier messages and the templates come from the remembered preferences too.
    {
        let prefs = view.slice::<UiPrefsState>();
        state.history = history_from_pref(prefs.and_then(|p| p.get(commit_messages::HISTORY_KEY)));
        state.templates = templates_from_pref(prefs.and_then(|p| p.get(commit_messages::TEMPLATES_KEY)));
        // 0a4. The three splits' sizes; a dragged one shows its own until the preferences hold the same.
        state.splits = Splits::from_prefs(|key| prefs.and_then(|p| p.get(key)));
        if let Some(resize) = state.resize {
            state.resize = crate::splits::settled(Some(resize), state.splits.of(resize.split));
        }
        // 0a3. Each list's grouping too (`<list>.groupBy`, `<list>.dense`).
        for (list, spec) in state.lists.iter_mut().zip([&UNSTAGED, &STAGED]) {
            list.grouping = Grouping::from_prefs(
                prefs.and_then(|p| p.get(&mode_key(spec.pref))),
                prefs.and_then(|p| p.get(&dense_key(spec.pref))),
            );
        }
    }
    // 0b. What a prompt of the Options menu answered since the last frame (the key, the author).
    take_option_answers(state, prompt, out);
    // 0. The last commit's message arrived for Amend; a commit that ended since the last frame empties the box, or git's words go to
    //    the strip; Commit & push goes on to the push.
    let head = view
        .session::<CommitState>(session)
        .and_then(|c| c.head_message());
    fill_from_head(state, head);
    // 0b2. The template arrived: it starts the box, when the box is still empty.
    let template = view
        .session::<CommitState>(session)
        .and_then(|c| c.template_answer());
    fill_from_template(state, template);
    // 0c. The last commit's message arrived for an amend that the Amend shortcut started with an empty box.
    let forced = take_forced_head(state, head);
    settle(view, session, state, sheet, confirm, out);
    settle_reset(view, session, state, confirm);
    settle_apply(view, session, state);
    if !state.open {
        return;
    }
    // 1. What the repository has: the status split in two lists, the branch and the author.
    let status = view.session::<StatusState>(session);
    let files = status
        .and_then(|s| s.snapshot())
        .map(|s| s.files.clone())
        .unwrap_or_default();
    // `closeWhenAllCommitted`: once the status is known and nothing is left to commit the dialog closes (also when it opens that way).
    if state.options.close_when_all_committed
        && status.and_then(|s| s.snapshot()).is_some()
        && files.is_empty()
    {
        state.open = false;
        return;
    }
    let (unstaged, staged) = split(&files);
    let branch = status
        .and_then(|s| s.branch().map(str::to_owned))
        .unwrap_or_else(|| "(detached)".to_owned());
    let config = view
        .slice::<SettingsState>()
        .map(|s| s.config().clone())
        .unwrap_or_default();
    // 2. A file that left a list (staged, committed, discarded) is no longer selected there.
    forget_gone(&mut state.lists[0], &unstaged);
    forget_gone(&mut state.lists[1], &staged);
    let strip = StripInfo {
        error: state.error.clone().unwrap_or_default(),
        author: author_text(&config),
        branch,
        staged: staged.len(),
        cursor: state.cursor,
    };
    // 3. The panel: the body draws the lists, the viewer and the message area, the footer the strip.
    let spec = PanelSpec {
        test_id: "commit-dialog",
        title: "Commit",
        icon: "check",
        width: WIDTH,
        height: HEIGHT,
        buttons: &[],
        keys: false,
        plain_body: true,
        footer_strip: Some(STRIP_HEIGHT),
        over_dialog: false,
        covered: false,
    };
    let lists = Lists {
        unstaged: &unstaged,
        staged: &staged,
    };
    let mut actions: Vec<Action> = Vec::new();
    // 2b. What the keyboard asks: the shortcuts act while the message box has the keyboard, and are taken before it can read them (no
    //     line break); an amend that waited for the last message goes on now.
    if let Some(text) = forced {
        actions.push(Action::ForceAmendWith(text));
    }
    if ctx.memory(|m| m.has_focus(message_box_id())) {
        let platform = commit_keys::platform();
        let keymap = view.slice::<HotkeyState>().map_or_else(
            || gx_hotkeys_model::default_hotkeys_for(platform).to_vec(),
            HotkeyState::keymap,
        );
        match commit_keys::take_commit_key(ctx, &keymap, platform) {
            Some(CommitKey::Commit) => actions.push(Action::Commit),
            Some(CommitKey::Amend) => actions.push(Action::ForceAmend),
            None => {}
        }
    }
    let outcome = show_panel_with_footer(
        ctx,
        &spec,
        |ui| draw_body(ui, view, session, state, &lists, &mut actions, out),
        |ui, rect| draw_strip(ui, rect, &strip),
    );
    // 3b. The open menu, above the dialog: it takes Escape and a press outside before the dialog does.
    if let Some((kind, anchor)) = state.menu {
        let (menu_id, entries) = match kind {
            Menu::Message => ("commit-message-menu", history_rows(&state.history)),
            Menu::Templates => ("commit-templates-menu", template_rows(&state.templates)),
            Menu::Options => ("commit-options-menu", commit_options::rows(&state.options)),
            Menu::Group(which) => (
                if which == 0 {
                    "commit-unstaged-group-menu"
                } else {
                    "commit-staged-group-menu"
                },
                menu_rows(&state.lists[which].grouping),
            ),
            Menu::Context(which) => (
                if which == 0 {
                    "commit-unstaged-context-menu"
                } else {
                    "commit-staged-context-menu"
                },
                commit_context::rows(which),
            ),
        };
        let width = menu_width(ctx, &entries);
        // The popover's fill is translucent (the original blurs what is behind it, egui cannot): over the dialog's buttons the words
        // would be read through it, so the menu gets an opaque backing of the dialog's own colour first, on its own layer, below it.
        let size = popover_menu::popover_size(width, &entries);
        let origin = popover_menu::popover_origin(anchor, size, ctx.screen_rect().size());
        let backing = egui::LayerId::new(egui::Order::Debug, egui::Id::new(("popover-menu", menu_id)));
        ctx.layer_painter(backing).rect_filled(
            Rect::from_min_size(origin, size),
            CornerRadius::same(popover_menu::RADIUS as u8),
            Design::of(ctx.style().visuals.dark_mode).content,
        );
        let menu = popover_menu::show_ordered(
            ctx,
            menu_id,
            anchor,
            width,
            &entries,
            &mut [],
            false,
            egui::Order::Debug,
        );
        match menu.chosen {
            // A row of a file's menu acts on the files selected in its list; the menu closes.
            Some(id) if matches!(kind, Menu::Context(_)) => {
                state.menu = None;
                if let (Menu::Context(which), Some(pick)) = (kind, commit_context::pick_of(&id)) {
                    let items = if which == 0 { lists.unstaged } else { lists.staged };
                    let names = selected_names(items, &state.lists[which]);
                    actions.push(match pick {
                        ContextPick::Stage => Action::Stage(names),
                        ContextPick::Reset => Action::ResetFiles(names),
                        ContextPick::Ignore => Action::IgnoreFiles(names),
                        ContextPick::Assume => Action::AssumeFiles(names),
                        ContextPick::Unstage => Action::Unstage(names),
                    });
                }
            }
            // "Edit templates…" opens the dialog of the templates over this one, on a copy of what is stored.
            Some(id) if pick_of(&id) == Some(Pick::EditTemplates) => {
                state.menu = None;
                templates.open(&state.templates);
            }
            // The two rows that end in "…" ask for text first; the menu closes and the prompt opens over the dialog.
            Some(id) => match choice_of(&id) {
                Some(asking @ (Choice::AskGpgKey | Choice::AskAuthor)) => {
                    state.menu = None;
                    ask_option(asking, &state.options, prompt);
                }
                _ => actions.push(Action::ChooseRow(id)),
            },
            None if menu.close => state.menu = None,
            None => {}
        }
    }
    // 4. Escape and the close control close it; Enter belongs to the message box. While a question is open the keys were taken by it.
    let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if outcome.close || escape {
        state.open = false;
    }
    // A menu does not outlive its dialog.
    if !state.open {
        state.menu = None;
    }
    // 5. What was asked: each action becomes its command. A commit remembers which operations existed, so it knows its own end.
    let newest = newest_operation(view, session);
    for action in actions {
        // An action that discards work comes back as a question: asked unless the person turned that question off.
        if let Some(question) = apply(action, session, state, staged.len(), newest, out) {
            if confirm_dialog::is_asked(view, question.asking) {
                confirm.ask(question);
            } else {
                // The person turned the question off: its yes is given.
                out.extend(question.on_ok);
                if let Some(pending) = state.pending.as_mut() {
                    pending.confirming = false;
                }
            }
        }
    }
}

/// Drops the selected keys that are not in `items` any more.
fn forget_gone(list: &mut ListState, items: &[Item]) {
    list.selected.retain(|key| items.iter().any(|i| &i.key == key));
}

/// Turns one action into the core command it is; a refusal the dialog can see itself goes to the strip.
fn apply(
    action: Action,
    session: SessionId,
    state: &mut CommitDialogState,
    staged_count: usize,
    newest_operation: u64,
    out: &mut Vec<Intent>,
) -> Option<Confirmation> {
    let on_repo = |id: &str, params: serde_json::Value| Intent::Run {
        id: id.to_owned(),
        params,
        repo: Some(session.0),
    };
    match action {
        // 1. Stage and Unstage send the paths; nothing to send is nothing to do.
        Action::Stage(paths) => push_paths(
            out,
            on_repo("commit.stageFiles", serde_json::json!({ "paths": paths })),
            &paths,
        ),
        Action::Unstage(paths) => push_paths(
            out,
            on_repo("commit.unstageFiles", serde_json::json!({ "paths": paths })),
            &paths,
        ),
        // 1b. The context menu's rows: Reset asks first (the yes is the confirmed discard), the other two send the names.
        Action::ResetFiles(paths) => {
            if paths.is_empty() {
                return None;
            }
            return Some(Confirmation {
                question: reset_question(paths.len()),
                message: RESET_MESSAGE.to_owned(),
                ok_label: "Discard Changes".to_owned(),
                cancel_label: "Cancel".to_owned(),
                danger: true,
                asking: Asking::Always,
                on_ok: vec![on_repo(
                    "commit.discardChanges",
                    serde_json::json!({ "paths": paths, "confirmed": true }),
                )],
                token: None,
            });
        }
        Action::IgnoreFiles(names) => push_paths(
            out,
            on_repo(
                "repoTools.write",
                serde_json::json!({ "request": { "kind": "appendIgnore", "names": names } }),
            ),
            &names,
        ),
        Action::AssumeFiles(paths) => push_paths(
            out,
            on_repo(
                "commit.assumeUnchanged",
                serde_json::json!({ "paths": paths, "value": true }),
            ),
            &paths,
        ),
        // 2. Commit and Commit & push: a problem the dialog knows is said in the strip, otherwise the commit is asked for.
        //    The box is not touched here: it empties when git says the commit worked (`settle`).
        Action::Commit | Action::CommitAndPush => {
            let ask = Ask {
                push: action == Action::CommitAndPush,
                force_amend: false,
                text: state.message.clone(),
            };
            return start_commit(state, session, ask, staged_count, newest_operation, out);
        }
        // 2b. The Amend shortcut: with a message in the box (or Amend ticked) it is a commit as an amend; with an empty box and no tick
        //     the last commit's message is asked for first and `ForceAmendWith` follows when it arrives.
        Action::ForceAmend => {
            if state.pending.is_some() || state.reset.is_some() {
                return None;
            }
            if state.amend || !state.message.trim().is_empty() {
                let ask = Ask {
                    push: false,
                    force_amend: true,
                    text: state.message.clone(),
                };
                return start_commit(state, session, ask, staged_count, newest_operation, out);
            }
            state.forcing = true;
            out.push(on_repo("commit.readHeadMessage", serde_json::Value::Null));
        }
        Action::ForceAmendWith(text) => {
            let ask = Ask {
                push: false,
                force_amend: true,
                text,
            };
            return start_commit(state, session, ask, staged_count, newest_operation, out);
        }
        // 3b. Amend commit: ticking asks for the last commit's message (it fills the box when it arrives); unticking forgets the ask.
        Action::ToggleAmend => {
            state.amend = !state.amend;
            state.head_asked = state.amend;
            if state.amend {
                out.push(on_repo("commit.readHeadMessage", serde_json::Value::Null));
            }
        }
        // 3. Stash staged changes: only the index goes into the stash, run quietly (the original's `runQuiet`: no sheet).
        Action::StashStaged => out.push(on_repo("stash.save", serde_json::json!({ "stagedOnly": true }))),
        // 3b1. A right click puts the menu under the pointer, whatever was open.
        Action::OpenContext(which, anchor) => state.menu = Some((Menu::Context(which), anchor)),
        // 3b2. A menu's button opens it under itself; a second press of the same button closes it, a press of another one opens that.
        Action::OpenMenu(kind, anchor) => {
            state.menu = match state.menu {
                Some((open, _)) if open == kind => None,
                _ => Some((kind, anchor)),
            };
        }
        // 3b3. A row of the menu: an earlier message or a template replaces the box; an option is remembered (`uiPrefs.set`) and shown at
        //      once. The menu closes.
        Action::ChooseRow(id) => {
            let open = state.menu.take();
            // A row of a list's "Group files" menu is remembered (`uiPrefs.set`) and shown at once.
            if let Some((Menu::Group(which), _)) = open {
                let list = [&UNSTAGED, &STAGED][which].pref;
                if let Some(change) = state.lists[which].grouping.choose(&id) {
                    let (key, value) = pref_of(list, change);
                    out.push(Intent::Run {
                        id: "uiPrefs.set".to_owned(),
                        params: serde_json::json!({ "key": key, "value": value }),
                        repo: None,
                    });
                }
            }
            // The message rows put the text in the box, whatever it held (`setMessage(entry)`, `setMessage(template.text)`).
            match pick_of(&id) {
                Some(Pick::Earlier(at)) => {
                    if let Some(text) = state.history.get(at) {
                        state.message = text.clone();
                    }
                }
                Some(Pick::Template(at)) => {
                    if let Some(template) = state.templates.get(at) {
                        state.message = template.text.clone();
                    }
                }
                Some(Pick::EditTemplates) => {}
                None => {}
            }
            // A row that asks for text changes nothing by itself: its answer does (`take_option_answers`).
            if let Some(choice) = choice_of(&id) {
                if !matches!(choice, Choice::AskGpgKey | Choice::AskAuthor) {
                    state.options.apply(choice);
                    remember_options(&state.options, out);
                }
            }
        }
        // 3c. Reset author: only a tick.
        Action::ToggleResetAuthor => state.reset_author = !state.reset_author,
        // 3d. Reset soft: always asked (no setting), not a danger one: its changes stay staged. A yes is `reset("soft", HEAD~1)`; the
        //     dialog closes when it worked. One at a time, and not while a commit runs.
        Action::ResetSoft => {
            if state.pending.is_some() || state.reset.is_some() {
                return None;
            }
            state.reset = Some(PendingReset {
                after: newest_operation,
                confirming: true,
            });
            return Some(Confirmation {
                question: "Undo the last commit?".to_owned(),
                message: "Its changes stay staged, ready to commit again.".to_owned(),
                ok_label: "Reset soft".to_owned(),
                cancel_label: "Cancel".to_owned(),
                danger: false,
                asking: Asking::Always,
                on_ok: vec![on_repo(
                    "resetClean.reset",
                    serde_json::json!({ "mode": "soft", "options": { "commit": "HEAD~1" } }),
                )],
                token: Some(RESET_SOFT_TOKEN),
            });
        }
        // 4. Reset all changes: a question first, in the original's words; its yes is the confirmed hard reset (core refuses it unconfirmed).
        Action::ResetAll => {
            return Some(Confirmation {
                question: "Discard all uncommitted changes?".to_owned(),
                message:
                    "Every change in the working tree, staged or not, is thrown away. This cannot be undone."
                        .to_owned(),
                ok_label: "Discard Changes".to_owned(),
                cancel_label: "Cancel".to_owned(),
                danger: true,
                asking: Asking::ResetHard,
                on_ok: vec![on_repo(
                    "resetClean.reset",
                    serde_json::json!({ "mode": "hard", "confirmed": true }),
                )],
                token: None,
            });
        }
    }
    None
}

/// What a commit is asked with.
struct Ask {
    /// Push the current branch once it worked (Commit & push).
    push: bool,
    /// Amend even when the box is not ticked (the Amend shortcut).
    force_amend: bool,
    /// The message to send.
    text: String,
}

/// Starts a commit (`commitNow`): a problem the dialog knows is said in the strip, otherwise the commit is asked for; an amend asks
/// "Amend the last commit?" first and the commit is the yes.
fn start_commit(
    state: &mut CommitDialogState,
    session: SessionId,
    ask: Ask,
    staged_count: usize,
    newest_operation: u64,
    out: &mut Vec<Intent>,
) -> Option<Confirmation> {
    // A commit or a reset is already on its way: a second press (a double click) must not make a second one.
    if state.pending.is_some() || state.reset.is_some() {
        return None;
    }
    // 1. An amend needs a message only; a commit needs staged files too.
    let amending = state.amend || ask.force_amend;
    state.error = if amending {
        amend_problem(&ask.text)
    } else {
        commit_problem(&ask.text, staged_count)
    }
    .map(str::to_owned);
    if state.error.is_some() {
        return None;
    }
    // 2. The message and the options travel with every commit: sign-off, no-verify, the author and the signing choice.
    let mut params = serde_json::json!({ "message": ask.text });
    for (name, value) in state.options.flags() {
        params[name] = value;
    }
    if amending {
        params["amend"] = serde_json::Value::Bool(true);
        // `...(amending && resetAuthor ? { resetAuthor: true } : {})`: only an amend can take the author over.
        if state.reset_author {
            params["resetAuthor"] = serde_json::Value::Bool(true);
        }
    }
    let create = Intent::Run {
        id: "commit.create".to_owned(),
        params,
        repo: Some(session.0),
    };
    // 3. The text that goes to git is what the history keeps if it worked, whatever is typed meanwhile.
    state.sent = ask.text;
    state.pending = Some(PendingCommit {
        after: newest_operation,
        push: ask.push,
        confirming: amending,
    });
    // 4. Rewriting the last commit asks first (`confirmations.amend`); the yes sends the commit.
    if amending {
        return Some(Confirmation {
            question: "Amend the last commit?".to_owned(),
            message: "This rewrites the last commit. If it was already pushed, pushing it again will require a force push."
                .to_owned(),
            ok_label: "Amend".to_owned(),
            cancel_label: "Cancel".to_owned(),
            danger: true,
            asking: Asking::Amend,
            on_ok: vec![create],
            token: Some(AMEND_TOKEN),
        });
    }
    out.push(create);
    None
}

/// The last commit's message arrived for an amend the shortcut asked it for: its text (empty when there is no commit), once.
fn take_forced_head(state: &mut CommitDialogState, answer: Option<Option<&str>>) -> Option<String> {
    if !state.forcing {
        return None;
    }
    let answer = answer?;
    state.forcing = false;
    Some(answer.unwrap_or("").to_owned())
}

/// Which asker a prompt of the Options menu belongs to.
const GPG_KEY_TOKEN: &str = "commit-gpg-key";
const AUTHOR_TOKEN: &str = "commit-author";

/// Stores the options (`uiPrefs.set`), so the next run starts from them.
fn remember_options(options: &CommitOptions, out: &mut Vec<Intent>) {
    out.push(Intent::Run {
        id: "uiPrefs.set".to_owned(),
        params: serde_json::json!({
            "key": commit_options::PREF_KEY,
            "value": options.to_pref(),
        }),
        repo: None,
    });
}

/// Opens the prompt of a row that asks for text (`promptGpgKey`, `promptAuthor`): the box holds what is stored now.
fn ask_option(choice: Choice, options: &CommitOptions, prompt: &mut PromptState) {
    match choice {
        Choice::AskGpgKey => prompt.ask(Prompt::new(GPG_KEY_TOKEN, "GPG key", "Key id", &options.gpg_key)),
        Choice::AskAuthor => prompt.ask(Prompt::new(
            AUTHOR_TOKEN,
            "Author",
            "Author (format: \"name <mail>\"), empty to use the configured identity",
            &options.author,
        )),
        // The other rows do not ask.
        _ => {}
    }
}

/// Takes what the prompts of the Options menu answered: OK keeps the text (the key also makes the signing "specific") and stores the
/// options; a cancel changes nothing.
fn take_option_answers(state: &mut CommitDialogState, prompt: &mut PromptState, out: &mut Vec<Intent>) {
    if let Some(Some(key)) = prompt.take_answer(GPG_KEY_TOKEN) {
        state.options.set_gpg_key(key);
        remember_options(&state.options, out);
    }
    if let Some(Some(author)) = prompt.take_answer(AUTHOR_TOKEN) {
        state.options.set_author(author);
        remember_options(&state.options, out);
    }
}

const AMEND_TOKEN: &str = "commit-amend";

/// Names the question "Undo the last commit?" for its asker.
const RESET_SOFT_TOKEN: &str = "commit-reset-soft";

/// Follows a soft reset: a no ends it (git untouched, the dialog stays); after a yes the first ended "Reset" operation newer than the
/// ones that existed when it was asked for is its own (`end_soft_reset`).
fn settle_reset(
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut CommitDialogState,
    confirm: &mut ConfirmState,
) {
    let Some(mut pending) = state.reset else {
        return;
    };
    // 1. Still being asked: a no ends it here, a yes starts looking for its end.
    if pending.confirming {
        match confirm.take_answer(RESET_SOFT_TOKEN) {
            Some(Answer::No) => state.reset = None,
            Some(Answer::Yes) => {
                pending.confirming = false;
                state.reset = Some(pending);
            }
            None => {}
        }
        return;
    }
    // 2. Its own end: the first "Reset" operation that ended after the question was asked.
    let ended = view.session::<OperationsState>(session).and_then(|operations| {
        operations
            .finished()
            .iter()
            .find(|f| f.label == "Reset" && operation_number(&f.id).is_some_and(|n| n > pending.after))
            .cloned()
    });
    if let Some(ended) = ended {
        end_soft_reset(state, &ended);
    }
}

/// Sends the lines or the hunk of the viewed file to the core (`applyLines`): its staged side gives them back, the other stages them.
/// The buttons wait until the operation ends.
fn start_apply(
    state: &mut CommitDialogState,
    session: SessionId,
    newest_operation: u64,
    patch: &str,
    out: &mut Vec<Intent>,
) {
    let staged = state.viewed.as_ref().is_some_and(|v| v.staged);
    out.push(Intent::Run {
        id: "commit.lines".to_owned(),
        params: patch_apply::apply_params(staged, patch),
        repo: Some(session.0),
    });
    state.applying = Some(newest_operation);
    state.picked.clear();
}

/// Follows an apply: the first ended "Stage lines" or "Unstage lines" operation newer than the ones that existed when it was sent is its
/// own. The diff is read again whatever happened; git's words go to the strip when it refused.
fn settle_apply(view: &ReadView<'_>, session: SessionId, state: &mut CommitDialogState) {
    let Some(after) = state.applying else {
        return;
    };
    let ended = view.session::<OperationsState>(session).and_then(|operations| {
        operations
            .finished()
            .iter()
            .find(|f| {
                patch_apply::operation_labels().contains(&f.label.as_str())
                    && operation_number(&f.id).is_some_and(|n| n > after)
            })
            .cloned()
    });
    let Some(ended) = ended else {
        return;
    };
    state.applying = None;
    state.diff_asked = None;
    if ended.outcome != Outcome::Succeeded {
        state.error = Some(failure_text_or(&ended, "The lines were not applied."));
    }
}

/// A soft reset ended (`resetSoftAndClose`): it worked, so the dialog closes; git refused, so the dialog stays and shows git's words.
fn end_soft_reset(state: &mut CommitDialogState, ended: &Finished) {
    state.reset = None;
    if ended.outcome == Outcome::Succeeded {
        state.open = false;
        return;
    }
    state.error = Some(failure_text_or(ended, "The reset did not complete."));
}

/// The popover's width for its widest row: the 12.5 px label after the 15 px lead and an 8 px gap, 8 px of padding on each side of the row,
/// inside the box's border and padding, plus 2 px: the row cuts a label that does not fit with an ellipsis and measures it at its
/// designed width, so a room that is exactly that wide can tip over by a rounding error and cut the longest label.
pub(crate) fn menu_width(ctx: &Context, entries: &[popover_menu::Entry]) -> f32 {
    // Read outside `ctx.fonts`: the context's lock is not re-entrant, and asking it again from inside the closure hangs the frame.
    let scale = ctx.pixels_per_point();
    let widest = entries
        .iter()
        .filter_map(|entry| match entry {
            popover_menu::Entry::Row(row) => Some(ctx.fonts(|fonts| {
                let galley = fonts.layout_no_wrap(
                    row.label.clone(),
                    FontId::new(12.5, weight_family(400)),
                    Color32::PLACEHOLDER,
                );
                designed_width(galley.size().x, 12.5, scale)
            })),
            _ => None,
        })
        .fold(0.0_f32, f32::max);
    2.0 + widest
        + popover_menu::LEAD_WIDTH
        + popover_menu::ROW_GAP
        + 2.0 * popover_menu::ROW_PAD
        + 2.0 * (popover_menu::BORDER + popover_menu::PADDING)
}

/// The last commit's message arrived (`answer`): it fills the box when Amend is still ticked and waiting for it; a repository without a
/// commit (`Some(None)`) leaves the box alone; an answer after unticking is ignored.
fn fill_from_head(state: &mut CommitDialogState, answer: Option<Option<&str>>) {
    if !(state.amend && state.head_asked) {
        return;
    }
    let Some(answer) = answer else {
        return;
    };
    state.head_asked = false;
    if let Some(text) = answer {
        state.message = text.to_owned();
    }
}

/// The message a template starts (`getMessageWithTemplate`): what is in the box already when there is anything, else the template
/// without its `#` comment lines (git drops them from an edited message; `-F` would keep them).
pub fn message_with_template(current: &str, template: &str) -> String {
    if !current.is_empty() {
        return current.to_owned();
    }
    template
        .split('\n')
        .filter(|line| !line.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The commit template arrived (`answer`, with the number of the ask it answers): it starts the box once per opening, only into an empty
/// box (typing while it loaded wins); no template (`Some((_, None))`) leaves the box alone; no answer yet, or only the answer of an
/// earlier opening, keeps waiting.
fn fill_from_template(state: &mut CommitDialogState, answer: Option<(u64, Option<&str>)>) {
    if !state.template_asked {
        return;
    }
    let Some((seq, answer)) = answer else {
        return;
    };
    if seq <= state.template_after {
        return;
    }
    state.template_asked = false;
    if let Some(template) = answer {
        state.message = message_with_template(&state.message, template);
    }
}

/// What the strip says about a commit that did not succeed: git's stderr, else its stdout, trimmed (the original's
/// `(stderr.length > 0 ? stderr : stdout).trim()`); when git said nothing (the commit was stopped before it ran) a short sentence.
fn failure_text(finished: &Finished) -> String {
    failure_text_or(finished, "The commit did not complete.")
}

/// Looks for the end of the commit in flight. Success empties the box (and, for Commit & push, closes the dialog and pushes the current
/// branch); a failure keeps the box and puts git's words in the strip.
fn settle(
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut CommitDialogState,
    sheet: &mut SheetState,
    confirm: &mut ConfirmState,
    out: &mut Vec<Intent>,
) {
    // 1. Nothing in flight, nothing to look for.
    let Some(mut pending) = state.pending else {
        return;
    };
    // 1b. An amend that is still being asked: a no ends it (the box and the tick stay), a yes starts looking for its end.
    if pending.confirming {
        match confirm.take_answer(AMEND_TOKEN) {
            Some(Answer::No) => state.pending = None,
            Some(Answer::Yes) => {
                pending.confirming = false;
                state.pending = Some(pending);
            }
            None => {}
        }
        return;
    }
    // 2. The commit is the first ended "Commit" operation newer than the ones that existed when it was asked for.
    let ended = view.session::<OperationsState>(session).and_then(|operations| {
        operations
            .finished()
            .iter()
            .find(|f| f.label == "Commit" && operation_number(&f.id).is_some_and(|n| n > pending.after))
            .cloned()
    });
    let Some(ended) = ended else {
        return;
    };
    state.pending = None;
    // 3. Not succeeded: the message stays, git's words go to the strip, nothing is pushed.
    if ended.outcome != Outcome::Succeeded {
        state.error = Some(failure_text(&ended));
        return;
    }
    // 4. Succeeded: the message joins the earlier ones, the box empties and the amend tick is gone
    //    (`setHistory([text, ...]); setMessage(""); setAmend(false)`).
    out.push(history_intent(state));
    state.message.clear();
    state.amend = false;
    // `if (options.closeAfterCommit) props.onClose()`: a commit that worked closes the dialog unless the person turned that off.
    if !pending.push {
        if state.options.close_after_commit {
            state.open = false;
        }
        return;
    }
    // 5. Commit & push: the dialog closes and the sheet follows a push of the current branch to its default remote.
    state.open = false;
    let inputs = PushInputs::read(view, session);
    let mut form = PushForm::initial(&inputs);
    // A detached HEAD has no branch name: HEAD itself is pushed, to the same name.
    if inputs.current_branch.is_none() {
        form.local_branch = "HEAD".to_owned();
        form.remote_branch.clear();
    }
    if let Ok(go) = form.submit() {
        process_sheet::begin(sheet, view, session, &go.label);
        out.push(Intent::Run {
            id: "remote.push".to_owned(),
            params: go.params,
            repo: Some(session.0),
        });
    }
}

/// Stores the earlier messages with the one that was just committed in front (`uiPrefs.set`).
fn history_intent(state: &CommitDialogState) -> Intent {
    Intent::Run {
        id: "uiPrefs.set".to_owned(),
        params: serde_json::json!({
            "key": commit_messages::HISTORY_KEY,
            "value": remember(&state.history, &state.sent),
        }),
        repo: None,
    }
}

/// Pushes `intent` unless there are no `paths`.
fn push_paths(out: &mut Vec<Intent>, intent: Intent, paths: &[String]) {
    if !paths.is_empty() {
        out.push(intent);
    }
}

/// The body: the two lists with the staging strip between them on the left, the viewer and the message area on the right.
fn draw_body(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut CommitDialogState,
    lists: &Lists<'_>,
    actions: &mut Vec<Action>,
    out: &mut Vec<Intent>,
) {
    let d = Design::of(ui.visuals().dark_mode);
    let body = ui.max_rect();
    // 1. The body is the content colour; its left column and the divider that ends it.
    ui.painter().rect_filled(body, 0.0, d.content);
    let sizes = current_sizes(state, body);
    let left = Rect::from_min_size(body.min, Vec2::new(sizes.left, body.height()));
    let divider = Rect::from_min_size(left.right_top(), Vec2::new(1.0, body.height()));
    ui.painter().rect_filled(divider, 0.0, d.separator);
    // 2. The unstaged list, the two rules under it, the staging strip, the staged list.
    let unstaged = Rect::from_min_size(left.min, Vec2::new(sizes.left, sizes.unstaged));
    draw_list(ui, &d, unstaged, &UNSTAGED, lists.unstaged, state, actions, 0);
    for row in [sizes.unstaged, sizes.unstaged + 1.0] {
        let rule = Rect::from_min_size(
            Pos2::new(left.min.x, left.min.y + row),
            Vec2::new(sizes.left, 1.0),
        );
        ui.painter().rect_filled(rule, 0.0, d.separator);
    }
    draw_staging(ui, &d, left, sizes.unstaged, lists, state, actions);
    let staged = Rect::from_min_max(
        Pos2::new(left.min.x, left.min.y + sizes.unstaged + STAGED_GAP),
        left.max,
    );
    draw_list(ui, &d, staged, &STAGED, lists.staged, state, actions, 1);
    // 3. The right column.
    let right = Rect::from_min_max(Pos2::new(divider.max.x, body.min.y), body.max);
    draw_right(ui, &d, view, session, right, sizes.message, state, actions, out);
    // 4. The three splitters, over everything: the line between the panes with a grab area on both sides of it.
    let viewer_bottom = right.min.y + right.height() - sizes.message - RULES;
    let lines = [
        (Split::Left, divider, body.min.x, body.width()),
        (
            Split::Unstaged,
            Rect::from_min_size(
                Pos2::new(left.min.x, left.min.y + sizes.unstaged),
                Vec2::new(sizes.left, 1.0),
            ),
            body.min.y,
            body.height(),
        ),
        (
            Split::Message,
            Rect::from_min_size(
                Pos2::new(right.min.x, viewer_bottom + 1.0),
                Vec2::new(right.width(), 1.0),
            ),
            body.min.y,
            body.height(),
        ),
    ];
    for (split, line, start, total) in lines {
        let bar = Bar {
            split,
            line,
            start,
            total,
        };
        splitter(ui, &d, &mut state.resize, state.splits.of(split), out, &bar);
    }
}

/// The three sizes as drawn: remembered (or being dragged), kept within the minimums of this window.
fn current_sizes(state: &CommitDialogState, body: Rect) -> Splits {
    let size = |split: Split, total: f32| {
        let wanted = match state.resize {
            Some(r) if r.split == split => r.size,
            _ => state.splits.of(split),
        };
        split.clamp(wanted, total)
    };
    Splits {
        left: size(Split::Left, body.width()),
        unstaged: size(Split::Unstaged, body.height()),
        message: size(Split::Message, body.height()),
    }
}

/// What differs between the two lists.
struct ListSpec {
    test_id: &'static str,
    tree_id: &'static str,
    filter_id: &'static str,
    salt: &'static str,
    title: &'static str,
    empty: &'static str,
    /// The key the list's grouping is remembered under (`<pref>.groupBy`, `<pref>.dense`).
    pref: &'static str,
    /// The unstaged list ends in "N files changed".
    summary: bool,
}

const UNSTAGED: ListSpec = ListSpec {
    test_id: "commit-unstaged",
    tree_id: "commit-unstaged-tree",
    filter_id: "commit-unstaged-filter",
    salt: "commit-unstaged-filter",
    title: "Unstaged changes",
    empty: "No unstaged changes.",
    pref: "commit.unstaged",
    summary: true,
};

const STAGED: ListSpec = ListSpec {
    test_id: "commit-staged",
    tree_id: "commit-staged-tree",
    filter_id: "commit-staged-filter",
    salt: "commit-staged-filter",
    title: "Staged changes",
    empty: "No staged changes.",
    pref: "commit.staged",
    summary: false,
};

/// One file list: the group-by button and the filter, the heading, the tree of rows (or the empty sentence) and the summary.
#[allow(clippy::too_many_arguments)]
fn draw_list(
    ui: &mut Ui,
    d: &Design,
    rect: Rect,
    spec: &ListSpec,
    items: &[Item],
    state: &mut CommitDialogState,
    actions: &mut Vec<Action>,
    which: usize,
) {
    let node = ui.interact(rect, ui.id().with(spec.test_id), Sense::hover());
    tag(ui.ctx(), &node, Some(spec.test_id));
    // 1. The head: the group-by button and the filter field; the first list's field has the keyboard on opening.
    let list_state = &mut state.lists[which];
    let first_open = which == 0 && state.focus_filter;
    let (filter_bottom, group_by) = list_head(
        ui,
        rect,
        &mut list_state.filter,
        spec.salt,
        spec.filter_id,
        first_open,
    );
    // The group-by button opens its menu under itself.
    if group_by.clicked() {
        actions.push(Action::OpenMenu(Menu::Group(which), group_by.rect));
    }
    if first_open {
        state.focus_filter = false;
    }
    // 2. The heading: the title with its count, in small capitals, 8 px under the field.
    let heading_top = filter_bottom + 8.0;
    draw_heading(ui, d, rect, heading_top, spec.title, items.len());
    // 3. The tree and, under it, the summary.
    let summary_height = if spec.summary && !items.is_empty() {
        SUMMARY_HEIGHT
    } else {
        0.0
    };
    let tree_top = heading_top + HEADING_HEIGHT;
    let tree = Rect::from_min_max(
        Pos2::new(rect.min.x, tree_top),
        Pos2::new(rect.max.x, rect.max.y - summary_height - TREE_TRIM),
    );
    let tree_node = ui.interact(tree, ui.id().with(spec.tree_id), Sense::hover());
    tag(ui.ctx(), &tree_node, Some(spec.tree_id));
    let rows = rows(
        items,
        &state.lists[which].filter,
        &state.lists[which].collapsed,
        &state.lists[which].grouping,
    );
    if rows.is_empty() {
        draw_empty(ui, d, tree, spec.empty);
    } else {
        draw_rows(ui, d, tree, &rows, state, actions, which);
    }
    if let (true, Some(text)) = (spec.summary, summary(items.len())) {
        draw_summary(ui, d, rect, &text);
    }
}

/// The heading: 11 px, weight 600, 0.4 px between letters, the title in `label-3` and its count in `label-2`. egui draws the 11 px at
/// its 10.7 px step (2.4 % small), so the letters get the missing width as extra spacing and the text spans what the design spans.
fn draw_heading(ui: &mut Ui, d: &Design, list: Rect, top: f32, title: &str, count: usize) {
    let text = heading(title, count);
    let font = FontId::new(11.0, weight_family(600));
    let job = |spacing: f32| {
        egui::text::LayoutJob::single_section(
            text.clone(),
            egui::text::TextFormat {
                font_id: font.clone(),
                color: d.label_3,
                extra_letter_spacing: spacing,
                ..Default::default()
            },
        )
    };
    // 1. The width at the CSS spacing, and the width the design spans: the first scaled by size over drawn size.
    let plain = ui.painter().layout_job(job(HEADING_SPACING)).size().x;
    let designed = designed_width(plain, 11.0, ui.ctx().pixels_per_point());
    // 2. The shortfall is shared by the gaps between the letters.
    let gaps = text.chars().count().saturating_sub(1).max(1) as f32;
    let galley = ui
        .painter()
        .layout_job(job(HEADING_SPACING + (designed - plain) / gaps));
    let at = Pos2::new(
        list.min.x + 14.0,
        top + HEADING_HEIGHT / 2.0 - galley.size().y / 2.0,
    );
    ui.painter().galley(at, galley, d.label_3);
}

/// "No staged changes.": 12 px in `label-2`, 18 px in from the tree's edge and from its top (an 8 px padding and the sentence's 10).
fn draw_empty(ui: &mut Ui, d: &Design, tree: Rect, text: &str) {
    put(
        ui,
        tree.min.x + 18.0,
        tree.min.y + 18.0 + TEXT_NUDGE_Y,
        text,
        FontId::new(HINT_SIZE, weight_family(400)),
        d.label_2,
    );
}

/// "2 files changed": 11 px in `label-2`, under a 1 px rule at the list's foot.
fn draw_summary(ui: &mut Ui, d: &Design, list: Rect, text: &str) {
    let top = list.max.y - SUMMARY_HEIGHT;
    let node_rect = Rect::from_min_max(Pos2::new(list.min.x, top), list.max);
    let node = ui.interact(node_rect, ui.id().with("file-status-summary"), Sense::hover());
    tag(ui.ctx(), &node, Some("file-status-summary"));
    // 1. The rule is the summary's own top border.
    ui.painter().rect_filled(
        Rect::from_min_size(node_rect.min, Vec2::new(node_rect.width(), 1.0)),
        0.0,
        d.separator,
    );
    // 2. The text: 14 px in, 10 px padding under the rule.
    put(
        ui,
        node_rect.min.x + 14.0,
        node_rect.min.y + 1.0 + 10.0 + 7.0,
        text,
        FontId::new(11.0, weight_family(400)),
        d.label_2,
    );
}

/// The rows of a tree from its top; the area scrolls when there are more than fit.
fn draw_rows(
    ui: &mut Ui,
    d: &Design,
    tree: Rect,
    rows: &[Row],
    state: &mut CommitDialogState,
    actions: &mut Vec<Action>,
    which: usize,
) {
    let mut inner = ui.new_child(UiBuilder::new().id_salt(("commit-rows", which)).max_rect(tree));
    inner.set_clip_rect(tree.intersect(ui.clip_rect()));
    inner.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::vertical()
        .id_salt(("commit-rows-scroll", which))
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show_rows(&mut inner, ROW, rows.len(), |ui, range| {
            for position in range {
                draw_row(ui, d, tree, &rows[position], state, actions, which);
            }
        });
}

/// One row: the selection or hover fill, the twisty (a folder's) or its empty column, the icon, the name, the status pill.
fn draw_row(
    ui: &mut Ui,
    d: &Design,
    tree: Rect,
    row: &Row,
    state: &mut CommitDialogState,
    actions: &mut Vec<Action>,
    which: usize,
) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(tree.width(), ROW), Sense::click());
    let inset = Rect::from_min_max(
        Pos2::new(rect.min.x + ROW_PAD_X, rect.min.y),
        Pos2::new(rect.max.x - ROW_PAD_X, rect.max.y),
    );
    let (depth, label, key, status, expanded) = parts(row);
    let selected = key.is_some_and(|k| state.lists[which].selected.contains(k));
    // 1. The fill: selected is the selection tint, hovered the hover layer.
    if selected {
        ui.painter()
            .rect_filled(inset, CornerRadius::same(ROW_RADIUS), d.selection_tint);
    } else if response.hovered() {
        ui.painter()
            .rect_filled(inset, CornerRadius::same(ROW_RADIUS), d.control_hover);
    }
    // 2. The twisty column, the icon and the name.
    let cy = rect.center().y;
    let content = inset.min.x + ROW_LEAD + depth as f32 * ROW_INDENT;
    if let Some(open) = expanded {
        let icon = if open { "chevron-down" } else { "chevron-right" };
        paint_icon_at(ui, icon, Pos2::new(content + 1.0, cy), TWISTY_ICON, d.label_3);
    }
    let icon_x = content + TWISTY + ROW_GAP;
    let tint = if selected { d.label_2 } else { d.label_3 };
    // A group of the status grouping keeps the icon's slot but draws nothing in it (`<Icon name={undefined}>`).
    if let Some(glyph) = row_glyph(row) {
        paint_icon_at(ui, glyph, Pos2::new(icon_x, cy), ROW_ICON, tint);
    }
    let (weight, ink) = if selected {
        (600, d.selection)
    } else if matches!(row, Row::Group { .. }) {
        // `.ui-tree-row-bold .ui-tree-label { font-weight: 700 }`
        (700, d.label)
    } else {
        (400, d.label)
    };
    // The folder of a file in the flat and grouped layouts comes first, in the muted ink (`<span className="muted">`).
    let mut text_x = icon_x + ROW_ICON + ROW_GAP;
    let dir = row_dir(row);
    if !dir.is_empty() {
        let muted = if selected { ink } else { d.label_3 };
        text_x += put(
            ui,
            text_x,
            cy + TEXT_NUDGE_Y,
            dir,
            FontId::new(ROW_FONT, weight_family(weight)),
            muted,
        );
    }
    put(
        ui,
        text_x,
        cy + TEXT_NUDGE_Y,
        label,
        FontId::new(ROW_FONT, weight_family(weight)),
        ink,
    );
    // 3. A file's pill at the row's right edge, 6 px in.
    if let Some(status) = status {
        pill_letter(ui, d, Pos2::new(inset.max.x - 6.0, cy), status);
    }
    name(ui.ctx(), &response, &format!("{dir}{label}"));
    tag(ui.ctx(), &response, Some("commit-row"));
    // 4. What the press did.
    on_row_pressed(&response, row, state, actions, which);
}

/// The glyph in front of a row's name: a folder's (and an extension group's) folder, a file's page, none for a status group.
fn row_glyph(row: &Row) -> Option<&'static str> {
    match row {
        Row::Folder { .. } => Some("folder"),
        Row::Group { folder_icon, .. } => folder_icon.then_some("folder"),
        Row::File { .. } => Some("file"),
    }
}

/// The folder drawn before a file's name (empty in the tree and for folders and groups).
fn row_dir(row: &Row) -> &str {
    match row {
        Row::File { dir, .. } => dir,
        Row::Folder { .. } | Row::Group { .. } => "",
    }
}

/// A row's depth, label, key, status pill and — for a folder — whether it is open.
fn parts(row: &Row) -> (usize, &str, Option<&str>, Option<FileStatus>, Option<bool>) {
    match row {
        Row::Folder {
            label,
            depth,
            expanded,
            ..
        } => (*depth, label, None, None, Some(*expanded)),
        Row::Group { label, expanded, .. } => (0, label, None, None, Some(*expanded)),
        Row::File {
            label,
            depth,
            key,
            status,
            ..
        } => (*depth, label, Some(key), Some(*status), None),
    }
}

/// A click selects a file (and shows its diff) or folds a folder; a double click moves the file across.
fn on_row_pressed(
    response: &egui::Response,
    row: &Row,
    state: &mut CommitDialogState,
    actions: &mut Vec<Action>,
    which: usize,
) {
    match row {
        Row::Folder { id, expanded, .. } | Row::Group { id, expanded, .. } => {
            if response.clicked() {
                toggle_folder(&mut state.lists[which], id, *expanded);
            }
            // A folder cannot be selected: its menu is the menu of what is selected, and there is none without a selection.
            if let (true, Some(at)) = (response.secondary_clicked(), response.interact_pointer_pos()) {
                if !state.lists[which].selected.is_empty() {
                    actions.push(Action::OpenContext(which, Rect::from_min_size(at, Vec2::ZERO)));
                }
            }
        }
        Row::File {
            key, name, status, ..
        } => {
            if response.clicked() {
                select_file(state, which, key, name, *status);
            }
            // A right click selects an unselected file first (like the tree does), then opens the menu at the pointer.
            if let (true, Some(at)) = (response.secondary_clicked(), response.interact_pointer_pos()) {
                if !state.lists[which].selected.contains(key) {
                    select_file(state, which, key, name, *status);
                }
                actions.push(Action::OpenContext(which, Rect::from_min_size(at, Vec2::ZERO)));
            }
            if gx_ui_kit::widgets::click::double_clicked_here(response) {
                actions.push(move_action(which, name));
            }
        }
    }
}

/// Folds an open folder, opens a folded one.
fn toggle_folder(list: &mut ListState, id: &str, expanded: bool) {
    if expanded {
        list.collapsed.insert(id.to_owned());
    } else {
        list.collapsed.remove(id);
    }
}

/// Selects exactly this file in its list and shows its diff.
fn select_file(state: &mut CommitDialogState, which: usize, key: &str, file: &str, status: FileStatus) {
    state.lists[which].selected = BTreeSet::from([key.to_owned()]);
    state.viewed = Some(Viewed {
        name: file.to_owned(),
        staged: which == 1,
        // A new file that is not tracked has nothing to compare with: its diff is the whole file.
        untracked: which == 0 && status == FileStatus::Untracked,
    });
}

/// The action a double click on a file of list `which` is: stage it from the first list, unstage it from the second.
fn move_action(which: usize, file: &str) -> Action {
    if which == 0 {
        Action::Stage(vec![file.to_owned()])
    } else {
        Action::Unstage(vec![file.to_owned()])
    }
}

/// The names of the selected files of a list, in the list's order.
fn selected_names(items: &[Item], list: &ListState) -> Vec<String> {
    items
        .iter()
        .filter(|i| list.selected.contains(&i.key))
        .map(|i| i.name.clone())
        .collect()
}

/// `text`'s width at its designed `size` and `weight` (egui's own is wider; layout that follows a text uses this one).
fn designed_text_width(ui: &Ui, text: &str, size: f32, weight: u16) -> f32 {
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        FontId::new(size, weight_family(weight)),
        Color32::PLACEHOLDER,
    );
    designed_width(galley.size().x, size, ui.ctx().pixels_per_point())
}

/// What every labelled button of the dialog shares (`mac.css` `.ui-button` and `.ui-toolstrip-button`): 14 px / 500 text, 14 px side
/// padding inside a 1 px border (the rect's 15), a 16 px icon and 6 px between the parts.
fn skin_button() -> NativeButton<'static> {
    NativeButton {
        font_size: 14.0,
        padding_x: 15.0,
        icon_size: 16.0,
        gap: TOOLSTRIP_GAP,
        label_dy: DIALOG_LABEL_DY,
        ..NativeButton::default()
    }
}

/// The staging strip between the lists: Stage all, Stage, a rule, Unstage all, Unstage.
fn draw_staging(
    ui: &mut Ui,
    d: &Design,
    left: Rect,
    unstaged_height: f32,
    lists: &Lists<'_>,
    state: &CommitDialogState,
    actions: &mut Vec<Action>,
) {
    let top = left.min.y + unstaged_height + STAGING_TOP;
    let mut x = left.min.x + 8.0;
    // 1. Each button: its test id, icon, label and the action it is.
    let stage_all = Action::Stage(lists.unstaged.iter().map(|i| i.name.clone()).collect());
    let stage = Action::Stage(selected_names(lists.unstaged, &state.lists[0]));
    let unstage_all = Action::Unstage(lists.staged.iter().map(|i| i.name.clone()).collect());
    let unstage = Action::Unstage(selected_names(lists.staged, &state.lists[1]));
    let buttons: [(&str, &str, Option<&str>, Action); 5] = [
        ("toolbar-stage-all", "circle-plus", None, stage_all),
        ("toolbar-stage", "circle-plus", Some("Stage"), stage),
        ("", "", None, Action::Commit),
        ("toolbar-unstage-all", "circle-minus", None, unstage_all),
        ("toolbar-unstage", "circle-minus", Some("Unstage"), unstage),
    ];
    for (test_id, icon, label, action) in buttons {
        // 2. The rule between the two groups: a 9 px box (the 6 px gap before it is the button's own) with a 1 px line in its middle.
        if test_id.is_empty() {
            let rule = Rect::from_center_size(Pos2::new(x + 4.5, top + 16.0), Vec2::new(1.0, 14.0));
            ui.painter().rect_filled(rule, 0.0, d.separator_strong);
            x += 9.0 + 6.0;
            continue;
        }
        let spec = NativeButton {
            label,
            icon: Some(icon),
            test_id: Some(test_id),
            ..skin_button()
        };
        let width = button_auto_width(ui, &spec);
        let rect = Rect::from_min_size(Pos2::new(x, top), Vec2::new(width, 32.0));
        if native_button_at(ui, rect, &spec).clicked() {
            actions.push(action);
        }
        x = rect.max.x + 6.0;
    }
}

/// The right column: the viewer, the rules under it and the message area.
#[allow(clippy::too_many_arguments)]
fn draw_right(
    ui: &mut Ui,
    d: &Design,
    view: &ReadView<'_>,
    session: SessionId,
    right: Rect,
    message_height: f32,
    state: &mut CommitDialogState,
    actions: &mut Vec<Action>,
    out: &mut Vec<Intent>,
) {
    // 1. The viewer: the Diff tab's toolbar over the hint or the patch; the message area keeps `message_height` under the rules.
    let viewer_height = right.height() - RULES - message_height;
    let mut viewer = Rect::from_min_size(right.min, Vec2::new(right.width(), viewer_height));
    // 1b. A merge with conflicts puts the banner above the viewer, which gives it the room (`.commit-diff` is a column: the banner,
    //     then the viewer with `flex: 1`).
    let merging = view.session::<StatusState>(session).and_then(|s| s.repo_state());
    if offers_conflict_button(merging) {
        if draw_conflict_banner(ui, viewer) {
            state.solve_asked = true;
        }
        viewer.min.y += CONFLICT_BANNER_HEIGHT;
    }
    draw_viewer(ui, d, view, session, viewer, state, out);
    // 2. The message area on the window colour, from the second rule's row on: `--separator` is translucent, so the same token reads
    //    (230,234,238) over the viewer's white (two rows: the viewer's bottom border and a row of the gap) and (226,230,235) over the
    //    window colour (the message area's own top border, picture 020 rows 494 to 496).
    let area = Rect::from_min_max(
        Pos2::new(right.min.x, right.min.y + viewer_height + 2.0),
        right.max,
    );
    ui.painter().rect_filled(area, 0.0, d.window);
    for row in [viewer_height, viewer_height + 1.0, viewer_height + 2.0] {
        let rule = Rect::from_min_size(
            Pos2::new(right.min.x, right.min.y + row),
            Vec2::new(right.width(), 1.0),
        );
        ui.painter().rect_filled(rule, 0.0, d.separator);
    }
    let content = Rect::from_min_max(
        Pos2::new(right.min.x, right.min.y + viewer_height + 3.0),
        right.max,
    );
    draw_message_area(ui, d, content, state, actions);
}

/// The conflict banner above the viewer (`.commit-conflict-banner`: `padding: 8px 14px 0` around a 32 px button).
const CONFLICT_BANNER_HEIGHT: f32 = 8.0 + 32.0;

/// The banner's danger button "Solve merge conflicts": it opens `ResolveConflictsDialog` over this dialog. True when it was pressed.
fn draw_conflict_banner(ui: &mut Ui, viewer: Rect) -> bool {
    let spec = NativeButton {
        label: Some("Solve merge conflicts"),
        tone: Tone::Danger,
        test_id: Some("commit-solve-conflicts"),
        ..skin_button()
    };
    let width = button_auto_width(ui, &spec);
    let rect = Rect::from_min_size(
        Pos2::new(viewer.min.x + 14.0, viewer.min.y + 8.0),
        Vec2::new(width, 32.0),
    );
    native_button_at(ui, rect, &spec).clicked()
}

/// The viewer: the toolbar, then "Select a file to see its changes." or the file's patch.
fn draw_viewer(
    ui: &mut Ui,
    d: &Design,
    view: &ReadView<'_>,
    session: SessionId,
    viewer: Rect,
    state: &mut CommitDialogState,
    out: &mut Vec<Intent>,
) {
    let node = ui.interact(viewer, ui.id().with("file-viewer"), Sense::hover());
    tag(ui.ctx(), &node, Some("file-viewer"));
    viewer_toolbar(ui, d, viewer, DIALOG_TOOLBAR_PAD, TEXT_NUDGE_Y, &mut state.viewer);
    let body = Rect::from_min_max(Pos2::new(viewer.min.x, viewer.min.y + TOOLBAR_HEIGHT), viewer.max);
    // 1. Without a file there is only the hint.
    let Some(viewed) = state.viewed.clone() else {
        put(
            ui,
            body.min.x + 12.0,
            body.min.y + 20.0,
            "Select a file to see its changes.",
            FontId::new(VIEWER_HINT_SIZE, weight_family(400)),
            d.label_2,
        );
        return;
    };
    // 2. The diff is asked for once per file, side and context setting.
    let key = format!("{}|{}|{}", viewed.name, viewed.staged, state.viewer.context);
    if state.diff_asked.as_deref() != Some(&key) {
        state.diff_asked = Some(key);
        out.push(Intent::Run {
            id: "files.read".to_owned(),
            params: serde_json::json!({ "request": {
                "kind": "fileDiff",
                "path": viewed.name,
                "staged": viewed.staged,
                "untracked": viewed.untracked,
                "contextLines": state.viewer.context,
            } }),
            repo: Some(session.0),
        });
    }
    // 3. The answer when it is the one for this file.
    let patch = view
        .session::<FilesState>(session)
        .and_then(|s| s.answer("fileDiff"))
        .and_then(|answer| match (&answer.request, &answer.result) {
            (Request::FileDiff { path, staged, .. }, Ok(Output::Patch(text)))
                if *path == viewed.name && *staged == viewed.staged =>
            {
                Some(text.text.clone())
            }
            _ => None,
        });
    match patch {
        Some(text) => {
            let drawn = draw_patch(ui, d, body, state, &viewed, &text);
            take_drawn(state, session, newest_operation(view, session), drawn, out);
        }
        None => draw_loading(ui, d, body),
    }
}

/// The file's patch, with a node over it (`commit-patch`) that names the file and its added and removed lines.
fn draw_patch(
    ui: &mut Ui,
    d: &Design,
    body: Rect,
    state: &mut CommitDialogState,
    viewed: &Viewed,
    patch: &str,
) -> commit_patch::Drawn {
    // 1. The patch is parsed once per text; another text starts with nothing ticked.
    if state.parsed.as_ref().map(|(text, _)| text.as_str()) != Some(patch) {
        state.parsed = Some((patch.to_owned(), parse_unified_diff(patch)));
        state.picked.clear();
    }
    // 2. Hunks with their controls; a patch without a hunk (a binary file, a mode change) is shown as the plain text it is.
    let mut drawn = commit_patch::Drawn::default();
    match &state.parsed {
        Some((_, diff)) if !diff.hunks.is_empty() => {
            drawn = commit_patch::draw(
                ui,
                d,
                body,
                diff,
                viewed.staged,
                &state.picked,
                state.applying.is_some(),
            );
        }
        _ => patch_view(ui, d, body, patch),
    }
    let node = ui.interact(body, ui.id().with("commit-patch"), Sense::hover());
    tag(ui.ctx(), &node, Some("commit-patch"));
    gx_ui_kit::widgets::a11y::name(ui.ctx(), &node, &patch_summary(&viewed.name, patch));
    drawn
}

/// What the hunks' controls asked for: a tick is kept, a hunk's button or the bar's sends its patch.
fn take_drawn(
    state: &mut CommitDialogState,
    session: SessionId,
    newest_operation: u64,
    drawn: commit_patch::Drawn,
    out: &mut Vec<Intent>,
) {
    if let Some((hunk, line)) = drawn.toggled {
        state.picked.toggle(hunk, line);
    }
    let (Some(viewed), Some((_, diff))) = (state.viewed.as_ref(), state.parsed.as_ref()) else {
        return;
    };
    let patch = match drawn.hunk {
        Some(hunk) => patch_apply::hunk_patch(diff, &viewed.name, hunk),
        None if drawn.apply => patch_apply::picked_patch(diff, &viewed.name, &state.picked),
        None => None,
    };
    if let Some(patch) = patch {
        start_apply(state, session, newest_operation, &patch, out);
    }
}

/// "Loading…" in the viewer's body while the patch is on its way.
fn draw_loading(ui: &mut Ui, d: &Design, body: Rect) {
    put(
        ui,
        body.min.x + 12.0,
        body.min.y + 20.0,
        "Loading…",
        FontId::new(HINT_SIZE, weight_family(400)),
        d.label_2,
    );
}

/// The message area: the three menus, the box, the Amend row and the Commit buttons.
fn draw_message_area(
    ui: &mut Ui,
    d: &Design,
    area: Rect,
    state: &mut CommitDialogState,
    actions: &mut Vec<Action>,
) {
    let left = area.min.x + 16.0;
    // 1. The menus' row: a pencil, a clipboard and a plain one, each with a chevron and the menu it opens.
    let menus_top = area.min.y + 12.0;
    let mut x = left;
    for (test_id, icon, label, menu) in [
        (
            "toolbar-commit-message-menu",
            Some("pencil"),
            "Commit message",
            Menu::Message,
        ),
        (
            "toolbar-commit-templates",
            Some("clipboard-list"),
            "Commit templates",
            Menu::Templates,
        ),
        ("toolbar-commit-options", None, "Options", Menu::Options),
    ] {
        let spec = NativeButton {
            label: Some(label),
            icon,
            trailing_icon: Some("chevron-down"),
            trailing_size: TOOLSTRIP_CARET,
            test_id: Some(test_id),
            ..skin_button()
        };
        let width = button_auto_width(ui, &spec);
        let rect = Rect::from_min_size(Pos2::new(x, menus_top), Vec2::new(width, 32.0));
        let pressed = native_button_at(ui, rect, &spec).clicked();
        if pressed {
            actions.push(Action::OpenMenu(menu, rect));
        }
        x = rect.max.x + 6.0;
    }
    // 2. The box: 665 x 67, a mono font, 8 px / 10 px padding, 8 px corners.
    let boxed = Rect::from_min_size(
        Pos2::new(left, menus_top + 32.0 + 6.0),
        Vec2::new(
            area.width() - 32.0,
            // The box takes what the area (with its border) gains or loses against its starting 210 px, down to 60.
            (MESSAGE_HEIGHT + area.height() + AREA_BORDER - Split::Message.default_size())
                .max(MESSAGE_BOX_MIN),
        ),
    );
    draw_message_box(ui, d, boxed, state);
    // 3. The Amend row, 8 px under the box, wraps like the original's flex row (`.commit-buttons`): the Amend checkbox, its extras (only
    //    while it is ticked), the counter, Stash and Reset all, then the Commit pair at the right edge of the line it lands on.
    let row_top = boxed.max.y + 8.0;
    let amend_width = AMEND_BOX + 7.0 + designed_text_width(ui, "Amend commit", 13.0, 400);
    let author_width = AMEND_BOX + 7.0 + designed_text_width(ui, "Reset author", 13.0, 400);
    let soft_spec = NativeButton {
        label: Some("Reset soft"),
        icon: Some("reset-current-branch-to-here"),
        test_id: Some("commit-reset-soft"),
        enabled: state.pending.is_none() && state.reset.is_none(),
        ..skin_button()
    };
    let soft_width = button_auto_width(ui, &soft_spec);
    let counter_text = counter(&state.message);
    let counter_width = designed_text_width(ui, &counter_text, 12.0, 400);
    let row_buttons = [
        (
            "commit-stash",
            "stash",
            "Stash staged changes",
            Action::StashStaged,
        ),
        (
            "commit-reset-all",
            "rotate-ccw",
            "Reset all changes",
            Action::ResetAll,
        ),
    ];
    let button_specs: Vec<NativeButton<'_>> = row_buttons
        .iter()
        .map(|(test_id, icon, label, _)| NativeButton {
            label: Some(label),
            icon: Some(icon),
            test_id: Some(test_id),
            ..skin_button()
        })
        .collect();
    let primary: Vec<(&str, &str, &str, Tone, Action)> = vec![
        ("commit-button", "check", "Commit", Tone::Default, Action::Commit),
        (
            "commit-push-button",
            "push",
            "Commit & push",
            Tone::Primary,
            Action::CommitAndPush,
        ),
    ];
    let primary_specs: Vec<NativeButton<'_>> = primary
        .iter()
        .map(|(test_id, icon, label, tone, _)| NativeButton {
            label: Some(label),
            icon: Some(icon),
            tone: *tone,
            test_id: Some(test_id),
            ..skin_button()
        })
        .collect();
    let primary_widths: Vec<f32> = primary_specs.iter().map(|s| button_auto_width(ui, s)).collect();
    let primary_width = primary_widths.iter().sum::<f32>() + 8.0 * (primary_widths.len() as f32 - 1.0);
    // The items in order; the extras are one item (a row of their own with a 4 px gap).
    let mut widths = vec![amend_width];
    if state.amend {
        widths.push(author_width + 4.0 + soft_width);
    }
    widths.push(counter_width);
    for spec in &button_specs {
        widths.push(button_auto_width(ui, spec));
    }
    widths.push(primary_width);
    let places = wrap_row(&widths, area.width() - 32.0, 12.0);
    // `wrap_row` gives one place per item, in order; each item takes the next one (a missing place cannot happen, and would sit at the left).
    let mut taken = 0;
    let mut take = || {
        let place = places.get(taken).copied().unwrap_or(Place { line: 0, x: 0.0 });
        taken += 1;
        place
    };
    let line_top = |line: usize| row_top + line as f32 * 40.0;
    // 3a. The Amend checkbox.
    let at = take();
    let amend_top_left = Pos2::new(left + at.x, line_top(at.line) + 8.0);
    let amend_field = choice(
        ui,
        amend_top_left,
        "Amend commit",
        state.amend,
        false,
        "commit-amend-field",
    );
    if amend_field.clicked() {
        actions.push(Action::ToggleAmend);
    }
    // The test id `commit-amend` names the checkbox itself (15 x 15), not its label.
    let amend_box = ui.interact(
        Rect::from_min_size(amend_top_left, Vec2::splat(AMEND_BOX)),
        ui.id().with("commit-amend"),
        Sense::hover(),
    );
    tag(ui.ctx(), &amend_box, Some("commit-amend"));
    // 3b. The extras, while Amend is ticked: Reset author (a checkbox) and Reset soft (a button), 4 px apart.
    if state.amend {
        let at = take();
        let top = line_top(at.line);
        let author_top_left = Pos2::new(left + at.x, top + 8.0);
        let author_field = choice(
            ui,
            author_top_left,
            "Reset author",
            state.reset_author,
            false,
            "commit-reset-author-field",
        );
        if author_field.clicked() {
            actions.push(Action::ToggleResetAuthor);
        }
        let author_box = ui.interact(
            Rect::from_min_size(author_top_left, Vec2::splat(AMEND_BOX)),
            ui.id().with("commit-reset-author"),
            Sense::hover(),
        );
        tag(ui.ctx(), &author_box, Some("commit-reset-author"));
        let soft_rect = Rect::from_min_size(
            Pos2::new(left + at.x + author_width + 4.0, top),
            Vec2::new(soft_width, 32.0),
        );
        if native_button_at(ui, soft_rect, &soft_spec).clicked() {
            actions.push(Action::ResetSoft);
        }
    }
    // 3c. The counter, then Stash staged changes and Reset all changes; each button names what it asks for.
    let at = take();
    put_counter(ui, d, left + at.x, line_top(at.line) + 16.0, &counter_text);
    for (spec, (_, _, _, action)) in button_specs.iter().zip(row_buttons) {
        let at = take();
        let width = button_auto_width(ui, spec);
        let rect = Rect::from_min_size(Pos2::new(left + at.x, line_top(at.line)), Vec2::new(width, 32.0));
        if native_button_at(ui, rect, spec).clicked() {
            actions.push(action);
        }
    }
    // 4. The Commit pair, on the line the row put it: Commit, then the primary Commit & push at the right edge, 8 px apart.
    let at = take();
    let mut x = left + at.x;
    for ((spec, width), (_, _, _, _, action)) in primary_specs.iter().zip(&primary_widths).zip(primary) {
        let rect = Rect::from_min_size(Pos2::new(x, line_top(at.line)), Vec2::new(*width, 32.0));
        if native_button_at(ui, rect, spec).clicked() {
            actions.push(action);
        }
        x += width + 8.0;
    }
}

/// The message box's id: the shortcuts act only while it has the keyboard.
fn message_box_id() -> egui::Id {
    egui::Id::new("commit-message-edit")
}

/// The message box: a multi-line edit with the placeholder "Commit message"; it keeps the caret for the strip.
fn draw_message_box(ui: &mut Ui, d: &Design, boxed: Rect, state: &mut CommitDialogState) {
    // 1. The field: content fill, 1 px strong border, 8 px corners.
    ui.painter().rect_filled(boxed, CornerRadius::same(8), d.content);
    ui.painter().rect_stroke(
        boxed,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, d.separator_strong),
        egui::StrokeKind::Inside,
    );
    // 2. The edit covers the whole field (a press anywhere in it focuses it); its margin is the field's padding, and its node is the field.
    let mut child = ui.new_child(UiBuilder::new().id_salt("commit-message").max_rect(boxed));
    let output = egui::TextEdit::multiline(&mut state.message)
        .id(message_box_id())
        .frame(false)
        .desired_width(boxed.width())
        .font(FontId::new(12.5, egui::FontFamily::Monospace))
        .hint_text(egui::RichText::new("Commit message").color(d.label_3))
        .margin(egui::Margin::symmetric(12, 10))
        .show(&mut child);
    tag_in(ui.ctx(), &output.response, boxed, Some("commit-message"));
    name(ui.ctx(), &output.response, &state.message);
    // 3. The caret for the strip.
    if let Some(range) = output.cursor_range {
        state.cursor = caret_position(&state.message, range.primary.ccursor.index);
    }
}

/// The counter's text at `x`, centred on `cy`: 12 px in `label-2`. Returns its rectangle (the node `commit-subject-counter`).
fn put_counter(ui: &mut Ui, d: &Design, x: f32, cy: f32, text: &str) -> Rect {
    let font = FontId::new(12.0, weight_family(400));
    let width = put(ui, x, cy + TEXT_NUDGE_Y, text, font, d.label_2);
    let rect = Rect::from_min_size(Pos2::new(x, cy - 8.0), Vec2::new(width, 16.0));
    let node = ui.interact(rect, ui.id().with("commit-subject-counter"), Sense::hover());
    tag(ui.ctx(), &node, Some("commit-subject-counter"));
    name(ui.ctx(), &node, text);
    rect
}

/// The footer strip: the error (taking the space that is left, in `danger`), then the author, the branch, the staged count and the
/// caret, 16 px apart, at the right edge.
fn draw_strip(ui: &mut Ui, rect: Rect, info: &StripInfo) {
    let d = Design::of(ui.visuals().dark_mode);
    let node = ui.interact(rect, ui.id().with("commit-status-strip"), Sense::hover());
    tag(ui.ctx(), &node, Some("commit-status-strip"));
    // 1. The four texts from the right edge inwards.
    let font = FontId::new(STRIP_FONT, weight_family(400));
    let texts = [
        format!("Ln {} Col {}", info.cursor.0, info.cursor.1),
        format!("Staged: {}", info.staged),
        format!("Branch: {}", info.branch),
        info.author.clone(),
    ];
    // The strip's node says what it shows, left to right.
    let said: Vec<&str> = texts.iter().rev().map(String::as_str).collect();
    name(ui.ctx(), &node, &said.join(" | "));
    let cy = rect.center().y;
    let mut right = rect.max.x;
    for text in &texts {
        let galley = ui.painter().layout_no_wrap(text.clone(), font.clone(), d.label_2);
        // The text ends at `right` (egui's glyphs are what they are); the next one ends where this one would begin at its design width,
        // so the strip's texts do not drift by egui's 2.4 % step on 11 px.
        let designed = designed_width(galley.size().x, STRIP_FONT, ui.ctx().pixels_per_point());
        ui.painter().galley(
            Pos2::new(right - galley.size().x, cy - galley.size().y / 2.0),
            galley,
            d.label_2,
        );
        right -= designed + STRIP_GAP;
    }
    // 2. The error, from the left edge to what the texts leave: its node is the span `commit-error`.
    let error = Rect::from_min_max(rect.min, Pos2::new(right.max(rect.min.x), rect.min.y));
    let error_node = ui.interact(error, ui.id().with("commit-error"), Sense::hover());
    tag(ui.ctx(), &error_node, Some("commit-error"));
    name(ui.ctx(), &error_node, &info.error);
    put_error(ui, &d, rect, right, &info.error, &font);
}

/// The error sentence in `danger`, cut where the other texts begin.
fn put_error(ui: &mut Ui, d: &Design, rect: Rect, limit: f32, text: &str, font: &FontId) {
    if text.is_empty() {
        return;
    }
    let clip = Rect::from_min_max(rect.min, Pos2::new(limit, rect.max.y));
    let painter = ui.painter().with_clip_rect(clip);
    let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), d.danger);
    painter.galley(
        Pos2::new(rect.min.x, rect.center().y - galley.size().y / 2.0),
        galley,
        Color32::PLACEHOLDER,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commit_options::GpgMode;
    use crate::prompt_dialog::Ended;
    use gx_feature_settings::ConfigEntryView;

    fn entry(key: &str, value: &str) -> ConfigEntryView {
        ConfigEntryView {
            key: key.to_owned(),
            value: value.to_owned(),
            origin: None,
        }
    }

    fn ended(stdout: &str, stderr: &str) -> Finished {
        Finished {
            id: "op-3".to_owned(),
            label: "Commit".to_owned(),
            outcome: Outcome::Failed,
            exit_code: 1,
            stdout: stdout.to_owned(),
            stderr: stderr.to_owned(),
        }
    }

    /// Spec (`commitNow`): a failed commit shows `(result.stderr.length > 0 ? result.stderr : result.stdout).trim()`; with nothing from
    /// git (stopped before it ran) the strip still says something, so a refusal is never silent.
    #[test]
    fn a_failed_commit_shows_stderr_then_stdout_trimmed() {
        assert_eq!(failure_text(&ended("out\n", "  hook says no\n")), "hook says no");
        assert_eq!(failure_text(&ended("only out\n", "")), "only out");
        assert_eq!(failure_text(&ended("only out\n", " \n")), "only out");
        assert_eq!(failure_text(&ended("", "")), "The commit did not complete.");
    }

    /// An operation's id is `op-<n>`; anything else has no number, so it can never be taken for a newer operation.
    #[test]
    fn an_operation_number_is_what_follows_op() {
        assert_eq!(operation_number("op-12"), Some(12));
        assert_eq!(operation_number("op-"), None);
        assert_eq!(operation_number("12"), None);
        assert_eq!(operation_number("op-x"), None);
    }

    /// Spec (`readIdentity`, `renderStatusStrip`): the strip names the author as `name <email>` from the merged config, the last value of
    /// a key winning; before the merged view has arrived it has nothing to say.
    #[test]
    fn the_author_comes_from_the_merged_config() {
        let config = ConfigView {
            scope: Some("effective".to_owned()),
            entries: vec![
                entry("user.name", "First"),
                entry("user.email", "a@example.com"),
                entry("user.name", "Demo Dev"),
            ],
            ..ConfigView::default()
        };
        assert_eq!(author_text(&config), "Demo Dev <a@example.com>");
        let local = ConfigView {
            scope: Some("local".to_owned()),
            ..config
        };
        assert_eq!(author_text(&local), " <>");
    }

    /// Spec (`stagedToolbar`, `onActivate`): a double click moves a file to the other list.
    #[test]
    fn a_double_click_moves_the_file_across() {
        assert_eq!(move_action(0, "a.txt"), Action::Stage(vec!["a.txt".to_owned()]));
        assert_eq!(move_action(1, "a.txt"), Action::Unstage(vec!["a.txt".to_owned()]));
    }

    /// Spec (`commitNow`): a commit the dialog can refuse itself says why in the strip and sends nothing; a good one sends the message
    /// and keeps it in the box until git says the commit worked.
    #[test]
    fn a_commit_is_checked_before_it_is_sent() {
        let session = SessionId(3);
        let mut state = CommitDialogState {
            open: true,
            ..CommitDialogState::default()
        };
        let mut out = Vec::new();
        apply(Action::Commit, session, &mut state, 1, 0, &mut out);
        assert_eq!(state.error.as_deref(), Some("Please enter a commit message."));
        assert!(out.is_empty());
        state.message = "Fix it".to_owned();
        apply(Action::Commit, session, &mut state, 0, 0, &mut out);
        assert_eq!(
            state.error.as_deref(),
            Some("There are no staged changes to commit.")
        );
        assert!(out.is_empty());
        apply(Action::Commit, session, &mut state, 2, 7, &mut out);
        assert_eq!(state.error, None);
        assert_eq!(
            out,
            vec![Intent::Run {
                id: "commit.create".to_owned(),
                params: serde_json::json!({ "message": "Fix it" }),
                repo: Some(3),
            }]
        );
        // The box keeps its text until git says the commit worked (`setMessage("")` follows `result.kind === "succeeded"`); the commit in
        // flight remembers which operations existed, and a second press while it runs sends nothing.
        assert_eq!(state.message, "Fix it");
        assert_eq!(
            state.pending,
            Some(PendingCommit {
                after: 7,
                push: false,
                confirming: false
            })
        );
        apply(Action::CommitAndPush, session, &mut state, 2, 9, &mut out);
        assert_eq!(out.len(), 1, "a second press while a commit runs sends nothing");
        assert_eq!(
            state.pending,
            Some(PendingCommit {
                after: 7,
                push: false,
                confirming: false
            })
        );
    }

    /// Spec (`useEffect [amend]`, `loadHeadMessage`): ticking Amend asks for the last commit's message once; unticking forgets the ask.
    #[test]
    fn ticking_amend_asks_for_the_last_message_and_unticking_forgets_it() {
        let session = SessionId(3);
        let mut state = CommitDialogState::default();
        let mut out = Vec::new();
        apply(Action::ToggleAmend, session, &mut state, 0, 0, &mut out);
        assert!(state.amend && state.head_asked);
        assert_eq!(
            out,
            vec![Intent::Run {
                id: "commit.readHeadMessage".to_owned(),
                params: serde_json::Value::Null,
                repo: Some(3),
            }]
        );
        apply(Action::ToggleAmend, session, &mut state, 0, 0, &mut out);
        assert!(!state.amend && !state.head_asked);
        assert_eq!(out.len(), 1, "unticking asks nothing");
    }

    /// Spec (`getMessageWithTemplate`): the template's `#` lines are dropped, the rest kept as written (blank lines and the final newline
    /// too); text already in the box is never replaced.
    #[test]
    fn a_template_starts_an_empty_box_without_its_comment_lines() {
        assert_eq!(
            message_with_template("", "# Describe the change\nTemplate subject\n\nTemplate body\n"),
            "Template subject\n\nTemplate body\n"
        );
        assert_eq!(
            message_with_template("", "Absolute template\n"),
            "Absolute template\n"
        );
        assert_eq!(message_with_template("", "# only a comment"), "");
        // A `#` that is not at the start of a line is text.
        assert_eq!(
            message_with_template("", "fix #12\n #indented"),
            "fix #12\n #indented"
        );
        assert_eq!(message_with_template("typed", "template"), "typed");
    }

    /// Spec (the effect runs once and `setMessage(current => ...)`): the answer is used once per opening, an answer for a repository
    /// without a template changes nothing, and an answer that finds typed text keeps it; no answer yet keeps waiting.
    #[test]
    fn the_template_is_taken_once_and_never_over_typed_text() {
        // The dialog opened when the core held the answer numbered 4; its own ask is answered with a higher number.
        let asking = || CommitDialogState {
            template_asked: true,
            template_after: 4,
            ..CommitDialogState::default()
        };
        let mut state = asking();
        fill_from_template(&mut state, None);
        assert_eq!((state.message.as_str(), state.template_asked), ("", true));
        // The answer of an earlier opening (4, or older) is not this opening's: the box stays empty and the dialog keeps waiting.
        fill_from_template(&mut state, Some((4, Some("Old template"))));
        assert_eq!((state.message.as_str(), state.template_asked), ("", true));
        fill_from_template(&mut state, Some((5, Some("# c\nSubject\n"))));
        assert_eq!(
            (state.message.as_str(), state.template_asked),
            ("Subject\n", false)
        );
        // The person empties the box: a later frame with the same answer does not put the template back.
        state.message.clear();
        fill_from_template(&mut state, Some((5, Some("# c\nSubject\n"))));
        assert_eq!(state.message, "");
        let mut state = asking();
        fill_from_template(&mut state, Some((5, None)));
        assert_eq!((state.message.as_str(), state.template_asked), ("", false));
        let mut state = CommitDialogState {
            message: "typed".to_owned(),
            ..asking()
        };
        fill_from_template(&mut state, Some((5, Some("Subject"))));
        assert_eq!((state.message.as_str(), state.template_asked), ("typed", false));
    }

    /// Spec (`useEffect(() => { readCommitTemplate()... }, [])`): opening the dialog asks for the template, of the session it opened in.
    #[test]
    fn opening_the_dialog_asks_for_the_template_of_its_session() {
        let mut state = CommitDialogState::default();
        let mut out = Vec::new();
        open_after(&mut state, Some("/repo"), 9, SessionId(7), &mut out);
        assert!(state.template_asked);
        assert_eq!(state.template_after, 9, "the answer the core held when it opened");
        assert!(
            out.iter().any(|i| matches!(
                i,
                Intent::Run { id, repo: Some(7), .. } if id == "commit.readTemplate"
            )),
            "{out:?}"
        );
    }

    /// Spec (the effect's `cancelled` flag): the answer fills the box only while Amend is ticked and the answer is awaited; a commit
    /// without a message leaves the box as it is; no answer yet keeps waiting.
    #[test]
    fn the_last_message_fills_the_box_only_while_amend_waits_for_it() {
        let waiting = || CommitDialogState {
            amend: true,
            head_asked: true,
            message: "typed".to_owned(),
            ..CommitDialogState::default()
        };
        let mut state = waiting();
        fill_from_head(&mut state, None);
        assert_eq!((state.message.as_str(), state.head_asked), ("typed", true));
        fill_from_head(&mut state, Some(Some("Old message\n\nBody")));
        assert_eq!(
            (state.message.as_str(), state.head_asked),
            ("Old message\n\nBody", false)
        );
        let mut state = waiting();
        fill_from_head(&mut state, Some(None));
        assert_eq!((state.message.as_str(), state.head_asked), ("typed", false));
        let mut unticked = CommitDialogState {
            head_asked: false,
            ..waiting()
        };
        unticked.amend = false;
        fill_from_head(&mut unticked, Some(Some("late")));
        assert_eq!(unticked.message, "typed", "an answer after unticking is ignored");
    }

    /// Spec (`commitNow`): with Amend ticked Commit asks "Amend the last commit?" first (`confirmations.amend`), and only a yes sends the
    /// commit, with `amend: true`; nothing staged is fine, an empty message is not.
    #[test]
    fn an_amend_asks_before_it_rewrites() {
        let session = SessionId(3);
        let mut state = CommitDialogState {
            amend: true,
            message: "Reworded".to_owned(),
            ..CommitDialogState::default()
        };
        let mut out = Vec::new();
        let asked = apply(Action::Commit, session, &mut state, 0, 5, &mut out).expect("an amend asks");
        assert_eq!(state.error, None, "nothing staged is allowed when amending");
        assert!(out.is_empty(), "nothing is sent before the answer");
        assert_eq!(asked.question, "Amend the last commit?");
        assert_eq!(
            asked.message,
            "This rewrites the last commit. If it was already pushed, pushing it again will require a force push."
        );
        assert_eq!(
            (asked.ok_label.as_str(), asked.danger, asked.asking),
            ("Amend", true, Asking::Amend)
        );
        assert_eq!(
            asked.on_ok,
            vec![Intent::Run {
                id: "commit.create".to_owned(),
                params: serde_json::json!({ "message": "Reworded", "amend": true }),
                repo: Some(3),
            }]
        );
        assert_eq!(
            state.pending,
            Some(PendingCommit {
                after: 5,
                push: false,
                confirming: true
            })
        );
        // An empty message is refused before any question.
        let mut empty = CommitDialogState {
            amend: true,
            ..CommitDialogState::default()
        };
        assert!(apply(Action::Commit, session, &mut empty, 0, 0, &mut out).is_none());
        assert_eq!(empty.error.as_deref(), Some("Please enter a commit message."));
    }

    /// Spec (`resetAuthor`, `commitNow`): `...(amending && resetAuthor ? { resetAuthor: true } : {})`: the flag goes only with an amend.
    #[test]
    fn reset_author_goes_to_git_only_with_an_amend() {
        let session = SessionId(3);
        let mut state = CommitDialogState {
            message: "Reworded".to_owned(),
            ..CommitDialogState::default()
        };
        let mut out = Vec::new();
        apply(Action::ToggleResetAuthor, session, &mut state, 1, 0, &mut out);
        assert!(state.reset_author);
        // An ordinary commit never carries it, ticked or not.
        apply(Action::Commit, session, &mut state, 1, 0, &mut out);
        assert_eq!(
            out,
            vec![Intent::Run {
                id: "commit.create".to_owned(),
                params: serde_json::json!({ "message": "Reworded" }),
                repo: Some(3),
            }]
        );
        // An amend carries it once the person said yes.
        state.pending = None;
        state.amend = true;
        let asked = apply(Action::Commit, session, &mut state, 1, 0, &mut out).expect("an amend asks");
        assert_eq!(
            asked.on_ok,
            vec![Intent::Run {
                id: "commit.create".to_owned(),
                params: serde_json::json!({ "message": "Reworded", "amend": true, "resetAuthor": true }),
                repo: Some(3),
            }]
        );
        apply(Action::ToggleResetAuthor, session, &mut state, 1, 0, &mut out);
        assert!(!state.reset_author);
    }

    /// Spec (`resetSoft`): the question "Undo the last commit?" is always asked (no setting turns it off), is not a danger one, and a yes
    /// is `reset("soft", { commit: "HEAD~1" })`; nothing runs before the answer, and while it is open or running no second one starts.
    #[test]
    fn reset_soft_always_asks_and_resets_to_the_previous_commit() {
        let session = SessionId(3);
        let mut state = CommitDialogState::default();
        let mut out = Vec::new();
        let asked = apply(Action::ResetSoft, session, &mut state, 0, 6, &mut out).expect("it asks");
        assert!(out.is_empty(), "nothing runs before the answer");
        assert_eq!(asked.question, "Undo the last commit?");
        assert_eq!(asked.message, "Its changes stay staged, ready to commit again.");
        assert_eq!(
            (asked.ok_label.as_str(), asked.danger, asked.asking),
            ("Reset soft", false, Asking::Always)
        );
        assert_eq!(
            asked.on_ok,
            vec![Intent::Run {
                id: "resetClean.reset".to_owned(),
                params: serde_json::json!({ "mode": "soft", "options": { "commit": "HEAD~1" } }),
                repo: Some(3),
            }]
        );
        assert_eq!(
            state.reset,
            Some(PendingReset {
                after: 6,
                confirming: true
            })
        );
        // A second press, or a Commit, while it is open or running does nothing.
        assert!(apply(Action::ResetSoft, session, &mut state, 0, 6, &mut out).is_none());
        state.message = "m".to_owned();
        assert!(apply(Action::Commit, session, &mut state, 1, 6, &mut out).is_none());
        assert!(out.is_empty());
    }

    /// Spec (`resetSoftAndClose`): a soft reset that worked closes the dialog; one that git refused leaves it open and shows git's words.
    #[test]
    fn a_soft_reset_closes_the_dialog_or_says_why_not() {
        let done = |outcome, stderr: &str| Finished {
            id: "op-7".to_owned(),
            label: "Reset".to_owned(),
            outcome,
            exit_code: 0,
            stdout: String::new(),
            stderr: stderr.to_owned(),
        };
        let mut state = CommitDialogState {
            open: true,
            reset: Some(PendingReset {
                after: 6,
                confirming: false,
            }),
            ..CommitDialogState::default()
        };
        end_soft_reset(&mut state, &done(Outcome::Succeeded, ""));
        assert!(!state.open && state.reset.is_none());
        let mut state = CommitDialogState {
            open: true,
            reset: Some(PendingReset {
                after: 6,
                confirming: false,
            }),
            ..CommitDialogState::default()
        };
        end_soft_reset(
            &mut state,
            &done(Outcome::Failed, "fatal: ambiguous argument 'HEAD~1'\n"),
        );
        assert!(state.open && state.reset.is_none());
        assert_eq!(state.error.as_deref(), Some("fatal: ambiguous argument 'HEAD~1'"));
        let mut state = CommitDialogState {
            open: true,
            reset: Some(PendingReset {
                after: 6,
                confirming: false,
            }),
            ..CommitDialogState::default()
        };
        end_soft_reset(&mut state, &done(Outcome::Failed, ""));
        assert_eq!(state.error.as_deref(), Some("The reset did not complete."));
    }

    /// Spec (`openDropdown`, `onSelect`): the Options button opens the menu under it (a second press closes it); choosing a row stores the
    /// changed options under `commit.options` and closes the menu; a row that is not one of the menu's changes nothing.
    #[test]
    fn the_options_menu_opens_and_choosing_a_row_stores_the_new_options() {
        let session = SessionId(3);
        let anchor = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(80.0, 32.0));
        let mut state = CommitDialogState::default();
        let mut out = Vec::new();
        apply(
            Action::OpenMenu(Menu::Options, anchor),
            session,
            &mut state,
            0,
            0,
            &mut out,
        );
        assert_eq!(state.menu, Some((Menu::Options, anchor)));
        apply(
            Action::OpenMenu(Menu::Options, anchor),
            session,
            &mut state,
            0,
            0,
            &mut out,
        );
        assert_eq!(state.menu, None, "a second press closes it");
        apply(
            Action::OpenMenu(Menu::Options, anchor),
            session,
            &mut state,
            0,
            0,
            &mut out,
        );
        apply(
            Action::ChooseRow("signoff".to_owned()),
            session,
            &mut state,
            0,
            0,
            &mut out,
        );
        assert_eq!(state.menu, None);
        assert!(state.options.sign_off);
        assert_eq!(
            out,
            vec![Intent::Run {
                id: "uiPrefs.set".to_owned(),
                params: serde_json::json!({ "key": "commit.options", "value": state.options.to_pref() }),
                repo: None,
            }]
        );
        out.clear();
        apply(
            Action::ChooseRow("nothing".to_owned()),
            session,
            &mut state,
            0,
            0,
            &mut out,
        );
        assert!(out.is_empty());
    }

    /// Spec (`openDropdown`): each of the three buttons opens its own menu under itself; another button's menu replaces the open one, the
    /// same button's second press closes it.
    #[test]
    fn each_button_opens_its_own_menu_and_a_second_press_closes_it() {
        let session = SessionId(3);
        let first = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(80.0, 32.0));
        let second = Rect::from_min_size(Pos2::new(100.0, 20.0), Vec2::new(80.0, 32.0));
        let mut state = CommitDialogState::default();
        let mut out = Vec::new();
        apply(
            Action::OpenMenu(Menu::Message, first),
            session,
            &mut state,
            0,
            0,
            &mut out,
        );
        assert_eq!(state.menu, Some((Menu::Message, first)));
        apply(
            Action::OpenMenu(Menu::Templates, second),
            session,
            &mut state,
            0,
            0,
            &mut out,
        );
        assert_eq!(
            state.menu,
            Some((Menu::Templates, second)),
            "another button's menu replaces it"
        );
        apply(
            Action::OpenMenu(Menu::Templates, second),
            session,
            &mut state,
            0,
            0,
            &mut out,
        );
        assert_eq!(state.menu, None);
        assert!(out.is_empty(), "opening a menu asks core for nothing");
    }

    /// Spec (`setMessage(entry)`, `setMessage(template.text)`): an earlier message or a template replaces whatever the box holds and
    /// closes the menu; nothing is asked of core. A row that stands for nothing (the list changed meanwhile) leaves the box alone.
    #[test]
    fn an_earlier_message_or_a_template_replaces_the_box() {
        let session = SessionId(3);
        let anchor = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(80.0, 32.0));
        let mut state = CommitDialogState {
            message: "typed".to_owned(),
            history: vec!["Second\n\nwhy".to_owned(), "First".to_owned()],
            templates: vec![Template {
                name: "Fix".to_owned(),
                text: "Fix: \n\nDetails".to_owned(),
            }],
            menu: Some((Menu::Message, anchor)),
            ..CommitDialogState::default()
        };
        let mut out = Vec::new();
        apply(
            Action::ChooseRow("history-1".to_owned()),
            session,
            &mut state,
            0,
            0,
            &mut out,
        );
        assert_eq!(state.message, "First");
        assert_eq!(state.menu, None);
        apply(
            Action::ChooseRow("history-0".to_owned()),
            session,
            &mut state,
            0,
            0,
            &mut out,
        );
        assert_eq!(
            state.message, "Second\n\nwhy",
            "the whole message, not its first line"
        );
        apply(
            Action::ChooseRow("template-0".to_owned()),
            session,
            &mut state,
            0,
            0,
            &mut out,
        );
        assert_eq!(state.message, "Fix: \n\nDetails");
        apply(
            Action::ChooseRow("history-9".to_owned()),
            session,
            &mut state,
            0,
            0,
            &mut out,
        );
        apply(
            Action::ChooseRow("template-9".to_owned()),
            session,
            &mut state,
            0,
            0,
            &mut out,
        );
        assert_eq!(
            state.message, "Fix: \n\nDetails",
            "a row that is gone changes nothing"
        );
        assert!(out.is_empty());
    }

    /// Spec (`setHistory([text, ...history.filter((entry) => entry !== text)].slice(0, HISTORY_LIMIT))`): a commit that worked stores
    /// the text that was sent in front of the earlier messages, whatever the box holds by then.
    #[test]
    fn a_commit_that_worked_stores_the_text_that_was_sent() {
        let state = CommitDialogState {
            message: "typed afterwards".to_owned(),
            sent: "Sent".to_owned(),
            history: vec!["Old".to_owned(), "Sent".to_owned()],
            ..CommitDialogState::default()
        };
        assert_eq!(
            history_intent(&state),
            Intent::Run {
                id: "uiPrefs.set".to_owned(),
                params: serde_json::json!({ "key": "commit.messageHistory", "value": ["Sent", "Old"] }),
                repo: None,
            }
        );
    }

    /// The commit takes the text it sends from the box when it is asked for.
    #[test]
    fn asking_for_a_commit_notes_the_text_that_is_sent() {
        let session = SessionId(3);
        let mut state = CommitDialogState {
            message: "Fix it".to_owned(),
            ..CommitDialogState::default()
        };
        let mut out = Vec::new();
        apply(Action::Commit, session, &mut state, 1, 0, &mut out);
        assert_eq!(state.sent, "Fix it");
        state.message = "typed while git works".to_owned();
        assert_eq!(state.sent, "Fix it");
    }

    /// Spec (`unstagedMenu` "Reset changes…"): throwing changes away asks first, in the original's words with the number of files; its yes
    /// is the confirmed discard of those paths; nothing selected is nothing to ask.
    #[test]
    fn resetting_files_asks_before_it_discards() {
        let mut out = Vec::new();
        let mut state = CommitDialogState::default();
        let question = apply(
            Action::ResetFiles(vec!["a.ts".to_owned(), "b/c.ts".to_owned()]),
            SessionId(3),
            &mut state,
            0,
            0,
            &mut out,
        )
        .expect("it asks");
        assert!(out.is_empty(), "nothing is discarded before the yes");
        assert_eq!(question.question, "Discard changes to 2 files?");
        assert_eq!(
            question.message,
            "The changes are thrown away. This cannot be undone."
        );
        assert_eq!(
            (question.ok_label.as_str(), question.danger),
            ("Discard Changes", true)
        );
        assert_eq!(
            question.asking,
            Asking::Always,
            "no setting turns this question off"
        );
        assert_eq!(
            question.on_ok,
            vec![Intent::Run {
                id: "commit.discardChanges".to_owned(),
                params: serde_json::json!({ "paths": ["a.ts", "b/c.ts"], "confirmed": true }),
                repo: Some(3),
            }]
        );
        let one = apply(
            Action::ResetFiles(vec!["a.ts".to_owned()]),
            SessionId(3),
            &mut state,
            0,
            0,
            &mut out,
        )
        .expect("it asks");
        assert_eq!(one.question, "Discard changes to 1 file?");
        assert!(apply(
            Action::ResetFiles(Vec::new()),
            SessionId(3),
            &mut state,
            0,
            0,
            &mut out
        )
        .is_none());
        assert!(out.is_empty());
    }

    /// Spec ("Add to .gitignore", "Assume unchanged"): the names go to core's append and to `assumeUnchanged` with `true`, in one request.
    #[test]
    fn ignoring_and_assuming_unchanged_send_the_names() {
        let names = vec!["a.log".to_owned(), "src/b.log".to_owned()];
        let mut out = Vec::new();
        let mut state = CommitDialogState::default();
        assert!(apply(
            Action::IgnoreFiles(names.clone()),
            SessionId(3),
            &mut state,
            0,
            0,
            &mut out
        )
        .is_none());
        assert!(apply(
            Action::AssumeFiles(names),
            SessionId(3),
            &mut state,
            0,
            0,
            &mut out
        )
        .is_none());
        assert!(apply(
            Action::IgnoreFiles(Vec::new()),
            SessionId(3),
            &mut state,
            0,
            0,
            &mut out
        )
        .is_none());
        assert_eq!(
            out,
            vec![
                Intent::Run {
                    id: "repoTools.write".to_owned(),
                    params: serde_json::json!({ "request": { "kind": "appendIgnore", "names": ["a.log", "src/b.log"] } }),
                    repo: Some(3),
                },
                Intent::Run {
                    id: "commit.assumeUnchanged".to_owned(),
                    params: serde_json::json!({ "paths": ["a.log", "src/b.log"], "value": true }),
                    repo: Some(3),
                },
            ]
        );
    }

    /// A right click opens the menu of its list under the pointer, and opens it again at the new place (it does not toggle).
    #[test]
    fn a_right_click_opens_the_menu_where_the_pointer_is() {
        let first = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::ZERO);
        let second = Rect::from_min_size(Pos2::new(40.0, 60.0), Vec2::ZERO);
        let mut state = CommitDialogState::default();
        let mut out = Vec::new();
        apply(
            Action::OpenContext(0, first),
            SessionId(3),
            &mut state,
            0,
            0,
            &mut out,
        );
        assert_eq!(state.menu, Some((Menu::Context(0), first)));
        apply(
            Action::OpenContext(0, second),
            SessionId(3),
            &mut state,
            0,
            0,
            &mut out,
        );
        assert_eq!(state.menu, Some((Menu::Context(0), second)));
    }

    /// Spec (`usePersistedState("<persistKey>.groupBy")`, `("<persistKey>.dense")`): a row of a list's "Group files" menu is stored under
    /// that list's own keys (`commit.unstaged.*`, `commit.staged.*`), as plain values, and the menu closes; a row that is not part of
    /// the menu stores nothing.
    #[test]
    fn a_row_of_the_group_menu_is_stored_under_the_lists_own_keys() {
        let anchor = Rect::from_min_size(Pos2::ZERO, Vec2::splat(10.0));
        let choose = |which: usize, id: &str| {
            let mut state = CommitDialogState {
                menu: Some((Menu::Group(which), anchor)),
                ..CommitDialogState::default()
            };
            let mut out = Vec::new();
            apply(
                Action::ChooseRow(id.to_owned()),
                SessionId(3),
                &mut state,
                0,
                0,
                &mut out,
            );
            assert!(state.menu.is_none(), "the menu closes");
            out
        };
        let set = |key: &str, value: serde_json::Value| Intent::Run {
            id: "uiPrefs.set".to_owned(),
            params: serde_json::json!({ "key": key, "value": value }),
            repo: None,
        };
        assert_eq!(
            choose(1, "extension-tree"),
            [set("commit.staged.groupBy", serde_json::json!("extension-tree"))]
        );
        assert_eq!(
            choose(0, "dense"),
            [set("commit.unstaged.dense", serde_json::json!(false))],
            "dense is on by default, so the row turns it off"
        );
        assert_eq!(choose(0, "history-0"), Vec::<Intent>::new());
    }

    /// Spec (`commitNow(false, true)`, the Amend shortcut): it amends although Amend is not ticked. With a message typed, that message is
    /// sent as an amend after the question "Amend the last commit?"; the box and the tick stay as they were.
    #[test]
    fn the_amend_shortcut_amends_with_the_typed_message() {
        let session = SessionId(3);
        let mut state = CommitDialogState {
            message: "Better words".to_owned(),
            ..CommitDialogState::default()
        };
        let mut out = Vec::new();
        let question =
            apply(Action::ForceAmend, session, &mut state, 0, 0, &mut out).expect("an amend asks first");
        assert!(out.is_empty(), "nothing goes to git before the yes");
        assert_eq!(question.asking, Asking::Amend);
        assert_eq!(
            question.on_ok,
            vec![Intent::Run {
                id: "commit.create".to_owned(),
                params: serde_json::json!({ "message": "Better words", "amend": true }),
                repo: Some(3),
            }]
        );
        assert!(!state.amend, "the tick is not changed");
        assert_eq!(state.message, "Better words");
        // While Amend is ticked the shortcut is the Commit button.
        let mut ticked = CommitDialogState {
            message: "Words".to_owned(),
            amend: true,
            reset_author: true,
            ..CommitDialogState::default()
        };
        let question =
            apply(Action::ForceAmend, session, &mut ticked, 0, 0, &mut out).expect("an amend asks first");
        assert_eq!(
            question.on_ok,
            vec![Intent::Run {
                id: "commit.create".to_owned(),
                params: serde_json::json!({ "message": "Words", "amend": true, "resetAuthor": true }),
                repo: Some(3),
            }]
        );
    }

    /// Spec (`if (forceAmend && !amend && text.trim().length === 0) text = await loadHeadMessage()`): with an empty box and no tick the
    /// shortcut first fetches the last commit's message; that text (not the box, which stays empty) is what the amend sends; a
    /// repository without a commit leaves nothing to send and the strip says so.
    #[test]
    fn the_amend_shortcut_with_an_empty_box_amends_with_the_last_message() {
        let session = SessionId(3);
        let mut state = CommitDialogState::default();
        let mut out = Vec::new();
        assert!(apply(Action::ForceAmend, session, &mut state, 0, 0, &mut out).is_none());
        assert_eq!(
            out,
            vec![Intent::Run {
                id: "commit.readHeadMessage".to_owned(),
                params: serde_json::Value::Null,
                repo: Some(3),
            }]
        );
        assert!(state.pending.is_none(), "no commit before the answer");
        // Not arrived: it keeps waiting; arrived: the text is handed over once.
        assert_eq!(take_forced_head(&mut state, None), None);
        assert_eq!(
            take_forced_head(&mut state, Some(Some("Old message"))),
            Some("Old message".to_owned())
        );
        assert_eq!(
            take_forced_head(&mut state, Some(Some("Old message"))),
            None,
            "only once"
        );
        out.clear();
        let question = apply(
            Action::ForceAmendWith("Old message".to_owned()),
            session,
            &mut state,
            0,
            0,
            &mut out,
        )
        .expect("an amend asks first");
        assert_eq!(
            question.on_ok,
            vec![Intent::Run {
                id: "commit.create".to_owned(),
                params: serde_json::json!({ "message": "Old message", "amend": true }),
                repo: Some(3),
            }]
        );
        assert_eq!(state.message, "", "the box was never filled");
        // No commit to read: nothing to send.
        let mut bare = CommitDialogState::default();
        out.clear();
        assert!(apply(
            Action::ForceAmendWith(String::new()),
            session,
            &mut bare,
            0,
            0,
            &mut out
        )
        .is_none());
        assert_eq!(bare.error.as_deref(), Some("Please enter a commit message."));
        assert!(out.is_empty());
    }

    /// A commit or a reset that is already on its way blocks the shortcut as it blocks the button.
    #[test]
    fn the_amend_shortcut_waits_for_a_commit_that_is_running() {
        let session = SessionId(3);
        let mut state = CommitDialogState {
            message: "Words".to_owned(),
            pending: Some(PendingCommit {
                after: 0,
                push: false,
                confirming: false,
            }),
            ..CommitDialogState::default()
        };
        let mut out = Vec::new();
        assert!(apply(Action::ForceAmend, session, &mut state, 0, 0, &mut out).is_none());
        assert!(out.is_empty());
        assert!(!state.forcing);
    }

    /// Spec (`promptGpgKey`, `promptAuthor`): "Sign with specific GPG…" asks "GPG key" / "Key id" holding the stored key, "Set author…"
    /// asks "Author" with the long label holding the stored author; OK stores the answer (the key also switches the signing to
    /// "specific"), Cancel changes nothing and stores nothing. By itself the row's choice changes no option.
    #[test]
    fn the_rows_that_ask_for_text_open_a_prompt_and_its_answer_is_stored() {
        let session = SessionId(3);
        let mut state = CommitDialogState::default();
        state.options.gpg_key = "OLD".to_owned();
        state.options.author = "Ann <ann@x.org>".to_owned();
        let mut prompt = PromptState::default();
        let mut out = Vec::new();
        // 1. The first row: its title, label and what the box holds.
        ask_option(Choice::AskGpgKey, &state.options, &mut prompt);
        assert!(prompt.is_open());
        assert_eq!(prompt.value(), Some("OLD"));
        let asked = prompt
            .asking()
            .map(|p| (p.title.as_str(), p.label.as_str(), p.ok_label.as_str()));
        assert_eq!(asked, Some(("GPG key", "Key id", "OK")));
        // Typed and confirmed: the mode is "specific" with that key, and the options are stored.
        prompt.set_value("ABCD");
        prompt.finish(Ended::Ok);
        take_option_answers(&mut state, &mut prompt, &mut out);
        assert_eq!(
            (state.options.gpg, state.options.gpg_key.as_str()),
            (GpgMode::Key, "ABCD")
        );
        assert_eq!(
            out,
            vec![Intent::Run {
                id: "uiPrefs.set".to_owned(),
                params: serde_json::json!({ "key": "commit.options", "value": state.options.to_pref() }),
                repo: None,
            }]
        );
        // 2. The second row: the author, as stored; a cancel keeps the old one and stores nothing.
        out.clear();
        ask_option(Choice::AskAuthor, &state.options, &mut prompt);
        assert_eq!(prompt.value(), Some("Ann <ann@x.org>"));
        let asked = prompt.asking().map(|p| (p.title.as_str(), p.label.as_str()));
        assert_eq!(
            asked,
            Some((
                "Author",
                "Author (format: \"name <mail>\"), empty to use the configured identity"
            ))
        );
        prompt.set_value("Bob <bob@x.org>");
        prompt.finish(Ended::Cancel);
        take_option_answers(&mut state, &mut prompt, &mut out);
        assert_eq!(state.options.author, "Ann <ann@x.org>");
        assert!(out.is_empty());
        // Confirmed: kept, and stored.
        ask_option(Choice::AskAuthor, &state.options, &mut prompt);
        prompt.set_value("Bob <bob@x.org>");
        prompt.finish(Ended::Ok);
        take_option_answers(&mut state, &mut prompt, &mut out);
        assert_eq!(state.options.author, "Bob <bob@x.org>");
        assert_eq!(out.len(), 1);
        // 3. Chosen by `apply` (which has no prompt to open) the two rows change and store nothing.
        out.clear();
        let before = state.options.clone();
        for id in ["gpg-key", "author"] {
            apply(
                Action::ChooseRow(id.to_owned()),
                session,
                &mut state,
                0,
                0,
                &mut out,
            );
        }
        assert_eq!(state.options, before);
        assert!(out.is_empty());
    }

    /// Spec (`commitNow`): the options travel with the commit: `signOff`, `noVerify`, the author and the signing choice.
    #[test]
    fn a_commit_carries_the_options() {
        let session = SessionId(3);
        let mut state = CommitDialogState {
            message: "Fix it".to_owned(),
            options: CommitOptions {
                sign_off: true,
                no_verify: true,
                author: "A <a@x.org>".to_owned(),
                gpg: GpgMode::None,
                ..CommitOptions::default()
            },
            ..CommitDialogState::default()
        };
        let mut out = Vec::new();
        apply(Action::Commit, session, &mut state, 1, 0, &mut out);
        assert_eq!(
            out,
            vec![Intent::Run {
                id: "commit.create".to_owned(),
                params: serde_json::json!({
                    "message": "Fix it", "signOff": true, "noVerify": true, "author": "A <a@x.org>", "gpgSign": false
                }),
                repo: Some(3),
            }]
        );
    }

    /// Spec (`resetAll`): Reset all changes runs nothing by itself; it asks "Discard all uncommitted changes?" in the original's words,
    /// and only a yes sends the hard reset, confirmed (core refuses an unconfirmed hard reset). The destructive wording and the
    /// "Discard Changes" button come with it.
    #[test]
    fn reset_all_asks_before_it_discards() {
        let mut state = CommitDialogState::default();
        let mut out = Vec::new();
        let asked = apply(Action::ResetAll, SessionId(3), &mut state, 0, 0, &mut out)
            .expect("Reset all asks a question");
        assert!(out.is_empty(), "nothing runs before the answer");
        assert_eq!(asked.question, "Discard all uncommitted changes?");
        assert_eq!(
            asked.message,
            "Every change in the working tree, staged or not, is thrown away. This cannot be undone."
        );
        assert_eq!(
            (asked.ok_label.as_str(), asked.cancel_label.as_str()),
            ("Discard Changes", "Cancel")
        );
        assert!(asked.danger);
        assert_eq!(asked.asking, Asking::ResetHard);
        assert_eq!(
            asked.on_ok,
            vec![Intent::Run {
                id: "resetClean.reset".to_owned(),
                params: serde_json::json!({ "mode": "hard", "confirmed": true }),
                repo: Some(3),
            }]
        );
    }

    /// Spec (`commit(andPush)`): Commit & push is the same commit with the push to follow.
    #[test]
    fn commit_and_push_asks_for_the_same_commit_and_remembers_the_push() {
        let mut state = CommitDialogState {
            message: "Fix it".to_owned(),
            ..CommitDialogState::default()
        };
        let mut out = Vec::new();
        apply(Action::CommitAndPush, SessionId(3), &mut state, 1, 4, &mut out);
        assert_eq!(
            out,
            vec![Intent::Run {
                id: "commit.create".to_owned(),
                params: serde_json::json!({ "message": "Fix it" }),
                repo: Some(3),
            }]
        );
        assert_eq!(
            state.pending,
            Some(PendingCommit {
                after: 4,
                push: true,
                confirming: false
            })
        );
    }

    /// Spec (`stagePaths`): Stage and Unstage send their paths to the repository's session; with none selected they send nothing.
    #[test]
    fn stage_and_unstage_send_their_paths() {
        let session = SessionId(3);
        let mut state = CommitDialogState::default();
        let mut out = Vec::new();
        apply(Action::Stage(vec![]), session, &mut state, 0, 0, &mut out);
        assert!(out.is_empty());
        apply(
            Action::Stage(vec!["a".to_owned(), "b/c".to_owned()]),
            session,
            &mut state,
            0,
            0,
            &mut out,
        );
        apply(
            Action::Unstage(vec!["a".to_owned()]),
            session,
            &mut state,
            0,
            0,
            &mut out,
        );
        assert_eq!(
            out,
            vec![
                Intent::Run {
                    id: "commit.stageFiles".to_owned(),
                    params: serde_json::json!({ "paths": ["a", "b/c"] }),
                    repo: Some(3),
                },
                Intent::Run {
                    id: "commit.unstageFiles".to_owned(),
                    params: serde_json::json!({ "paths": ["a"] }),
                    repo: Some(3),
                },
            ]
        );
    }

    /// Spec (`FileStatusList`): selecting a file selects only it in its list; an untracked file's diff is asked for as a new file.
    #[test]
    fn selecting_a_file_shows_its_diff() {
        let mut state = CommitDialogState::default();
        select_file(&mut state, 0, "w:notes.txt", "notes.txt", FileStatus::Untracked);
        assert_eq!(
            state.lists[0].selected,
            BTreeSet::from(["w:notes.txt".to_owned()])
        );
        assert_eq!(
            state.viewed,
            Some(Viewed {
                name: "notes.txt".to_owned(),
                staged: false,
                untracked: true
            })
        );
        select_file(&mut state, 1, "i:app.ts", "app.ts", FileStatus::Modified);
        assert_eq!(
            state.viewed.as_ref().map(|v| (v.staged, v.untracked)),
            Some((true, false))
        );
    }
    /// Spec (`applyLines`): a file of the unstaged list stages the patch, one of the staged list gives it back; the buttons wait until
    /// the operation ends, and what was ticked is cleared.
    #[test]
    fn lines_go_to_the_core_by_the_side_of_the_viewed_file() {
        let session = SessionId(4);
        let sent = |staged: bool| {
            let mut state = CommitDialogState {
                viewed: Some(Viewed {
                    name: "f.txt".to_owned(),
                    staged,
                    untracked: false,
                }),
                ..CommitDialogState::default()
            };
            state.picked.toggle(0, 1);
            let mut out = Vec::new();
            start_apply(&mut state, session, 7, "PATCH", &mut out);
            assert_eq!(state.applying, Some(7), "its own operation is a later one than 7");
            assert_eq!(state.picked, Picked::default());
            out
        };
        let intent = |action: &str| {
            vec![Intent::Run {
                id: "commit.lines".to_owned(),
                params: serde_json::json!({ "action": action, "patch": "PATCH" }),
                repo: Some(4),
            }]
        };
        assert_eq!(sent(false), intent("stage"));
        assert_eq!(sent(true), intent("unstage"));
    }

    /// Spec (`useEffect(() => setSelected(new Set()), [props.diffText])`): a patch that is another text starts with nothing ticked,
    /// the same text keeps what is ticked.
    #[test]
    fn a_new_patch_text_clears_the_ticks_and_the_same_one_keeps_them() {
        let patch = "diff --git a/f.txt b/f.txt\n--- a/f.txt\n+++ b/f.txt\n@@ -1,2 +1,2 @@\n-a\n+b\n c\n";
        let viewed = Viewed {
            name: "f.txt".to_owned(),
            staged: false,
            untracked: false,
        };
        let mut state = CommitDialogState::default();
        let ctx = egui::Context::default();
        gx_ui_kit::fonts::install(&ctx);
        let shown = |state: &mut CommitDialogState, text: &str| {
            let d = Design::of(false);
            let mut ticks = None;
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let body = ui.max_rect();
                    ticks = Some(draw_patch(ui, &d, body, state, &viewed, text));
                });
            });
            ticks
        };
        shown(&mut state, patch);
        state.picked.toggle(0, 1);
        shown(&mut state, patch);
        assert_eq!(state.picked.count(), 1, "the same text keeps the tick");
        shown(&mut state, &patch.replace("+b", "+B"));
        assert_eq!(state.picked.count(), 0, "another text starts with nothing ticked");
    }
}
