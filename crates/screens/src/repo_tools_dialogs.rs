//! Three small repository dialogs (`dialogs/repo-tools-dialogs.tsx`): "Add files" (`AddFilesDialog`), the editor of git's own text files
//! (`EditRepoFileDialog`) and "Add file(s) to .gitignore" (`AddToGitIgnoreDialog`).
//!
//! Not built: the editor's resize corner and its movable divider (the help column keeps its default 260 px). Different on purpose: a file
//! that exists but cannot be read shows why and cannot be saved, where the original shows it empty and lets Save replace it.

use egui::{Context, FontId, Pos2, Rect, Ui, Vec2};
use gx_feature_repo_tools::RepoToolsState;
use gx_feature_status::StatusState;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice, text_area_mono, text_box, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::Tone;
use gx_ui_kit::widgets::sheet::{keep_enter, show_sheet, FooterButton, SheetOutcome, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::operation_dialog::{error_box, Ended, Run, BODY_GAP, CAPTION_FONT, CAPTION_GAP, CAPTION_LINE};
use crate::tool_panel::{show_tool, Act, Tool};
use crate::Intent;

/// The sheet's borders and 20 px sides.
const SIDES: f32 = 42.0;
/// One line of the monospace output and of the preview list.
const LINE: f32 = 18.0;

fn run_on(session: SessionId, id: &str, params: Value) -> Intent {
    Intent::Run {
        id: id.to_owned(),
        params,
        repo: Some(session.0),
    }
}

fn closed(outcome: &SheetOutcome) -> bool {
    outcome.escape || outcome.close || outcome.pressed.as_deref() == Some("dialog-cancel")
}

/// Cancel, an optional button at its left, and the OK button.
fn footer<'a>(extra: Option<(&'a str, &'a str, bool)>, ok: &'a str, can: bool) -> Vec<FooterButton<'a>> {
    let mut buttons = Vec::with_capacity(3);
    if let Some((label, test_id, enabled)) = extra {
        buttons.push(FooterButton {
            label,
            test_id,
            primary: false,
            enabled,
        });
    }
    buttons.push(FooterButton {
        label: "Cancel",
        test_id: "dialog-cancel",
        primary: false,
        enabled: true,
    });
    buttons.push(FooterButton {
        label: ok,
        test_id: "dialog-ok",
        primary: true,
        enabled: can,
    });
    buttons
}

fn sheet<'a>(
    test_id: &'a str,
    title: &'a str,
    icon: &'a str,
    width: f32,
    buttons: &'a [FooterButton<'a>],
) -> SheetSpec<'a> {
    SheetSpec {
        test_id,
        title,
        icon,
        tint: Tint::Accent,
        width,
        leading: None,
        buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: false,
    }
}

/// Text wrapped at `width` from `at`; returns its height. With an id it is a node of its own.
fn paragraph(ui: &mut Ui, at: Pos2, width: f32, text: &str, mono: bool, id: Option<&str>) -> f32 {
    let d = Design::of(ui.visuals().dark_mode);
    let font = if mono {
        FontId::monospace(12.0)
    } else {
        FontId::new(13.0, weight_family(400))
    };
    let galley = ui.painter().layout(
        text.to_owned(),
        font,
        if mono { d.label } else { d.label_2 },
        width,
    );
    let size = galley.size();
    ui.painter().galley(at, galley, d.label);
    if let Some(id) = id {
        let area = Rect::from_min_size(at, Vec2::new(width, size.y.max(1.0)));
        let node = ui.interact(area, ui.id().with(id), egui::Sense::hover());
        tag(ui.ctx(), &node, Some(id));
        name(ui.ctx(), &node, text);
    }
    size.y
}

/// The number of the last answer of `kind`, to tell the next one from it.
fn answered(view: &ReadView<'_>, session: SessionId, kind: &str) -> Option<u64> {
    view.session::<RepoToolsState>(session)?
        .answer(kind)
        .map(|answer| answer.seq)
}

/// The answer of `kind` that came after `before`.
fn fresh(
    view: &ReadView<'_>,
    session: SessionId,
    kind: &str,
    before: Option<u64>,
) -> Option<Result<Value, String>> {
    view.session::<RepoToolsState>(session)?
        .answer(kind)
        .filter(|answer| Some(answer.seq) != before)
        .map(|answer| answer.result.clone())
}

/// Sends "Delete index.lock"; the answer to wait for is the one after what this returns.
pub fn ask_delete_index_lock(view: &ReadView<'_>, session: SessionId, out: &mut Vec<Intent>) -> Option<u64> {
    let before = answered(view, session, "write");
    let request = json!({ "request": { "kind": "deleteIndexLock", "confirmed": true } });
    out.push(run_on(session, "repoTools.write", request));
    before
}

/// The notice for its answer, once.
pub fn index_lock_answer(
    view: &ReadView<'_>,
    session: SessionId,
    waiting: &mut Option<Option<u64>>,
) -> Option<(String, crate::toast::Tone)> {
    let answer = fresh(view, session, "write", (*waiting)?)?;
    *waiting = None;
    Some(index_lock_notice(answer))
}

fn index_lock_notice(answer: Result<Value, String>) -> (String, crate::toast::Tone) {
    use crate::toast::Tone;
    match answer {
        Ok(Value::Bool(true)) => ("index.lock deleted".to_owned(), Tone::Info),
        Ok(_) => ("There is no index.lock file.".to_owned(), Tone::Info),
        Err(why) => (why, Tone::Error),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Add files
// ---------------------------------------------------------------------------------------------------------------

const ADD_WIDTH: f32 = 560.0;

/// The Add files dialog.
#[derive(Clone, Debug)]
pub struct AddFilesState {
    filter: String,
    force: bool,
    /// What the last "Show files" printed.
    output: String,
    /// The dry run and the real add, one at a time.
    showing: Run,
    adding: Run,
    error: Option<String>,
    opening: bool,
}

impl Default for AddFilesState {
    fn default() -> Self {
        Self {
            filter: ".".to_owned(),
            force: false,
            output: String::new(),
            showing: Run::default(),
            adding: Run::default(),
            error: None,
            opening: true,
        }
    }
}

/// `addFiles(filter, { force, dryRun })`.
pub fn add_params(filter: &str, force: bool, dry_run: bool) -> Value {
    json!({ "action": "addFiles", "pattern": filter, "options": { "force": force, "dryRun": dry_run } })
}

/// What "Show files" shows for git's answer.
pub fn dry_run_text(printed: &str) -> String {
    match printed.trim() {
        "" => "No files would be added.".to_owned(),
        text => text.to_owned(),
    }
}

/// Draws the dialog; `false` once it is done.
pub fn show_add_files(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    st: &mut AddFilesState,
    out: &mut Vec<Intent>,
) -> bool {
    // 1. What came back: the dry run's text (git's refusal reads the same way there), then the add itself.
    if let Some(ended) = st.showing.settle_finished(view, session) {
        st.output = dry_run_text(&format!("{}{}", ended.stdout, ended.stderr));
    }
    match st.adding.settle(view, session) {
        Some(Ended::Succeeded) => return false,
        Some(Ended::Failed(words)) => st.error = Some(words),
        None => {}
    }
    let busy = st.showing.is_busy() || st.adding.is_busy();
    let can = !busy && !st.filter.trim().is_empty();
    let buttons = footer(Some(("Show files", "add-files-show", can)), "Add files", can);
    let spec = sheet(
        "add-files-dialog",
        "Add files",
        "file-status-added",
        ADD_WIDTH,
        &buttons,
    );
    let outcome = show_sheet(ctx, &spec, |ui| draw_add_files(ui, st));
    if closed(&outcome) {
        return false;
    }
    // 2. Show files asks git without changing anything; Add files (or Enter) adds.
    let pressed = outcome.pressed.as_deref();
    if can && pressed == Some("add-files-show") {
        out.push(run_on(
            session,
            "repoTools.git",
            add_params(&st.filter, st.force, true),
        ));
        st.showing.start(view, session);
    } else if can && (pressed == Some("dialog-ok") || outcome.enter) {
        st.error = None;
        out.push(run_on(
            session,
            "repoTools.git",
            add_params(&st.filter, st.force, false),
        ));
        st.adding.start(view, session);
    }
    if busy {
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
    true
}

fn draw_add_files(ui: &mut Ui, st: &mut AddFilesState) {
    let d = Design::of(ui.visuals().dark_mode);
    let width = ADD_WIDTH - SIDES;
    let o = ui.cursor().min;
    // 1. The caption and the filter box, which has the keyboard when the dialog opens.
    ui.painter().text(
        Pos2::new(o.x, o.y + CAPTION_LINE / 2.0),
        egui::Align2::LEFT_CENTER,
        "Filter",
        FontId::new(CAPTION_FONT, weight_family(400)),
        d.label_2,
    );
    let mut y = CAPTION_LINE + CAPTION_GAP;
    let filter = text_box(
        ui,
        Rect::from_min_size(Pos2::new(o.x, o.y + y), Vec2::new(width, FIELD_HEIGHT)),
        &mut st.filter,
        true,
        Some("add-files-filter"),
    );
    if std::mem::take(&mut st.opening) {
        filter.request_focus();
    }
    y += FIELD_HEIGHT + BODY_GAP;
    // 2. Force, then what the dry run printed.
    if choice(
        ui,
        Pos2::new(o.x, o.y + y),
        "Force",
        st.force,
        false,
        "add-files-force",
    )
    .clicked()
    {
        st.force = !st.force;
    }
    y += LINE + BODY_GAP;
    if !st.output.is_empty() {
        y += paragraph(
            ui,
            Pos2::new(o.x, o.y + y),
            width,
            &st.output,
            true,
            Some("add-files-output"),
        );
    }
    // The output's box has its padding even when it is empty (`add-files-output`, 12 px in `mac-light-changes-addfiles`).
    y += BODY_GAP;
    y += error_box(ui, Pos2::new(o.x, o.y + y), width, st.error.as_deref());
    ui.allocate_space(Vec2::new(width, y));
}

// ---------------------------------------------------------------------------------------------------------------
// Edit a repository file
// ---------------------------------------------------------------------------------------------------------------

const EDIT_SIZE: Vec2 = Vec2::new(860.0, 560.0);
/// The help column's default width and the splitter before it.
const HELP_WIDTH: f32 = 260.0;
const HELP_PAD: f32 = 6.0;

/// Git's own text files the editor opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepoFile {
    Gitignore,
    Exclude,
    Gitattributes,
    Mailmap,
    Config,
}

impl RepoFile {
    /// The menu's name of the file (`RepoFileName`).
    pub fn of(file: &str) -> Option<Self> {
        match file {
            ".gitignore" => Some(Self::Gitignore),
            "info/exclude" => Some(Self::Exclude),
            ".gitattributes" => Some(Self::Gitattributes),
            ".mailmap" => Some(Self::Mailmap),
            "config" => Some(Self::Config),
            _ => None,
        }
    }

    /// The name core reads and writes it by.
    fn key(self) -> &'static str {
        match self {
            Self::Gitignore => "gitignore",
            Self::Exclude => "exclude",
            Self::Gitattributes => "gitattributes",
            Self::Mailmap => "mailmap",
            Self::Config => "config",
        }
    }

    /// The title and the help text (`EDITOR_META`).
    fn meta(self) -> (&'static str, &'static str) {
        match self {
            Self::Gitignore => ("Edit .gitignore", "Patterns of files git should not track, one per line. `#` starts a comment; a trailing `/` matches directories; `!` negates a pattern."),
            Self::Exclude => ("Edit .git/info/exclude", "Like .gitignore, but local to this clone and never committed."),
            Self::Gitattributes => ("Edit .gitattributes", "Per-path attributes such as `*.png binary`, `*.sh text eol=lf` or `*.md diff=markdown`."),
            Self::Mailmap => ("Edit .mailmap", "Maps author names and e-mail addresses to canonical ones: `Proper Name <proper@email> <commit@email>`."),
            Self::Config => ("Edit local .git/config", "This repository's own git configuration (INI format). A syntax error can make git refuse to run in this repository."),
        }
    }

    fn takes_ignores(self) -> bool {
        matches!(self, Self::Gitignore | Self::Exclude)
    }
}

const DEFAULT_IGNORES: [&str; 9] = [
    "*.log",
    "*.tmp",
    ".DS_Store",
    "Thumbs.db",
    "node_modules/",
    "bin/",
    "obj/",
    "*.user",
    ".vs/",
];

/// "Add default ignores": the ones that are not there yet, after the text.
pub fn with_default_ignores(text: &str) -> String {
    let missing: Vec<&str> = DEFAULT_IGNORES
        .into_iter()
        .filter(|pattern| !text.lines().any(|line| line.trim() == *pattern))
        .collect();
    if missing.is_empty() {
        return text.to_owned();
    }
    let separator = if text.is_empty() || text.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    format!("{text}{separator}{}\n", missing.join("\n"))
}

/// The editor.
#[derive(Clone, Debug)]
pub struct EditFileState {
    file: RepoFile,
    text: String,
    /// What the file held; `None` until it was read, and Save waits for it.
    original: Option<String>,
    /// The read that was asked for: the answer number before it.
    reading: Option<Option<u64>>,
    saving: Option<Option<u64>>,
    error: Option<String>,
}

impl EditFileState {
    pub fn new(file: RepoFile) -> Self {
        Self {
            file,
            text: String::new(),
            original: None,
            reading: None,
            saving: None,
            error: None,
        }
    }

    /// Save is on once the file was read and its text differs from what was read.
    fn can_save(&self) -> bool {
        self.saving.is_none()
            && self
                .original
                .as_ref()
                .is_some_and(|original| *original != self.text)
    }
}

/// Draws the editor; `false` once it is done.
pub fn show_edit_file(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    st: &mut EditFileState,
    out: &mut Vec<Intent>,
) -> bool {
    // 1. The file is read when the dialog opens.
    match st.reading {
        None => {
            st.reading = Some(answered(view, session, "repoFile"));
            let request = json!({ "request": { "kind": "repoFile", "file": st.file.key() } });
            out.push(run_on(session, "repoTools.read", request));
        }
        Some(before) if st.original.is_none() && st.error.is_none() => {
            match fresh(view, session, "repoFile", before) {
                Some(Ok(text)) => {
                    st.text = text.as_str().unwrap_or_default().to_owned();
                    st.original = Some(st.text.clone());
                }
                Some(Err(why)) => st.error = Some(why),
                None => ctx.request_repaint_after(std::time::Duration::from_millis(50)),
            }
        }
        Some(_) => {}
    }
    // 2. A write that worked closes the dialog; one that did not keeps the text.
    if let Some(before) = st.saving {
        match fresh(view, session, "write", before) {
            Some(Ok(_)) => return false,
            Some(Err(why)) => {
                st.saving = None;
                st.error = Some(why);
            }
            None => ctx.request_repaint_after(std::time::Duration::from_millis(50)),
        }
    }
    let can = st.can_save();
    let mut right = Vec::with_capacity(3);
    if st.file.takes_ignores() {
        let label = "Add default ignores";
        right.push(Act::new(
            label,
            "repo-file-defaults",
            Tone::Default,
            st.original.is_some(),
        ));
    }
    right.push(Act::new("Cancel", "dialog-cancel", Tone::Default, true));
    right.push(Act::new("Save", "dialog-ok", Tone::Primary, can));
    let tool = Tool {
        test_id: "edit-repo-file-dialog",
        title: st.file.meta().0,
        icon: "file-pen",
        size: EDIT_SIZE,
        left: &[],
        right: &right,
    };
    let mut typing = false;
    let outcome = show_tool(
        ctx,
        &tool,
        |ui, area| draw_edit_file(ui, area, st, &mut typing),
        |_, _| {},
    );
    keep_enter(ctx, "edit-repo-file-dialog", typing);
    if outcome.dismissed {
        return false;
    }
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("repo-file-defaults") && st.original.is_some() {
        st.text = with_default_ignores(&st.text);
    }
    if can && pressed == Some("dialog-ok") {
        st.error = None;
        st.saving = Some(answered(view, session, "write"));
        let request = json!({ "request": { "kind": "repoFile", "file": st.file.key(), "content": st.text } });
        out.push(run_on(session, "repoTools.write", request));
    }
    true
}

fn draw_edit_file(ui: &mut Ui, area: Rect, st: &mut EditFileState, typing: &mut bool) {
    // 1. The text, or what is being waited for.
    let editor = Rect::from_min_max(area.min, Pos2::new(area.max.x - HELP_WIDTH - 1.0, area.max.y));
    if st.original.is_some() {
        let text = text_area_mono(ui, editor, &mut st.text, true, Some("repo-file-text"));
        let title = format!("Edit {}", st.file.key());
        gx_ui_kit::widgets::a11y::speak(ui.ctx(), &text, egui::accesskit::Role::MultilineTextInput, &title);
        *typing = text.has_focus();
    } else if st.error.is_none() {
        paragraph(
            ui,
            editor.min,
            editor.width(),
            "Reading file…",
            false,
            Some("repo-file-loading"),
        );
    }
    // 2. The help beside it, and what went wrong under the help.
    let help = Pos2::new(editor.right() + 1.0 + HELP_PAD, area.min.y + 10.0);
    let wide = HELP_WIDTH - 2.0 * HELP_PAD;
    let used = paragraph(ui, help, wide, st.file.meta().1, false, Some("repo-file-help"));
    let error = Pos2::new(help.x, help.y + used + BODY_GAP);
    error_box(ui, error, wide, st.error.as_deref());
}

// ---------------------------------------------------------------------------------------------------------------
// Add to .gitignore
// ---------------------------------------------------------------------------------------------------------------

const IGNORE_WIDTH: f32 = 600.0;
/// Four rows of the monospace box.
const PATTERN_HEIGHT: f32 = 4.0 * 13.0 * 1.4 + 12.0;
/// The preview shows this many names at once and scrolls the rest.
const PREVIEW_ROWS: f32 = 8.0;

/// A `.gitignore` line as a regular expression, enough for the live preview (`globToRegExp`).
pub fn glob_to_regex(glob: &str) -> Option<regex::Regex> {
    let (start, glob) = match glob.strip_prefix('/') {
        Some(rest) => ("^", rest),
        None => ("(^|/)", glob),
    };
    // A trailing slash is the folder and everything in it.
    let (glob, end) = match glob.strip_suffix('/') {
        Some(folder) => (folder, "(/.*)?$"),
        None => (glob, "$"),
    };
    let body = glob
        .split("**")
        .map(|part| {
            part.chars()
                .map(|c| match c {
                    '*' => "[^/]*".to_owned(),
                    '?' => "[^/]".to_owned(),
                    other => regex::escape(&other.to_string()),
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(".*");
    regex::Regex::new(&format!("{start}{body}{end}")).ok()
}

/// The lines of the box that are patterns: trimmed, without blanks and comments.
fn patterns(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
}

/// The changed files the patterns in `text` match.
pub fn preview<'a>(text: &str, files: &[&'a str]) -> Vec<&'a str> {
    let all: Vec<_> = patterns(text).filter_map(glob_to_regex).collect();
    files
        .iter()
        .copied()
        .filter(|file| all.iter().any(|pattern| pattern.is_match(file)))
        .collect()
}

/// What goes to core: the box without its outer blanks, one line each (a blank line in the middle adds nothing to the file).
pub fn ignore_params(text: &str) -> Value {
    let names: Vec<&str> = text
        .trim()
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    json!({ "request": { "kind": "appendIgnore", "names": names } })
}

/// The ignore dialog.
#[derive(Clone, Debug)]
pub struct IgnoreState {
    pattern: String,
    saving: Option<Option<u64>>,
    error: Option<String>,
}

impl IgnoreState {
    /// Starts with the names of the files it was opened for.
    pub fn new(paths: &[String]) -> Self {
        Self {
            pattern: paths.join("\n"),
            saving: None,
            error: None,
        }
    }
}

/// Draws the dialog; `false` once it is done.
pub fn show_ignore(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    st: &mut IgnoreState,
    out: &mut Vec<Intent>,
) -> bool {
    if let Some(before) = st.saving {
        match fresh(view, session, "write", before) {
            Some(Ok(_)) => return false,
            Some(Err(why)) => {
                st.saving = None;
                st.error = Some(why);
            }
            None => ctx.request_repaint_after(std::time::Duration::from_millis(50)),
        }
    }
    let can = st.saving.is_none() && !st.pattern.trim().is_empty();
    let buttons = footer(None, "Ignore", can);
    let spec = sheet(
        "add-to-gitignore-dialog",
        "Add file(s) to .gitignore",
        "eye-off",
        IGNORE_WIDTH,
        &buttons,
    );
    let files: Vec<&str> = view
        .session::<StatusState>(session)
        .and_then(StatusState::snapshot)
        .map(|status| status.files.iter().map(|file| file.name.as_str()).collect())
        .unwrap_or_default();
    let mut typing = false;
    let outcome = show_sheet(ctx, &spec, |ui| draw_ignore(ui, st, &files, &mut typing));
    keep_enter(ctx, "add-to-gitignore-dialog", typing);
    if closed(&outcome) {
        return false;
    }
    if can && outcome.pressed.as_deref() == Some("dialog-ok") {
        st.error = None;
        st.saving = Some(answered(view, session, "write"));
        out.push(run_on(session, "repoTools.write", ignore_params(&st.pattern)));
    }
    true
}

fn draw_ignore(ui: &mut Ui, st: &mut IgnoreState, files: &[&str], typing: &mut bool) {
    let d = Design::of(ui.visuals().dark_mode);
    let width = IGNORE_WIDTH - SIDES;
    let o = ui.cursor().min;
    let mut y = paragraph(ui, o, width, "Enter a file pattern to ignore:", false, None) + BODY_GAP;
    let pattern_box = Rect::from_min_size(Pos2::new(o.x, o.y + y), Vec2::new(width, PATTERN_HEIGHT));
    *typing = text_area_mono(ui, pattern_box, &mut st.pattern, true, Some("ignore-pattern")).has_focus();
    y += PATTERN_HEIGHT + BODY_GAP;
    // The preview: the changed files these patterns would hide.
    ui.painter().text(
        Pos2::new(o.x, o.y + y),
        egui::Align2::LEFT_TOP,
        "Preview",
        FontId::new(13.0, weight_family(600)),
        d.label,
    );
    y += LINE + 4.0;
    let list = Rect::from_min_size(Pos2::new(o.x, o.y + y), Vec2::new(width, PREVIEW_ROWS * LINE));
    let matches = preview(&st.pattern, files);
    if matches.is_empty() {
        let nothing = "No existing files match that pattern.";
        paragraph(ui, list.min, width, nothing, false, Some("ignore-preview-empty"));
    } else {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
        egui::ScrollArea::vertical()
            .id_salt("ignore-preview")
            .auto_shrink([false, false])
            .show_rows(&mut child, LINE, matches.len(), |ui, rows| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for file in &matches[rows] {
                    let font = FontId::new(13.0, weight_family(400));
                    let label =
                        egui::Label::new(egui::RichText::new(*file).font(font).color(d.label)).truncate();
                    let row = ui.add_sized(Vec2::new(width, LINE), label);
                    tag(ui.ctx(), &row, Some("ignore-preview-row"));
                    name(ui.ctx(), &row, file);
                }
            });
    }
    y += PREVIEW_ROWS * LINE;
    let error = error_box(ui, Pos2::new(o.x, o.y + y + BODY_GAP), width, st.error.as_deref());
    if error > 0.0 {
        y += BODY_GAP + error;
    }
    ui.allocate_space(Vec2::new(width, y));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dry_run_says_when_nothing_would_be_added() {
        assert_eq!(dry_run_text("\n"), "No files would be added.");
        assert_eq!(dry_run_text("add 'a.txt'\n"), "add 'a.txt'");
        assert_eq!(
            add_params(".", true, false),
            json!({ "action": "addFiles", "pattern": ".", "options": { "force": true, "dryRun": false } })
        );
    }

    #[test]
    fn default_ignores_are_added_once_and_on_lines_of_their_own() {
        let all = with_default_ignores("");
        assert!(all.starts_with("*.log\n*.tmp\n") && all.ends_with(".vs/\n"));
        assert_eq!(with_default_ignores(&all), all);
        let kept = with_default_ignores("mine\n *.log ");
        assert!(kept.starts_with("mine\n *.log \n*.tmp\n"));
        assert_eq!(kept.matches("*.log").count(), 1);
    }

    #[test]
    fn save_waits_for_the_file_and_for_a_change() {
        let mut st = EditFileState::new(RepoFile::Config);
        st.text = "typed".into();
        assert!(!st.can_save());
        st.original = Some("typed".into());
        assert!(!st.can_save());
        st.text.push('!');
        assert!(st.can_save());
    }

    #[test]
    fn the_preview_matches_as_the_original_translates_patterns() {
        let files = ["a.log", "sub/b.log", "build/x/y.o", "abuild", "one?.txt"];
        assert_eq!(preview("*.log", &files), ["a.log", "sub/b.log"]);
        assert_eq!(preview("/*.log", &files), ["a.log"]);
        assert_eq!(preview("build/", &files), ["build/x/y.o"]);
        assert_eq!(preview("build/**", &files), ["build/x/y.o"]);
        assert_eq!(preview("# *.log\n\n  one?.txt", &files), ["one?.txt"]);
        assert!(preview("a.lo", &files).is_empty());
    }

    #[test]
    fn the_box_is_sent_line_by_line_without_blank_ones() {
        assert_eq!(
            ignore_params("\n a.txt\n\nb/\n"),
            json!({ "request": { "kind": "appendIgnore", "names": ["a.txt", "b/"] } })
        );
    }
}
