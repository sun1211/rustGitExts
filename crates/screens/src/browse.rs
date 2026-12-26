//! The browse window's revision grid (`$SRC` revision-grid, walking-skeleton part: subject, author, date).

use std::collections::BTreeSet;

use egui::Ui;
use gx_feature_revisions::RevisionsState;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::virtual_grid::{virtual_grid, GridColumn, GridSpec};

use crate::Intent;

/// UI-only state of one browse window.
#[derive(Clone, Debug, Default)]
pub struct BrowseState {
    /// Which view this is, the original's `key`. The toolkit keeps scroll positions by widget name, so the window draws a view under its own
    /// number: a new view starts at its first row.
    pub view: u64,
    /// Sessions whose first history page was requested.
    requested: BTreeSet<u64>,
    selection: BTreeSet<usize>,
    columns: Vec<GridColumn>,
    /// The native toolbar's filter field and toggles.
    pub toolbar: crate::native_toolbar::ToolbarState,
    /// The native left panel's tree state.
    pub left: crate::left_panel::LeftPanelState,
    /// The native revision grid's selection, widths and highlight cache.
    pub grid: crate::revision_grid::GridState,
    /// The native lower pane's tab and what it asked for.
    pub lower: crate::lower_pane::LowerState,
    /// The sizes of the window's two splits and what it remembers of its layout.
    pub layout: crate::browse_layout::LayoutState,
    /// A Refresh whose fetch has not ended yet (the window reloads when it has).
    pub refresh: Option<crate::refresh::PendingRefresh>,
    /// The window's focus edge and the throttle of the focus check.
    pub focus: crate::focus_check::FocusCheck,
}

/// The browse views of the repositories that are open but not shown. The original builds the view anew for each repository (`key={repoPath}`),
/// so no filter, selection or menu of one repository is seen in another.
#[derive(Default)]
pub struct BrowseTabs {
    shown: Option<u64>,
    /// Views left with a dialog on screen: what was typed in it (a commit message) comes back with its repository.
    parked: std::collections::BTreeMap<u64, BrowseState>,
    /// How many views were made.
    made: u64,
    /// The repository changed while the window may still be playing out a turn of the wheel.
    wheel_left: bool,
}

impl BrowseTabs {
    /// Makes `state` the view of the current repository; call it before anything reads `state` in a frame.
    pub fn follow(&mut self, state: &mut BrowseState, view: &ReadView<'_>, dialog_open: bool) {
        // 1. Nothing to do while the same repository (or the Dashboard) stays.
        let current = view.active_session().map(|id| id.0);
        if current == self.shown {
            return;
        }
        let left = std::mem::replace(&mut self.shown, current);
        self.wheel_left = true;
        self.parked.retain(|id, _| view.has_session(SessionId(*id)));
        // 2. The view of the repository to show: as it was left with a dialog, else a new one.
        let parked = current.and_then(|id| self.parked.remove(&id));
        let next = parked.unwrap_or_else(|| {
            self.made += 1;
            BrowseState {
                view: self.made,
                ..BrowseState::default()
            }
        });
        let mut before = std::mem::replace(state, next);
        // 3. What belongs to the window and not to the repository goes along.
        state.toolbar.sheet = std::mem::take(&mut before.toolbar.sheet);
        state.toolbar.toasts = std::mem::take(&mut before.toolbar.toasts);
        state.toolbar.settings = std::mem::take(&mut before.toolbar.settings);
        state.toolbar.command_log_asked |= before.toolbar.command_log_asked;
        // 4. A dialog that is open waits for the person to come back.
        if let Some(id) = left.filter(|id| dialog_open && view.has_session(SessionId(*id))) {
            self.parked.insert(id, before);
        }
    }

    /// Takes away what is left of a wheel turn made over the repository that was left, so it does not scroll the one shown now. Call it once
    /// in a frame, before anything is drawn.
    pub fn drop_leftover_wheel(&mut self, ctx: &egui::Context) {
        if !self.wheel_left {
            return;
        }
        // The toolkit hands a turn out over some frames (`smooth_scroll_delta`); `raw_scroll_delta` is only set by a new turn, which is meant
        // for what is on screen.
        self.wheel_left = ctx.input_mut(|i| {
            let left = i.raw_scroll_delta == egui::Vec2::ZERO && i.smooth_scroll_delta != egui::Vec2::ZERO;
            if left {
                i.smooth_scroll_delta = egui::Vec2::ZERO;
            }
            left
        });
    }
}

impl BrowseState {
    /// The answer to a dialog's question for a file to write (`None`: the pick was cancelled).
    pub fn deliver_save_file(&mut self, path: Option<String>) {
        self.toolbar.branch_dialogs.deliver_save_file(path);
    }

    /// The answer to a Browse button of the Settings dialog (`None`: the pick was cancelled).
    pub fn deliver_file(&mut self, path: Option<String>) {
        crate::settings_dialog::deliver_file(&mut self.toolbar.settings, path);
    }

    /// The answer to a Browse of the Create worktree sheet (`None`: the pick was cancelled).
    pub fn deliver_folder(&mut self, path: Option<String>) {
        self.toolbar.branch_dialogs.deliver_folder(path);
    }

    fn columns(&mut self) -> &[GridColumn] {
        if self.columns.is_empty() {
            self.columns = vec![
                GridColumn {
                    id: "message".into(),
                    title: "Message".into(),
                    width: 520.0,
                },
                GridColumn {
                    id: "author".into(),
                    title: "Author".into(),
                    width: 180.0,
                },
                GridColumn {
                    id: "date".into(),
                    title: "Date".into(),
                    width: 150.0,
                },
            ];
        }
        &self.columns
    }
}

/// The `revisions.load` params of the grid's default query (`defaultGridRevisionFilter`): every branch (so a stash entry and
/// its index commit are rows too), merges included, one page of 1000, message previews only.
pub fn grid_load_params() -> serde_json::Value {
    serde_json::json!({
        "filter": {
            "allBranches": true,
            "firstParentOnly": false,
            "maxCount": 1000,
            "previewBodies": true
        }
    })
}

/// `YYYY-MM-DD HH:MM` (UTC) of unix seconds; the original shows local time, which needs a time-zone source (later step).
pub fn format_date(unix_seconds: i64) -> String {
    // 1. Civil-from-days (Howard Hinnant), no time-zone database needed for UTC.
    let days = unix_seconds.div_euclid(86_400);
    let secs = unix_seconds.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        secs / 3600,
        (secs % 3600) / 60
    )
}

/// The first visit of a session asks the kernel for what the window shows: the history, the status and the refs (once).
pub fn request_first_visit(state: &mut BrowseState, session: SessionId, out: &mut Vec<Intent>) {
    // 1. Only the first time the session is drawn (the answers arrive through the kernel).
    if state.requested.insert(session.0) {
        out.push(Intent::Run {
            id: "revisions.load".into(),
            params: grid_load_params(),
            repo: Some(session.0),
        });
        // The toolbar's branch pill and Commit count come from the status; read it on the first visit too.
        out.push(Intent::Run {
            id: "status.refresh".into(),
            params: serde_json::json!({}),
            repo: Some(session.0),
        });
        // The left panel's branches, remotes, tags, stashes, worktrees and submodules come from the refs and the overview.
        out.push(Intent::Run {
            id: "refs.load".into(),
            // Why: `refs.load` takes `()`, which serde reads only from null; `{}` is rejected by the kernel.
            params: serde_json::Value::Null,
            repo: Some(session.0),
        });
    }
}

/// Draws the grid of `session`; asks for the first page once.
pub fn browse(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut BrowseState,
    out: &mut Vec<Intent>,
) {
    // 1. The first visit asks for the data.
    request_first_visit(state, session, out);
    // 2. Rows come from the session's page; before it arrives the grid is empty.
    let page = view
        .session::<RevisionsState>(session)
        .and_then(|r| r.page().cloned());
    let revisions = page.map(|p| p.revisions).unwrap_or_default();
    state.columns();
    let columns = state.columns.clone();
    let selection = state.selection.clone();
    let spec = GridSpec {
        row_count: revisions.len(),
        row_height: 22.0,
        columns: &columns,
        selected: &selection,
        show_header: true,
        multi: true,
        test_id: "revision-grid",
    };
    let events = virtual_grid(ui, &spec, |ui, column, index, _row| {
        let Some(revision) = revisions.get(index) else {
            return;
        };
        match column {
            0 => {
                let response = ui.label(&revision.subject);
                tag(ui.ctx(), &response, Some("row-commit"));
                name(ui.ctx(), &response, &revision.subject);
            }
            1 => drop(ui.label(revision.author.as_deref().unwrap_or_default())),
            _ => drop(ui.label(format_date(revision.author_unix_time))),
        }
    });
    if let Some(next) = events.selection {
        state.selection = next;
    }
    if let Some((index, width)) = events.resized {
        if let Some(column) = state.columns.get_mut(index) {
            column.width = width;
        }
    }
}
