//! "Open local repository" (spec: `dialogs/repo-tools-dialogs.tsx` `OpenDirectoryDialog`, 640 px): a Directory box with "Go up" and
//! "Browse…", suggestions from the recent repositories, Open / Cancel; Enter opens. It is what the Dashboard's "Open Repository…",
//! "Locate…" and the left panel's "Open another repo…" open; ⌘O and the Open menu command go straight to the system folder picker on
//! macOS and open this dialog elsewhere, as in the original. Git's answer to a folder that is no repository comes from the workspace, as before.
//!
//! Adaptation: the browser's suggestion popup (`<datalist>`) is a list of rows under the box.

use egui::{Align2, Context, FontId, Pos2, Rect, Sense, Ui, Vec2};
use gx_feature_recent::RecentState;
use gx_kernel::ReadView;
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{text_box, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{button_auto_width, native_button_at, Tone, TEXT_NUDGE_Y};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};

use crate::confirm_dialog::Keys;
use crate::submodules_dialog::action_spec;
use crate::{BrowseField, Intent};

/// `<Dialog width={640}>`.
const WIDTH: f32 = 640.0;
const BODY_WIDTH: f32 = WIDTH - 42.0;
/// `.ui-form-row { grid-template-columns: minmax(90px, max-content) 1fr; gap: 8px }`, `.ui-form-field { gap: 6px }`, 32 px buttons.
const LABEL_COLUMN: f32 = 90.0;
const LABEL_GAP: f32 = 8.0;
const FIELD_GAP: f32 = 6.0;
const ROW_HEIGHT: f32 = 32.0;
const FONT: f32 = 13.0;
/// The suggestions: rows of 24, at most six.
const SUGGESTION: f32 = 24.0;
const SHOWN: usize = 6;
const RECENT_LIMIT: usize = 100;

/// UI-only state of the dialog.
#[derive(Clone, Debug, Default)]
pub struct OpenDirectoryState {
    open: Option<Open>,
}

#[derive(Clone, Debug, Default)]
struct Open {
    directory: String,
    /// Opened by "Locate…": the answer, or giving up, goes back to the Dashboard.
    locate: bool,
    /// The box takes the keyboard once (`autoFocus`).
    focused_once: bool,
}

/// How the dialog ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ended {
    pub locate: bool,
    /// The folder to open; `None` = the person gave up.
    pub path: Option<String>,
}

impl OpenDirectoryState {
    pub fn ask(&mut self, locate: bool) {
        self.open = Some(Open {
            locate,
            ..Open::default()
        });
    }

    /// The folder "Browse…" picked goes into the box.
    pub fn deliver(&mut self, path: Option<String>) {
        if let (Some(open), Some(path)) = (self.open.as_mut(), path) {
            open.directory = path;
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
}

/// "Go up": the last part of the path goes, with the separators around it (`replace(/[\\/][^\\/]*[\\/]?$/, "")`).
pub fn go_up(directory: &str) -> String {
    let separator = |c: char| c == '/' || c == '\\';
    let trimmed = directory.strip_suffix(separator).unwrap_or(directory);
    match trimmed.rfind(separator) {
        Some(at) => trimmed[..at].to_owned(),
        None => directory.to_owned(),
    }
}

/// The recent folders offered for what is typed: those holding it (any case), not the one already typed in full, at most six.
pub fn suggestions<'a>(recent: &'a [String], typed: &str) -> Vec<&'a str> {
    let needle = typed.to_lowercase();
    recent
        .iter()
        .filter(|path| path.as_str() != typed && path.to_lowercase().contains(&needle))
        .take(SHOWN)
        .map(String::as_str)
        .collect()
}

/// What Open sends: the trimmed text, or nothing while the box is blank (the button is off).
pub fn to_open(directory: &str) -> Option<String> {
    let trimmed = directory.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Takes Escape and Enter while the dialog is open, before anything under it can read them.
pub fn take_keys(ctx: &Context, state: &OpenDirectoryState) -> Keys {
    if !state.is_open() {
        return Keys::default();
    }
    Keys {
        escape: ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)),
        // Enter on a button presses that button.
        enter: !gx_ui_kit::widgets::a11y::button_has_keyboard(ctx)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)),
    }
}

/// Draws the dialog; answers once, when it closes.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    state: &mut OpenDirectoryState,
    keys: Keys,
    out: &mut Vec<Intent>,
) -> Option<Ended> {
    let mut open = state.open.take()?;
    let recent: Vec<String> = view
        .slice::<RecentState>()
        .map(|r| r.recent(RECENT_LIMIT).into_iter().map(|e| e.path).collect())
        .unwrap_or_default();
    let can = to_open(&open.directory).is_some();
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Open",
            test_id: "dialog-ok",
            primary: true,
            enabled: can,
        },
    ];
    let spec = SheetSpec {
        test_id: "open-directory-dialog",
        title: "Open local repository",
        icon: "repo-open",
        tint: Tint::Accent,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: true,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw(ui, &mut open, &recent, out));
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || keys.escape || outcome.escape || outcome.close {
        return Some(Ended {
            locate: open.locate,
            path: None,
        });
    }
    if pressed == Some("dialog-ok") || keys.enter || outcome.enter {
        if let Some(path) = to_open(&open.directory) {
            return Some(Ended {
                locate: open.locate,
                path: Some(path),
            });
        }
    }
    state.open = Some(open);
    None
}

/// The Directory row and the suggestions under it.
fn draw(ui: &mut Ui, open: &mut Open, recent: &[String], out: &mut Vec<Intent>) {
    let d = Design::of(ui.visuals().dark_mode);
    let origin = ui.cursor().min;
    ui.painter().text(
        Pos2::new(origin.x, origin.y + ROW_HEIGHT / 2.0 + TEXT_NUDGE_Y),
        Align2::LEFT_CENTER,
        "Directory",
        FontId::new(FONT, weight_family(400)),
        d.label,
    );
    // 1. The two buttons are as wide as their words; the box takes the rest.
    let up = action_spec(
        "Go up",
        Some("arrow-up"),
        Tone::Default,
        true,
        "open-directory-up",
    );
    let browse = action_spec(
        "Browse…",
        Some("folder-search"),
        Tone::Default,
        true,
        "open-directory-browse",
    );
    let (up_width, browse_width) = (button_auto_width(ui, &up), button_auto_width(ui, &browse));
    let right = origin.x + BODY_WIDTH;
    let browse_rect = Rect::from_min_size(
        Pos2::new(right - browse_width, origin.y),
        Vec2::new(browse_width, ROW_HEIGHT),
    );
    let up_rect = Rect::from_min_size(
        Pos2::new(browse_rect.min.x - FIELD_GAP - up_width, origin.y),
        Vec2::new(up_width, ROW_HEIGHT),
    );
    let left = origin.x + LABEL_COLUMN + LABEL_GAP;
    let box_rect = Rect::from_min_size(
        Pos2::new(left, origin.y + (ROW_HEIGHT - FIELD_HEIGHT) / 2.0),
        Vec2::new(up_rect.min.x - FIELD_GAP - left, FIELD_HEIGHT),
    );
    let response = text_box(ui, box_rect, &mut open.directory, true, Some("open-directory"));
    if !open.focused_once {
        if response.has_focus() {
            open.focused_once = true;
        } else {
            response.request_focus();
        }
    }
    if native_button_at(ui, up_rect, &up).clicked() {
        open.directory = go_up(&open.directory);
    }
    if native_button_at(ui, browse_rect, &browse).clicked() {
        out.push(Intent::Browse {
            field: BrowseField::OpenDirectory,
        });
    }
    // 2. The recent repositories that hold what is typed; a press puts one into the box.
    let mut y = origin.y + ROW_HEIGHT + FIELD_GAP;
    for (index, path) in suggestions(recent, &open.directory).into_iter().enumerate() {
        let rect = Rect::from_min_size(Pos2::new(left, y), Vec2::new(right - left, SUGGESTION));
        let row = ui.interact(rect, ui.id().with(("open-suggestion", index)), Sense::click());
        gx_ui_kit::widgets::a11y::role(ui.ctx(), &row, egui::accesskit::Role::ListBoxOption);
        if row.hovered() {
            ui.painter().rect_filled(rect, 4.0, d.accent_tint);
        }
        ui.painter().with_clip_rect(rect).text(
            Pos2::new(rect.min.x + 8.0, rect.center().y + TEXT_NUDGE_Y),
            Align2::LEFT_CENTER,
            path,
            FontId::new(12.0, weight_family(400)),
            d.label_2,
        );
        tag(
            ui.ctx(),
            &row,
            Some(&format!("open-directory-suggestion-{index}")),
        );
        name(ui.ctx(), &row, path);
        if row.clicked() {
            open.directory = path.to_owned();
        }
        y += SUGGESTION;
    }
    ui.allocate_space(Vec2::new(BODY_WIDTH, y - origin.y - FIELD_GAP));
}

#[cfg(test)]
mod tests {
    use super::*;

    // Spec (`goUp`, `app-dialogs` "Go up"): "/tmp/one/two" → "/tmp/one" → "/tmp".
    #[test]
    fn go_up_drops_the_last_part() {
        assert_eq!(go_up("/tmp/one/two"), "/tmp/one");
        assert_eq!(go_up("/tmp/one/"), "/tmp");
        assert_eq!(go_up("/tmp"), "");
        assert_eq!(go_up("C:\\a\\b"), "C:\\a");
        assert_eq!(go_up("name"), "name");
        assert_eq!(go_up(""), "");
    }

    // Spec (`okDisabled`, `open`): a blank box opens nothing; the text is trimmed.
    #[test]
    fn open_waits_for_text_and_trims_it() {
        assert_eq!(to_open("   "), None);
        assert_eq!(to_open(" /a/b "), Some("/a/b".to_owned()));
    }

    // Spec (datalist): recent folders holding what is typed, any case; the typed one is not offered; six at most.
    #[test]
    fn suggestions_are_the_recent_folders_that_match() {
        let recent: Vec<String> = (0..8).map(|n| format!("/work/Repo{n}")).collect();
        assert_eq!(suggestions(&recent, "").len(), 6);
        assert_eq!(suggestions(&recent, "repo7"), ["/work/Repo7"]);
        assert!(suggestions(&recent, "/work/Repo7").is_empty());
    }
}
