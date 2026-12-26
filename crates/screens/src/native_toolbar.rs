//! The native browse toolbar (Electron `toolbars`, test ids `toolbar-*`): a 52 px strip on the window colour with the sidebar
//! toggle, repository and branch pills, a framed filter field with four toggles, the Fetch split button, Push, Commit and the
//! icon buttons. Rectangles come from the reference dump `003-browse-commit-selected.layout.json`; what the dump does not list
//! (dividers, frame edges) was measured on the reference picture and is named in the comments.

use egui::{Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use gx_contracts::RepoSessionInfo;
use gx_feature_refs::RefsState;
use gx_feature_status::StatusState;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::native::{
    badge_width, button_auto_width, native_button_at, search_focus_colors, split_button, toggle_chip_enabled,
    ChipContent, NativeButton, SplitButton, Tone, FOCUS_RING_WIDTH,
};

use crate::browse_filter::BrowseFilter;
use crate::dashboard::repo_name;
use crate::popovers::{PopoverState, Which};
use crate::Intent;

/// Height of the strip.
pub const BAR_HEIGHT: f32 = 52.0;
/// Space reserved at the left for the macOS window buttons (the reference window had them inset into the strip). Elsewhere the
/// window buttons are in the title bar, so the strip starts with the margin it ends with.
const LEADING_INSET: f32 = if cfg!(target_os = "macos") {
    78.0
} else {
    TRAILING_INSET
};
/// Distance of the last icon button from the right edge.
const TRAILING_INSET: f32 = 14.0;
/// The padding that makes the pills as wide as in the reference for their texts ("demo-repo" 135, "main" 93).
const REPO_PAD: f32 = 11.0;
const BRANCH_PAD: f32 = 8.75;

/// Every element's rectangle in toolbar coordinates (origin = top left of the strip).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slots {
    pub bar: Rect,
    pub toggle_left: Rect,
    /// x of the 1 px divider after the toggle (rows 8 to 43).
    pub divider_1: f32,
    pub repo: Rect,
    pub branch: Rect,
    /// The bordered box around the filter field and its four toggles (395 to 693 on the reference).
    pub search_frame: Rect,
    pub search: Rect,
    pub match_case: Rect,
    pub whole_word: Rect,
    pub regex: Rect,
    pub smart: Rect,
    /// The bordered box around Fetch and its menu arrow (701 to 816 on the reference).
    pub fetch_frame: Rect,
    pub fetch: Rect,
    pub fetch_menu: Rect,
    pub push: Rect,
    pub commit: Rect,
    /// x of the 1 px divider before the icon buttons.
    pub divider_2: f32,
    pub filter: Rect,
    /// The actions that have no room are `None`: they are rows of the "More" popover.
    pub stash: Option<Rect>,
    pub refresh: Option<Rect>,
    pub file_explorer: Option<Rect>,
    pub terminal: Option<Rect>,
    pub command_log: Option<Rect>,
    pub settings: Option<Rect>,
    /// Only while something is folded into it.
    pub more: Option<Rect>,
    /// `ToolbarLevel`: 3 everything inline, 2 standard, 1 without Finder and Settings, 0 without Refresh too.
    pub level: u8,
    /// Fetch, Push and Commit show their icons only.
    pub icon_only: bool,
}

/// What the places depend on: the strip's width, the pills' widths and the count pills' widths (0 without a count).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measures {
    /// The free space before the first button (`LEADING_INSET` of the OS that draws).
    pub leading: f32,
    pub width: f32,
    pub repo: f32,
    pub branch: f32,
    pub behind: f32,
    pub ahead: f32,
    pub changed: f32,
}

/// Space between two elements of the strip.
const GAP: f32 = 8.0;
/// From this width everything may be inline (`WIDE_MIN_WIDTH`).
const WIDE_MIN_WIDTH: f32 = 1360.0;
/// The filter field: wanted and least width (`flex: 0 6 320px; min-width: 250px`).
const SEARCH_WIDTH: f32 = 320.0;
const SEARCH_MIN: f32 = 250.0;
/// Widths without a count, measured on the original (`toolbar-widths.json`): Fetch without its arrow and frame, Push, Commit, Stash. Push
/// (84.8 there) and Commit (103.5) are the fraction of a pixel wider that also puts every button on its pixel of the dump `003`.
const FETCH: f32 = 87.2;
const PUSH: f32 = 85.2;
const COMMIT: f32 = 103.75;
const STASH: f32 = 89.5;
/// The arrow half of Fetch, and the frame around both halves.
const FETCH_MENU: f32 = 26.0;
const FRAME: f32 = 2.0;
/// `.ui-toolstrip-pill { max-width: 280px }`.
const PILL_MAX: f32 = 280.0;

/// A labelled button's width with a count pill of `badge` (0 = none) beside the word, or beside the icon alone.
fn action_width(word: f32, badge: f32, icon_only: bool) -> f32 {
    match (icon_only, badge > 0.0) {
        (false, false) => word,
        (false, true) => word + 6.0 + badge,
        (true, false) => 32.0,
        // 9 px of padding on each side, the border, the 15 px glyph and the 6 px gap.
        (true, true) => 41.0 + badge,
    }
}

/// Where everything sits: the most the width may show that still fits. "Fits" lets the filter field shrink to its least width first; one more
/// action folds away per step, then the words of Fetch, Push and Commit go (`useToolbarLevel`).
pub fn slots(m: &Measures) -> Slots {
    let most = if m.width >= WIDE_MIN_WIDTH { 3 } else { 2 };
    let steps = (0..=most).rev().map(|level| (level, false));
    for (level, icon_only) in steps {
        let (slots, end) = place(m, level, icon_only);
        if end <= m.width + 1.0 {
            return slots;
        }
    }
    place(m, 0, true).0
}

/// The places at one level, and the right end of the last element with the filter field at its narrowest.
fn place(m: &Measures, level: u8, icon_only: bool) -> (Slots, f32) {
    let r = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
    let fetch_width = action_width(FETCH, m.behind, icon_only)
        // Its half has no border of its own: the frame around both halves is counted below.
        - if icon_only && m.behind > 0.0 { FRAME } else { 0.0 };
    let push_width = action_width(PUSH, m.ahead, icon_only);
    let commit_width = action_width(COMMIT, m.changed, icon_only);
    // 1. How wide everything is with a filter field of no width and dividers of none: the field gets what is left.
    let icons: f32 = [
        level >= 1,
        level >= 2,
        level >= 3,
        level >= 3,
        level >= 2,
        level < 3,
    ]
    .iter()
    .map(|shown| if *shown { 32.0 + GAP } else { 0.0 })
    .sum();
    let stash_room = if level >= 3 { STASH + GAP } else { 0.0 };
    let fixed = m.leading
        + 32.0
        + 24.0
        + m.repo
        + GAP
        + m.branch
        + 3.0 * GAP
        + GAP
        + (fetch_width + FETCH_MENU + FRAME)
        + GAP
        + push_width
        + GAP
        + commit_width
        + GAP
        + stash_room
        + 16.0
        + icons
        + 37.0;
    let room = m.width - TRAILING_INSET - fixed;
    // 2. The two dividers are 1 px wide until even the narrowest field leaves no room for them.
    let rule = if room - 2.0 >= SEARCH_MIN { 1.0 } else { 0.0 };
    let search_width = (room - 2.0 * rule).clamp(SEARCH_MIN, SEARCH_WIDTH);
    let spare = (room - 2.0 * rule - search_width).max(0.0);
    // 3. Left to right; the space that is left is before the field.
    let toggle_left = r(m.leading, 10.0, 32.0, 32.0);
    let divider_1 = toggle_left.max.x + 12.0;
    let repo = r(divider_1 + rule + 12.0, 11.0, m.repo, 30.0);
    let branch = r(repo.max.x + GAP, 11.0, m.branch, 30.0);
    let search_frame = r(branch.max.x + 3.0 * GAP + spare, 10.0, search_width, 32.0);
    let search = r(search_frame.min.x + 26.0, 11.0, search_width - 127.7, 30.0);
    let match_case = r(search.max.x + 6.0, 15.0, 21.0, 22.0);
    let whole_word = r(match_case.max.x + 2.0, 15.0, 20.0, 22.0);
    let regex = r(whole_word.max.x + 2.0, 15.0, 20.0, 22.0);
    let smart = r(regex.max.x + 2.0, 15.0, 20.0, 22.0);
    let fetch_frame = r(
        search_frame.max.x + GAP,
        10.0,
        fetch_width + FETCH_MENU + FRAME,
        32.0,
    );
    let fetch = r(fetch_frame.min.x + 1.0, 11.0, fetch_width, 30.0);
    let fetch_menu = r(fetch.max.x, 11.0, FETCH_MENU, 30.0);
    let push = r(fetch_frame.max.x + GAP, 10.0, push_width, 32.0);
    let commit = r(push.max.x + GAP, 10.0, commit_width, 32.0);
    let mut x = commit.max.x + GAP;
    let mut next = |shown: bool, width: f32| {
        shown.then(|| {
            let at = r(x, 10.0, width, 32.0);
            x = at.max.x + GAP;
            at
        })
    };
    let stash = next(level >= 3, STASH);
    let divider_2 = stash.unwrap_or(commit).max.x + 12.0;
    let _ = next(true, 8.0 + rule - GAP + 8.0);
    let refresh = next(level >= 1, 32.0);
    let file_explorer = next(level >= 2, 32.0);
    let terminal = next(level >= 3, 32.0);
    let command_log = next(level >= 3, 32.0);
    let filter = next(true, 37.0).unwrap_or(Rect::NOTHING);
    let settings = next(level >= 2, 32.0);
    let more = next(level < 3, 32.0);
    let slots = Slots {
        bar: r(0.0, 0.0, m.width, BAR_HEIGHT),
        toggle_left,
        divider_1,
        repo,
        branch,
        search_frame,
        search,
        match_case,
        whole_word,
        regex,
        smart,
        fetch_frame,
        fetch,
        fetch_menu,
        push,
        commit,
        divider_2,
        filter,
        stash,
        refresh,
        file_explorer,
        terminal,
        command_log,
        settings,
        more,
        level,
        icon_only,
    };
    (slots, fixed + SEARCH_MIN)
}

/// The count shown on Commit: the changed files; none changed shows no badge.
pub fn commit_badge(changed_files: usize) -> Option<u32> {
    // Why: the badge is a small pill; counts beyond u32 cannot occur in a working tree, saturate rather than wrap.
    (changed_files > 0).then(|| u32::try_from(changed_files).unwrap_or(u32::MAX))
}

/// The intents of a toolbar button. The Fetch button fetches (native-toolbar spec: "the Fetch button fetches a commit pushed by
/// someone else"); Refresh and Push are the classic toolbar's; the rest open popovers or dialogs of later cards.
pub fn native_intents(test_id: &str, session: SessionId, branch: Option<&str>) -> Vec<Intent> {
    match test_id {
        // Refresh runs no command here: the window fetches every remote, waits for it, and then reloads (`crate::refresh`).
        "toolbar-refresh" => Vec::new(),
        "toolbar-pull" => vec![Intent::Run {
            id: "remote.fetch".to_owned(),
            params: serde_json::json!({}),
            repo: Some(session.0),
        }],
        // Push opens the Push dialog (reference states 019 and 028); the dialog's own Push button runs the command.
        "toolbar-push" => Vec::new(),
        other => crate::toolbar::button_intents(other, session, branch),
    }
}

/// The field's hint: it names the mode, so a glance says what typing will do (`filter-toggles.tsx` `getFilterPlaceholder`).
pub fn filter_hint(smart: bool) -> &'static str {
    // Smart mode searches instead of filtering, so the hint must not promise a filter.
    if smart {
        "Smart search commits…"
    } else {
        "Filter commits, files…"
    }
}

/// How the Regex chip shows: `(pressed, enabled)`. Smart search ignores Regex but keeps the setting, so in Smart mode the chip
/// shows off and is disabled (`isRegexPressed`, `disabled={filter.smartSearch}`).
pub fn regex_chip(smart: bool, regex: bool) -> (bool, bool) {
    (regex && !smart, !smart)
}

/// Whether the search field is "focused within" (`.ui-search:focus-within`): the text has the keyboard, or it had it before and
/// the focus moved to one of the toggles inside the field. A press outside the field ends it.
pub fn focus_within(was: bool, text_focused: bool, pressed_inside: bool, pressed_outside: bool) -> bool {
    // 1. A press outside the field takes the focus out of it, whatever the text still reports this frame.
    if pressed_outside {
        return false;
    }
    // 2. The text has the keyboard; or a press on a toggle keeps the focus inside; or nothing changed.
    text_focused || pressed_inside || was
}

/// UI-only state of the toolbar.
#[derive(Clone, Debug, Default)]
pub struct ToolbarState {
    /// Text in the filter field.
    pub query: String,
    /// The Command log was asked for (a key, the More menu); the app takes it and opens the window.
    pub command_log_asked: bool,
    /// A Refresh is fetching: its button shows a spinner.
    pub refreshing: bool,
    /// The notices at the bottom right.
    pub toasts: crate::toast::Toasts,
    /// "Delete index.lock" was sent: the write answer before it.
    pub index_lock: Option<Option<u64>>,
    /// A script of the strip runs: how many runs had ended before it.
    pub script_run: Option<u64>,
    /// The Smart search panel under the field's ✦ mode.
    pub search_panel: crate::search_panel::SearchPanelState,
    /// The filter field had the keyboard in the last frame (Escape takes it away before the field is drawn).
    pub field_typing: bool,
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub smart: bool,
    /// The sidebar toggle hid the left panel.
    pub left_hidden: bool,
    /// The process sheet a Fetch press opens (UI-S9).
    pub sheet: crate::process_sheet::SheetState,
    /// The Push dialog the Push button opens (UI-S11).
    pub push: crate::push_dialog::PushState,
    /// The Pull dialog the Fetch button's drop-down opens (P6-06).
    pub pull: crate::pull_dialog::PullState,
    /// The Remotes dialog "Manage remotes" of Push and Pull opens (P6-06c).
    pub remotes: crate::remotes_dialog::RemotesState,
    /// The Settings dialog the gear opens (UI-S14).
    pub settings: crate::settings_dialog::SettingsDialogState,
    /// The Commit dialog the Commit button opens (UI-S15).
    pub commit_dialog: crate::commit_dialog::CommitDialogState,
    /// The question a destructive action asks before it runs.
    pub confirm: crate::confirm_dialog::ConfirmState,
    /// The text a dialog asks for (the Commit dialog's GPG key and author).
    pub prompt: crate::prompt_dialog::PromptState,
    /// The Commit templates dialog, over the Commit dialog.
    pub templates: crate::templates_dialog::TemplatesState,
    /// The Resolve merge conflicts dialog, over the Commit dialog (its "Solve merge conflicts" button) or the window (the banner).
    pub resolver: crate::conflicts_dialog::ConflictsState,
    /// The in-progress banner under the strip (merge, rebase, cherry-pick, revert, am).
    pub banner: crate::repo_banner::BannerState,
    /// The branch dialogs (Create branch, from the branch popover).
    pub branch_dialogs: crate::branch_dialogs::BranchDialogs,
    /// Set when Refresh was pressed; the window takes it and tells the grid to jump back to HEAD once the reload arrives.
    pub refresh_pressed: bool,
    /// The search field has the focus, or one of the toggles inside it has (`:focus-within`): its border and ring show.
    pub search_focused: bool,
    /// Set by the Filter commits key (`focusFilterField`): the field takes the keyboard with its text selected, once.
    pub focus_filter: bool,
    /// The branch part of the grid's filter (the branch popover edits it).
    pub filter: BrowseFilter,
    /// The open popover and its search text.
    pub popover: PopoverState,
    /// The Advanced filter dialog the funnel's menu opens (P7-03f).
    pub revision_filter: Option<crate::revision_filter_dialog::FilterDialog>,
}

impl ToolbarState {
    /// What the grid's empty state says about the filter (`isFilterActive`: the Advanced dialog's own fields do not count).
    pub fn in_use(&self) -> crate::revision_grid::FilterInUse {
        let typed = self.query.trim().to_owned();
        let f = &self.filter;
        crate::revision_grid::FilterInUse {
            active: f.branches != crate::browse_filter::Branches::All
                || !typed.is_empty()
                || !f.path_filter.trim().is_empty()
                || f.first_parent_only
                || f.show_reflog,
            regex: self.regex && !self.smart && !typed.is_empty(),
            typed,
        }
    }

    /// The filter field as `DEFAULT_FILTER_STATE` has it: no text, and Match case, Whole word, Regex and Smart switched off.
    pub fn clear_field(&mut self) {
        self.query.clear();
        self.match_case = false;
        self.whole_word = false;
        self.regex = false;
        self.smart = false;
    }
}

/// The Fetch button's press, and the Fetch key's: the process sheet opens first (it shows what git does), then the command starts.
pub fn start_fetch(state: &mut ToolbarState, view: &ReadView<'_>, session: SessionId, out: &mut Vec<Intent>) {
    crate::process_sheet::begin(&mut state.sheet, view, session, "Fetch");
    // The drop-down closes when the button next to its arrow is pressed (a press outside the menu).
    state.popover.close();
    out.extend(native_intents("toolbar-pull", session, None));
}

/// The sidebar toggle's press, and the key's: the left panel hides or shows, and the window remembers it (`layout.showLeftPanel`).
/// Shows the repository folder in the system's file manager.
pub fn reveal_intent(path: &str, session: SessionId) -> Intent {
    Intent::Run {
        id: "external.reveal".to_owned(),
        params: serde_json::json!({ "path": path }),
        repo: Some(session.0),
    }
}

/// A terminal in the repository folder: the application named in the settings, Terminal when none is.
pub fn terminal_intent(view: &ReadView<'_>, session: SessionId) -> Intent {
    let app = view.slice::<gx_feature_settings::SettingsState>().map_or_else(
        || "Terminal".to_owned(),
        |state| gx_settings_model::terminal_app_of(state.settings()),
    );
    Intent::Run {
        id: "external.openTerminal".to_owned(),
        params: serde_json::json!({ "app": app }),
        repo: Some(session.0),
    }
}

pub fn toggle_left_panel(state: &mut ToolbarState, out: &mut Vec<Intent>) {
    state.left_hidden = !state.left_hidden;
    out.push(crate::browse_layout::remember(
        crate::browse_layout::SHOW_LEFT_KEY,
        serde_json::json!(!state.left_hidden),
    ));
}

/// Draws the toolbar of `session` at the top of `ui`, which must start at the window's top left; also registers the
/// `browse-window` node over the whole area, as the reference does.
pub fn native_toolbar(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut ToolbarState,
    out: &mut Vec<Intent>,
) {
    let d = Design::of(ui.visuals().dark_mode);
    // 0. A question that is open owns Escape and Enter: they are taken before any dialog under it draws or handles them.
    let confirm_keys = crate::confirm_dialog::take_keys(ui.ctx(), &mut state.confirm);
    let prompt_keys = crate::prompt_dialog::take_keys(ui.ctx(), &mut state.prompt);
    crate::templates_dialog::take_keys(ui.ctx(), &mut state.templates);
    crate::conflicts_dialog::take_keys(ui.ctx(), &mut state.resolver);
    // 1. The window root node, then the strip's own rectangle.
    let window = ui.max_rect();
    let root = ui.interact(window, ui.id().with("browse-window"), Sense::hover());
    tag(ui.ctx(), &root, Some("browse-window"));
    let (bar, bar_response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), BAR_HEIGHT), Sense::hover());
    tag(ui.ctx(), &bar_response, Some("toolbars"));
    // 2. What the strip shows.
    let info = ToolbarInfo::read(view, session);
    let count = |n: u32, words: String| (n > 0).then_some(words);
    let behind = count(info.behind, format!("↓{}", info.behind));
    let ahead = count(info.ahead, info.ahead.to_string());
    let branch_ahead = count(info.ahead, format!("{}↑", info.ahead));
    let changed = commit_badge(info.changed).map(|n| n.to_string());
    let repo_text = fitted(ui, &info.repo, 13.5);
    let branch_text = fitted(ui, &info.branch, 14.0);
    let repo_spec = pill(
        "repo-open",
        &repo_text,
        13.5,
        REPO_PAD,
        Some(d.label_3),
        "toolbar-repo",
    );
    let mut branch_spec = pill(
        "branch-local",
        &branch_text,
        14.0,
        BRANCH_PAD,
        Some(d.branch_local),
        "toolbar-branch",
    );
    // While its popover is open the branch pill stays in the pressed look (`.toolbar-pill-pressed`).
    branch_spec.held = state.popover.open == Some(Which::Branch);
    branch_spec.badge = branch_ahead.as_deref();
    branch_spec.badge_accent = true;
    let pill_of = |text: &Option<String>, tone: Tone| text.as_ref().map_or(0.0, |t| badge_width(ui, t, tone));
    let at = slots(&Measures {
        leading: LEADING_INSET,
        width: bar.width(),
        repo: button_auto_width(ui, &repo_spec),
        branch: button_auto_width(ui, &branch_spec),
        behind: pill_of(&behind, Tone::Default),
        ahead: pill_of(&ahead, Tone::Default),
        changed: pill_of(&changed, Tone::Primary),
    })
    .translated(bar.min.to_vec2());
    // A window that grew has no "More" button any more: its popover goes with it.
    if at.more.is_none() && state.popover.open == Some(Which::More) {
        state.popover.close();
    }
    // 3. Background and the bottom hairline.
    ui.painter().rect_filled(at.bar, 0.0, d.window);
    ui.painter().line_segment(
        [
            at.bar.left_bottom() + Vec2::new(0.0, -0.5),
            at.bar.right_bottom() + Vec2::new(0.0, -0.5),
        ],
        Stroke::new(1.0_f32, d.separator),
    );
    // 4. The elements, left to right.
    let mut clicked: Vec<&str> = Vec::new();
    let repo_tip = format!("{} — click to switch repos", info.repo);
    let refreshing = state.refreshing;
    let mut press = |response: egui::Response, id: &'static str| {
        let words = if id == "toolbar-repo" {
            repo_tip.as_str()
        } else if id == "toolbar-refresh" && refreshing {
            "Refreshing…"
        } else {
            button_tip(id)
        };
        let response = if words.is_empty() {
            response
        } else {
            response.on_hover_ui(|ui| toggle_tip(ui, words))
        };
        if response.clicked() {
            clicked.push(id);
        }
    };
    press(
        native_button_at(
            ui,
            at.toggle_left,
            &icon_button("panel-left", "toolbar-toggle-left"),
        ),
        "toolbar-toggle-left",
    );
    divider(ui, &d, at.divider_1, at.bar.min.y + 8.0, at.bar.min.y + 43.0);
    for (rect, spec, full, id) in [
        (at.repo, &repo_spec, &info.repo, "toolbar-repo"),
        (at.branch, &branch_spec, &info.branch, "toolbar-branch"),
    ] {
        let response = native_button_at(ui, rect, spec);
        // The whole name, also when the pill cuts it.
        name(ui.ctx(), &response, full);
        press(response, id);
    }
    draw_search(ui, &d, &at, state);
    let (fetch, fetch_menu) = split_button(
        ui,
        at.fetch_frame,
        at.fetch,
        at.fetch_menu,
        &SplitButton {
            label: "Fetch",
            icon_only: at.icon_only,
            badge: behind.as_deref(),
            icon: "pull-fetch",
            main_id: "toolbar-pull",
            menu_id: "toolbar-pull-menu",
        },
    );
    press(fetch, "toolbar-pull");
    press(fetch_menu, "toolbar-pull-menu");
    for (rect, word, icon, tone, badge, id) in [
        (at.push, "Push", "push", Tone::Default, &ahead, "toolbar-push"),
        (
            at.commit,
            "Commit",
            "check",
            Tone::Primary,
            &changed,
            "toolbar-commit",
        ),
    ] {
        let response = native_button_at(
            ui,
            rect,
            &NativeButton {
                label: (!at.icon_only).then_some(word),
                icon: Some(icon),
                icon_size: LABELLED_ICON,
                tone,
                font_size: 14.0,
                height: 32.0,
                badge: badge.as_deref(),
                test_id: Some(id),
                ..Default::default()
            },
        );
        name(ui.ctx(), &response, word);
        press(response, id);
    }
    if let Some(rect) = at.stash {
        let spec = NativeButton {
            label: Some("Stash"),
            icon: Some("stash"),
            icon_size: LABELLED_ICON,
            font_size: 14.0,
            height: 32.0,
            test_id: Some("toolbar-stash"),
            ..Default::default()
        };
        press(native_button_at(ui, rect, &spec), "toolbar-stash");
    }
    divider(ui, &d, at.divider_2, at.bar.min.y + 8.0, at.bar.min.y + 43.0);
    for (rect, icon, id) in [
        (at.refresh, "rotate-cw", "toolbar-refresh"),
        (at.file_explorer, "folder-search", "toolbar-file-explorer"),
        (at.terminal, "console", "toolbar-terminal"),
        (at.command_log, "command-log", "toolbar-command-log"),
        (at.settings, "settings-gear", "toolbar-settings"),
        (at.more, "ellipsis", "toolbar-more"),
    ] {
        if let Some(rect) = rect {
            // The spinner takes the icon's place while Refresh fetches.
            let busy = id == "toolbar-refresh" && refreshing;
            let mut spec = icon_button(icon, id);
            if busy {
                spec.icon = None;
            }
            press(native_button_at(ui, rect, &spec), id);
            if busy {
                let ring = Rect::from_center_size(rect.center(), Vec2::splat(14.0));
                gx_ui_kit::repaint::spinner_at(ui, ring);
            }
        }
    }
    press(
        native_button_at(
            ui,
            at.filter,
            &NativeButton {
                icon: Some("filter"),
                icon_size: 15.0,
                width: Some(37.0),
                test_id: Some("toolbar-filter-options"),
                ..Default::default()
            },
        ),
        "toolbar-filter-options",
    );
    // 5. Each click becomes the intents of its button; the sidebar toggle is UI state, not a command.
    //    A row of the "More" popover presses the button it stands for.
    clicked.extend(state.popover.press.take());
    for id in clicked {
        match id {
            "toolbar-stash" => {
                state.branch_dialogs.open(crate::branch_dialogs::Request::Stash);
                continue;
            }
            "toolbar-terminal" => {
                out.push(terminal_intent(view, session));
                continue;
            }
            "toolbar-command-log" => {
                state.command_log_asked = true;
                continue;
            }
            _ => {}
        }
        if id == "toolbar-toggle-left" {
            toggle_left_panel(state, out);
        }
        if id == "toolbar-file-explorer" {
            if let Some(path) = gx_feature_workspace::current_path(view) {
                out.push(reveal_intent(&path, session));
            }
            continue;
        }
        // Fetch shows what git does in a sheet; it must be opened before the command starts, so the operation is its own.
        if id == "toolbar-pull" {
            start_fetch(state, view, session, out);
            continue;
        }
        // Push asks where to push first: it opens the dialog and runs nothing.
        if id == "toolbar-push" {
            crate::push_dialog::open(&mut state.push, view, session);
            continue;
        }
        // Settings opens its dialog and asks the core for what the checklist shows; no command of the button itself runs.
        if id == "toolbar-settings" {
            crate::settings_dialog::open(
                &mut state.settings,
                view,
                gx_feature_workspace::current_path(view).as_deref(),
                out,
            );
            continue;
        }
        // Commit opens its dialog and asks the core for the author the strip shows; no command of the button itself runs.
        if id == "toolbar-commit" {
            crate::commit_dialog::open(
                &mut state.commit_dialog,
                gx_feature_workspace::current_path(view).as_deref(),
                view,
                session,
                out,
            );
            continue;
        }
        // Refresh also jumps back to HEAD when its reload arrives; the window passes that on to the grid.
        if id == "toolbar-refresh" {
            state.refresh_pressed = true;
        }
        // The pills and the "more" button open their popover (a second press closes it); no command runs.
        if let Some(which) = popover_of(id) {
            state.popover.toggle(which);
            continue;
        }
        out.extend(native_intents(id, session, info.branch_name.as_deref()));
    }
    // 6. The open popover, over everything.
    let anchors = crate::popovers::Anchors {
        repo: at.repo,
        branch: at.branch,
        more: at.more.unwrap_or(at.filter),
        level: at.level,
        fetch: at.fetch_frame,
        filter: at.filter,
    };
    crate::popovers::show_open(
        ui.ctx(),
        view,
        session,
        &anchors,
        &mut state.popover,
        &mut state.filter,
        out,
    );
    // 6b. A row of the popover asked for a dialog.
    state.command_log_asked |= std::mem::take(&mut state.popover.command_log);
    if std::mem::take(&mut state.popover.terminal) {
        out.push(terminal_intent(view, session));
    }
    if let Some(request) = state.popover.request.take() {
        state.branch_dialogs.open(request);
    }
    // 6b2. A row of the funnel's menu: "Advanced filter…" opens its dialog; "Reset revision filters" also empties the typed text and switches
    //      the field's toggles off (the popover already reset the history's filter).
    match state.popover.filter.take() {
        Some(crate::popovers::FilterChoice::Advanced) => {
            crate::revision_filter_dialog::open(&mut state.revision_filter, &state.filter);
        }
        Some(crate::popovers::FilterChoice::ResetAll) => state.clear_field(),
        None => {}
    }
    // 6c. A row of the Fetch drop-down: "Open pull dialog…" opens the dialog; the others run their command in the process sheet.
    if let Some(choice) = state.popover.pull.take() {
        if choice == crate::pull_menu::Choice::Dialog {
            let repo_path = gx_feature_workspace::current_path(view);
            crate::pull_dialog::open(&mut state.pull, view, session, None, repo_path.as_deref(), out);
        }
        let tracking = crate::pull_menu::Tracking::read(view, session);
        if let Some(op) = crate::pull_menu::operation(choice, &tracking) {
            crate::process_sheet::begin(&mut state.sheet, view, session, &op.label);
            out.push(Intent::Run {
                id: op.command.to_owned(),
                params: op.params,
                repo: Some(session.0),
            });
        }
    }
    // 7. "Manage remotes" in Push or Pull opens the Remotes dialog over them. While it is open they leave Escape and Enter to it (they
    //    stay drawn under it: Pull is taller than it).
    if std::mem::take(&mut state.push.manage_remotes) | std::mem::take(&mut state.pull.manage_remotes) {
        crate::remotes_dialog::open(&mut state.remotes, session, out);
    }
    gx_ui_kit::widgets::sheet::hold_keys(ui.ctx(), "push-dialog", state.remotes.open);
    gx_ui_kit::widgets::sheet::hold_keys(ui.ctx(), "pull-dialog", state.remotes.open);
    // 7a. The Push dialog; its Push button hands the operation to the process sheet below.
    crate::push_dialog::show(
        ui.ctx(),
        view,
        session,
        &mut state.push,
        &mut state.sheet,
        &mut state.confirm,
        out,
    );
    crate::pull_dialog::show(ui.ctx(), view, session, &mut state.pull, &mut state.sheet, out);
    crate::remotes_dialog::show(
        ui.ctx(),
        view,
        session,
        &mut state.remotes,
        &mut state.sheet,
        &mut state.confirm,
        out,
    );
    // 7b. The branch dialogs.
    crate::branch_dialogs::show(
        ui.ctx(),
        view,
        session,
        &mut state.branch_dialogs,
        &mut state.confirm,
        &mut state.sheet,
        out,
    );
    // 7b2. What became of "Delete index.lock", then the notices.
    if let Some((message, tone)) =
        crate::repo_tools_dialogs::index_lock_answer(view, session, &mut state.index_lock)
    {
        let now = ui.input(|i| i.time);
        state.toasts.notify(message, tone, now);
    }
    if let Some((message, tone)) = crate::scripts_strip::finished(view, &mut state.script_run) {
        let now = ui.input(|i| i.time);
        state.toasts.notify(message, tone, now);
    }
    crate::toast::show(ui.ctx(), &mut state.toasts);
    // 7c. The Advanced filter dialog; OK also empties the typed text (`textFilter: ""`).
    if crate::revision_filter_dialog::show(
        ui.ctx(),
        session.0,
        &mut state.revision_filter,
        &mut state.filter,
        out,
    ) {
        state.query.clear();
    }
    // 8. The Settings dialog.
    crate::settings_dialog::show(ui.ctx(), view, &mut state.settings, out);
    // 8b. Delete on the Scripts page asks first, in the confirmation sheet above the dialog; a yes removes the script.
    if let Some((id, script_name)) = state.settings.scripts.ask_delete.take() {
        let (question, message) = crate::settings_scripts::delete_words(&script_name);
        state.confirm.ask(crate::confirm_dialog::Confirmation {
            question,
            message,
            ok_label: "Delete Script".to_owned(),
            cancel_label: "Cancel".to_owned(),
            danger: true,
            asking: crate::confirm_dialog::Asking::Always,
            on_ok: vec![Intent::run("scripts.remove", serde_json::json!(id))],
            token: None,
        });
    }
    // 9. The Commit dialog.
    crate::commit_dialog::show(
        ui.ctx(),
        view,
        session,
        &mut state.commit_dialog,
        &mut state.sheet,
        crate::commit_dialog::Questions {
            confirm: &mut state.confirm,
            prompt: &mut state.prompt,
            templates: &mut state.templates,
        },
        out,
    );
    // 9b. The conflicts resolver, over the Commit dialog: "Solve merge conflicts" opens it.
    if std::mem::take(&mut state.commit_dialog.solve_asked) {
        crate::conflicts_dialog::open(&mut state.resolver, view, session, out);
    }
    crate::conflicts_dialog::show(ui.ctx(), view, session, &mut state.resolver, out);
    // 10. The confirmation, above every dialog (its keys were taken at the top), and the prompt for text.
    crate::confirm_dialog::show(ui.ctx(), &mut state.confirm, confirm_keys, out);
    crate::prompt_dialog::show(ui.ctx(), &mut state.prompt, prompt_keys);
    crate::templates_dialog::show(ui.ctx(), &mut state.templates, out);
    // 11. The process sheet, over everything (its scrim dims the window and takes the presses).
    crate::process_sheet::show(ui.ctx(), view, session, &mut state.sheet, out);
}

/// The popover a toolbar button opens.
fn popover_of(test_id: &str) -> Option<Which> {
    match test_id {
        "toolbar-repo" => Some(Which::Repo),
        "toolbar-branch" => Some(Which::Branch),
        "toolbar-more" => Some(Which::More),
        // The funnel.
        "toolbar-filter-options" => Some(Which::Filter),
        // The arrow of the Fetch split button.
        "toolbar-pull-menu" => Some(Which::Pull),
        _ => None,
    }
}

/// What the strip needs from the kernel.
struct ToolbarInfo {
    /// Folder name of the repository.
    repo: String,
    /// Checked-out branch for display.
    branch: String,
    /// Checked-out branch, when there is one.
    branch_name: Option<String>,
    changed: usize,
    /// Commits the checked-out branch is behind and ahead of its upstream.
    behind: u32,
    ahead: u32,
}

impl ToolbarInfo {
    fn read(view: &ReadView<'_>, session: SessionId) -> Self {
        let status = view.session::<StatusState>(session);
        let branch_name = status.and_then(|s| s.branch().map(str::to_owned));
        let (behind, ahead) = view
            .session::<RefsState>(session)
            .and_then(RefsState::overview)
            .and_then(|o| o.tracking.iter().find(|t| Some(&t.name) == branch_name.as_ref()))
            .map_or((0, 0), |t| (t.behind, t.ahead));
        Self {
            repo: view
                .session::<RepoSessionInfo>(session)
                .map(|info| repo_name(&info.working_dir))
                .unwrap_or_default(),
            branch: branch_name.clone().unwrap_or_else(|| "(no branch)".to_owned()),
            branch_name,
            changed: status
                .and_then(|s| s.snapshot())
                .map_or(0, |snap| snap.files.len()),
            behind,
            ahead,
        }
    }
}

/// The icon of a button with a word (`.ui-toolstrip-button .ui-icon`, `.ui-toolstrip-pill .ui-icon`).
const LABELLED_ICON: f32 = 16.0;

/// A repository or branch pill.
fn pill<'a>(
    icon: &'a str,
    text: &'a str,
    size: f32,
    pad: f32,
    icon_color: Option<Color32>,
    id: &'a str,
) -> NativeButton<'a> {
    NativeButton {
        label: Some(text),
        icon: Some(icon),
        icon_size: LABELLED_ICON,
        trailing_icon: Some("chevron-down"),
        trailing_size: 10.0,
        tone: Tone::Ghost,
        weight: 600,
        font_size: size,
        height: 30.0,
        padding_x: pad,
        icon_color,
        test_id: Some(id),
        ..Default::default()
    }
}

/// A pill's text, cut with "…" where the pill would be wider than it may be; 70 px are its glyph, chevron, gaps and padding.
fn fitted(ui: &Ui, text: &str, size: f32) -> String {
    let wide = |t: &str| {
        let font = FontId::new(size, weight_family(600));
        ui.painter()
            .layout_no_wrap(t.to_owned(), font, Color32::PLACEHOLDER)
            .size()
            .x
    };
    if wide(text) <= PILL_MAX - 70.0 {
        return text.to_owned();
    }
    let mut kept: Vec<char> = text.chars().collect();
    loop {
        kept.pop();
        let cut: String = kept.iter().chain(['…'].iter()).collect();
        if kept.is_empty() || wide(&cut) <= PILL_MAX - 70.0 {
            return cut;
        }
    }
}

/// A 32 px square icon button.
fn icon_button<'a>(icon: &'a str, id: &'a str) -> NativeButton<'a> {
    NativeButton {
        icon: Some(icon),
        // `.ui-toolstrip-button-icon .ui-icon`.
        icon_size: 15.0,
        test_id: Some(id),
        ..Default::default()
    }
}

/// A 1 px vertical divider at `x` from `top` to `bottom`.
fn divider(ui: &Ui, d: &Design, x: f32, top: f32, bottom: f32) {
    ui.painter().line_segment(
        [Pos2::new(x + 0.5, top), Pos2::new(x + 0.5, bottom)],
        Stroke::new(1.0_f32, d.separator),
    );
}

/// The accent border and the 3 px ring of a field that has the focus within (`.ui-search:focus-within`).
fn draw_focus_ring(ui: &Ui, d: &Design, frame: Rect, radius: CornerRadius) {
    let (border, ring) = search_focus_colors(d);
    let outer = CornerRadius::same(gx_ui_kit::theme::design::RADIUS_CONTROL + FOCUS_RING_WIDTH as u8);
    ui.painter().rect_stroke(
        frame,
        outer,
        Stroke::new(FOCUS_RING_WIDTH, ring),
        egui::StrokeKind::Outside,
    );
    ui.painter().rect_stroke(
        frame,
        radius,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
}

/// `filter-toggles.tsx`: what each toggle's tooltip says.
const REGEX_OFF_IN_SMART_TITLE: &str =
    "Regular expressions apply to the filter, not to Smart search (turn Smart off to use them)";
const SMART_TITLE: &str = "Smart search: rank commits by words and by meaning, listed above the grid (Cmd/Ctrl+K). Match case and Whole word make it literal (no matches by meaning). Operators: author:name path:src/ since:2026-01-01 \"a phrase\" -exclude";

/// What the button that shows the repository in the file manager is called (`toolbars.tsx`: `buildMacMainItems`, else `buildMainItems`).
pub const FILE_EXPLORER: &str = match crate::commit_keys::platform() {
    gx_hotkeys_model::HotkeyPlatform::Mac => "Open in Finder",
    gx_hotkeys_model::HotkeyPlatform::Other => "File Explorer",
};

/// The sidebar button's tooltip. The Windows/Linux keymap has no key for the sidebar, so only the Mac's names one.
const SIDEBAR_TIP: &str = match crate::commit_keys::platform() {
    gx_hotkeys_model::HotkeyPlatform::Mac => "Show or hide the sidebar (⌥⌘S)",
    gx_hotkeys_model::HotkeyPlatform::Other => "Show or hide the sidebar",
};

/// What a button's tooltip says (`buildMacMainItems`); the repository pill's names the repository, the Fetch arrow has none.
fn button_tip(id: &str) -> &'static str {
    match id {
        "toolbar-toggle-left" => SIDEBAR_TIP,
        "toolbar-branch" => "Switch branch",
        "toolbar-pull" => "Fetch from the remotes",
        "toolbar-push" => "Push…",
        "toolbar-commit" => "Commit…",
        "toolbar-stash" => "Stash changes",
        "toolbar-refresh" => "Refresh",
        "toolbar-file-explorer" => FILE_EXPLORER,
        "toolbar-terminal" => "Open in Terminal",
        "toolbar-command-log" => "Command Log",
        "toolbar-filter-options" => "Filter options",
        "toolbar-settings" => "Settings",
        "toolbar-more" => "More",
        _ => "",
    }
}

/// A tooltip; its text is a node, so it can be read.
pub(crate) fn toggle_tip(ui: &mut Ui, title: &str) {
    ui.set_max_width(360.0);
    let shown = ui.label(title);
    tag(ui.ctx(), &shown, Some("tooltip"));
    gx_ui_kit::widgets::a11y::name(ui.ctx(), &shown, title);
}

/// The framed filter field: funnel icon, the text input, and the four toggles.
fn draw_search(ui: &mut Ui, d: &Design, at: &Slots, state: &mut ToolbarState) {
    let radius = CornerRadius::same(gx_ui_kit::theme::design::RADIUS_CONTROL);
    ui.painter().rect_filled(at.search_frame, radius, d.control);
    ui.painter().rect_stroke(
        at.search_frame,
        radius,
        Stroke::new(1.0_f32, d.separator_strong),
        egui::StrokeKind::Inside,
    );
    if let Some(image) = gx_ui_kit::icons::image("filter", 14.0, d.label_3) {
        image.paint_at(
            ui,
            Rect::from_min_size(
                Pos2::new(at.search_frame.min.x + 10.0, at.search.center().y - 7.0),
                Vec2::splat(14.0),
            ),
        );
    }
    // In Smart mode with something typed, the arrows and Enter drive the hit list and Escape clears the text (`smart-search.tsx`
    // `handleKey`); they are taken before the field reads them. A plain filter field keeps its keys.
    if state.field_typing && crate::search_panel::is_active(state.smart, &state.query) {
        use crate::search_panel::ListKey;
        let pressed = |ui: &Ui, key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
        for (key, ask) in [
            (egui::Key::ArrowDown, ListKey::Down),
            (egui::Key::ArrowUp, ListKey::Up),
            (egui::Key::Enter, ListKey::Enter),
        ] {
            if pressed(ui, key) {
                state.search_panel.keys.push(ask);
            }
        }
        if pressed(ui, egui::Key::Escape) {
            state.query.clear();
            ui.memory_mut(|m| m.request_focus(egui::Id::new("toolbar-search-field")));
        }
    }
    let edit = egui::TextEdit::singleline(&mut state.query)
        .id(egui::Id::new("toolbar-search-field"))
        .frame(false)
        .hint_text(egui::RichText::new(filter_hint(state.smart)).color(d.label_3))
        .font(FontId::new(13.0, weight_family(400)))
        .margin(egui::Margin::ZERO)
        .vertical_align(egui::Align::Center);
    // Why: a child UI keeps the parent's cursor where it is; the toolbar places everything by rectangle.
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(at.search));
    let response = child.add_sized(at.search.size(), edit);
    tag(ui.ctx(), &response, Some("toolbar-search"));
    // The Filter commits key: the field takes the keyboard and selects what it holds, so typing replaces it (`input.focus(); input.select()`).
    if std::mem::take(&mut state.focus_filter) {
        response.request_focus();
        let mut edit_state = egui::TextEdit::load_state(ui.ctx(), response.id).unwrap_or_default();
        let end = egui::text::CCursor::new(state.query.chars().count());
        edit_state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                end,
            )));
        edit_state.store(ui.ctx(), response.id);
    }
    state.field_typing = response.has_focus();
    // The field is named by what it holds, as every text box is (so a test, and a screen reader, can read it).
    gx_ui_kit::widgets::a11y::name(ui.ctx(), &response, &state.query);
    // The ring and the accent border while the focus is inside the field; the press positions decide when it leaves.
    let (pressed_inside, pressed_outside) = ui.input(|i| {
        let press = i
            .pointer
            .any_pressed()
            .then(|| i.pointer.interact_pos())
            .flatten();
        (
            press.is_some_and(|p| at.search_frame.contains(p)),
            press.is_some_and(|p| !at.search_frame.contains(p)),
        )
    });
    // Tab moved the keyboard to a widget outside the field: the same as a press there.
    let focused = ui.memory(|m| m.focused());
    let moved_out = focused
        .and_then(|id| ui.ctx().read_response(id))
        .is_some_and(|widget| !at.search_frame.contains(widget.rect.center()));
    state.search_focused = focus_within(
        state.search_focused,
        response.has_focus(),
        pressed_inside,
        pressed_outside || moved_out,
    );
    if state.search_focused {
        draw_focus_ring(ui, d, at.search_frame, radius);
    }
    let (regex_on, regex_enabled) = regex_chip(state.smart, state.regex);
    for (rect, content, on, enabled, id, flag) in [
        (
            at.match_case,
            ChipContent::Text("Aa"),
            state.match_case,
            true,
            "toolbar-match-case",
            0,
        ),
        (
            at.whole_word,
            ChipContent::Text("ab"),
            state.whole_word,
            true,
            "toolbar-whole-word",
            1,
        ),
        (
            at.regex,
            ChipContent::Text(".*"),
            regex_on,
            regex_enabled,
            "toolbar-regex",
            2,
        ),
        (
            at.smart,
            ChipContent::Icon("sparkle-solid"),
            state.smart,
            true,
            "toolbar-smart",
            3,
        ),
    ] {
        let title = match flag {
            0 => "Match case",
            1 => "Match whole word",
            2 if state.smart => REGEX_OFF_IN_SMART_TITLE,
            2 => "Use regular expression",
            _ => SMART_TITLE,
        };
        let response = toggle_chip_enabled(ui, rect, content, on, enabled, id)
            // The greyed-out Regex explains itself too.
            .on_hover_ui(|ui| toggle_tip(ui, title));
        if response.clicked() {
            match flag {
                0 => state.match_case = !state.match_case,
                1 => state.whole_word = !state.whole_word,
                2 => state.regex = !state.regex,
                _ => state.smart = !state.smart,
            }
        }
    }
}

impl Slots {
    /// Every rectangle and divider moved by `by`.
    fn translated(mut self, by: Vec2) -> Self {
        for rect in [
            &mut self.bar,
            &mut self.toggle_left,
            &mut self.repo,
            &mut self.branch,
            &mut self.search_frame,
            &mut self.search,
            &mut self.match_case,
            &mut self.whole_word,
            &mut self.regex,
            &mut self.smart,
            &mut self.fetch_frame,
            &mut self.fetch,
            &mut self.fetch_menu,
            &mut self.push,
            &mut self.commit,
            &mut self.filter,
        ] {
            *rect = rect.translate(by);
        }
        for rect in [
            &mut self.stash,
            &mut self.refresh,
            &mut self.file_explorer,
            &mut self.terminal,
            &mut self.command_log,
            &mut self.settings,
            &mut self.more,
        ]
        .into_iter()
        .flatten()
        {
            *rect = rect.translate(by);
        }
        self.divider_1 += by.x;
        self.divider_2 += by.x;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// Spec: `toolbar-widths.json`, the original measured at twelve widths with and without counts. The same buttons are there, each within
    /// a pixel of its place and width; nothing else is.
    #[test]
    fn every_button_is_where_the_original_has_it_at_every_width() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/plan/05-rust-migration/parity/electron-native/toolbar-widths.json"
        );
        let cases: Vec<Value> =
            serde_json::from_str(&std::fs::read_to_string(path).expect("table")).expect("json");
        assert_eq!(cases.len(), 12);
        for case in cases {
            let rects = case["rects"].as_object().expect("rects");
            let of = |id: &str, k: usize| rects[id][k].as_f64().expect("number") as f32;
            let counts = case["case"].as_str().expect("name").starts_with("badges");
            let s = slots(&Measures {
                leading: 78.0,
                width: case["width"].as_f64().expect("width") as f32,
                repo: of("toolbar-repo", 2),
                branch: of("toolbar-branch", 2),
                behind: if counts { 23.5 } else { 0.0 },
                ahead: if counts { 16.0 } else { 0.0 },
                changed: 16.6,
            });
            let ours = [
                ("toolbar-toggle-left", Some(s.toggle_left)),
                ("toolbar-repo", Some(s.repo)),
                ("toolbar-branch", Some(s.branch)),
                ("toolbar-search", Some(s.search)),
                ("toolbar-match-case", Some(s.match_case)),
                ("toolbar-whole-word", Some(s.whole_word)),
                ("toolbar-regex", Some(s.regex)),
                ("toolbar-smart", Some(s.smart)),
                ("ui-toolstrip-split", Some(s.fetch_frame)),
                ("toolbar-pull", Some(s.fetch)),
                ("toolbar-pull-menu", Some(s.fetch_menu)),
                ("toolbar-push", Some(s.push)),
                ("toolbar-commit", Some(s.commit)),
                ("toolbar-stash", s.stash),
                ("toolbar-refresh", s.refresh),
                ("toolbar-file-explorer", s.file_explorer),
                ("toolbar-terminal", s.terminal),
                ("toolbar-command-log", s.command_log),
                ("toolbar-filter-options", Some(s.filter)),
                ("toolbar-settings", s.settings),
                ("toolbar-more", s.more),
            ];
            for (id, rect) in ours {
                let what = format!("{} {id}", case["case"]);
                assert_eq!(rect.is_some(), rects.contains_key(id), "{what}");
                let Some(rect) = rect else { continue };
                assert!((rect.min.x - of(id, 0)).abs() < 1.0, "{what} x {rect:?}");
                assert!((rect.width() - of(id, 2)).abs() < 1.0, "{what} width {rect:?}");
            }
        }
    }

    /// Spec (native-toolbar e2e): Commit shows the number of changed files; none changed shows no badge.
    #[test]
    fn the_commit_badge_counts_changed_files() {
        assert_eq!(commit_badge(0), None);
        assert_eq!(commit_badge(2), Some(2));
    }

    /// Spec `filter-toggles.tsx` `getFilterPlaceholder`: the hint names the mode; Smart mode must not promise a filter.
    #[test]
    fn the_hint_names_the_mode() {
        assert_eq!(filter_hint(false), "Filter commits, files…");
        assert_eq!(filter_hint(true), "Smart search commits…");
    }

    /// Spec `isRegexPressed` / `disabled={filter.smartSearch}`: in Smart mode Regex shows off and is disabled, whatever it was
    /// set to (the setting is kept, so it is back when Smart is switched off).
    #[test]
    fn regex_is_off_and_disabled_in_smart_mode() {
        assert_eq!(regex_chip(false, false), (false, true));
        assert_eq!(regex_chip(false, true), (true, true));
        assert_eq!(regex_chip(true, true), (false, false));
        assert_eq!(regex_chip(true, false), (false, false));
    }

    /// Spec `.ui-search:focus-within`: the ring stays while the focus is anywhere inside the field (the text, or a toggle that
    /// a press on it focused) and goes when a press lands outside it.
    #[test]
    fn the_focus_ring_follows_focus_within_the_field() {
        // The text has the keyboard.
        assert!(focus_within(false, true, false, false));
        // A press on a toggle keeps the ring although the text lost the keyboard.
        assert!(focus_within(true, false, true, false));
        assert!(focus_within(true, false, false, false));
        // A press elsewhere drops it, even if the text still reports focus this frame.
        assert!(!focus_within(true, true, false, true));
        assert!(!focus_within(false, false, false, false));
    }

    /// Spec (native-toolbar e2e): the Fetch button fetches; Refresh reloads history and status; Push sends the branch.
    #[test]
    fn buttons_map_to_the_commands_of_the_spec() {
        let session = gx_kernel::SessionId(7);
        let on_repo = |id: &str, params: serde_json::Value| crate::Intent::Run {
            id: id.into(),
            params,
            repo: Some(7),
        };
        assert_eq!(
            native_intents("toolbar-pull", session, Some("main")),
            vec![on_repo("remote.fetch", serde_json::json!({}))]
        );
        // Refresh runs nothing from the button: the window fetches every remote, waits, and then reloads (`crate::refresh`).
        assert!(native_intents("toolbar-refresh", session, None).is_empty());
        // Push opens its dialog and runs nothing by itself (the reference's states 019 and 028).
        assert!(native_intents("toolbar-push", session, Some("main")).is_empty());
        // Settings, the pills and the rest open popovers or dialogs of later cards: no command yet.
        assert!(native_intents("toolbar-settings", session, None).is_empty());
    }
}
