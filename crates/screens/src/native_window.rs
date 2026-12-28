//! The native browse window: the toolbar strip over the left panel | content split (spec: the reference dump
//! `003-browse-commit-selected.layout.json`: `left-panel` 0,52 260x721, `browse-split-bottom` 261,52 1019x721, a 1 px divider
//! between them; `toolbar-toggle-left` hides and shows the panel).

use egui::{Rect, Sense, Stroke, Ui, Vec2};
use gx_kernel::{ReadView, SessionId};
use gx_menu_model::InfoPosition;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::tag;

use crate::browse::{request_first_visit, BrowseState};
use crate::left_panel::left_panel;
use crate::lower_pane::lower_pane;
use crate::native_toolbar::{native_toolbar, BAR_HEIGHT};
use crate::revision_grid::{grid_height, native_grid, splitter_rect};
use crate::splits::{splitter, Bar, Split};
use crate::Intent;

/// The areas under the toolbar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodySplit {
    /// The left panel; `None` while it is hidden.
    pub left: Option<Rect>,
    /// The 1 px column between the panel and the content.
    pub divider: Option<Rect>,
    /// The content area (the grid and, later, the lower tabs).
    pub content: Rect,
}

/// Splits `body` (everything under the toolbar): a panel `left_width` wide (260 px until it is dragged), a 1 px divider, then the
/// content; the whole body is the content while the panel is hidden.
pub fn body_split(body: Rect, left_hidden: bool, left_width: f32) -> BodySplit {
    if left_hidden {
        return BodySplit {
            left: None,
            divider: None,
            content: body,
        };
    }
    let left = Rect::from_min_size(body.min, Vec2::new(left_width, body.height()));
    let divider = Rect::from_min_size(left.right_top(), Vec2::new(1.0, body.height()));
    let content = Rect::from_min_max(divider.right_top(), body.max);
    BodySplit {
        left: Some(left),
        divider: Some(divider),
        content,
    }
}

/// Everything under the toolbar strip of `window`: the strip is `BAR_HEIGHT` high and the body follows directly, with none of the
/// layout's item spacing in between (the reference's `browse-split-left` starts at y=52).
pub fn body_rect(window: Rect) -> Rect {
    body_rect_below(window, 0.0)
}

/// [`body_rect`] when a banner of `banner` points high sits between the strip and the body (`<Banners />` before `.browse-main`).
pub fn body_rect_below(window: Rect, banner: f32) -> Rect {
    Rect::from_min_max(
        egui::pos2(window.min.x, window.min.y + BAR_HEIGHT + banner),
        window.max,
    )
}

/// The grid's area divided for the details beside it.
#[derive(Clone, Copy)]
struct InfoSplit {
    grid: Rect,
    line: Rect,
    pane: Rect,
}

/// The details `size` px wide at the left or the right of `area`, a 1 px line, and the grid in what is left.
fn info_beside(area: Rect, left: bool, size: f32) -> InfoSplit {
    if left {
        let (pane, rest) = area.split_left_right_at_x(area.min.x + size);
        let (line, grid) = rest.split_left_right_at_x(rest.min.x + 1.0);
        InfoSplit { grid, line, pane }
    } else {
        let (rest, pane) = area.split_left_right_at_x(area.max.x - size);
        let (grid, line) = rest.split_left_right_at_x(rest.max.x - 1.0);
        InfoSplit { grid, line, pane }
    }
}

/// What the left panel's and the grid's menus asked of the window: dialogs open in the toolbar's host, the filter is the toolbar's.
fn take_left_asks(state: &mut BrowseState, view: &ReadView<'_>, session: SessionId, out: &mut Vec<Intent>) {
    let mut asks = std::mem::take(&mut state.left.asks);
    asks.append(&mut state.grid.asks);
    for ask in asks {
        match ask {
            crate::left_panel::LeftAsk::Dialog(request) => {
                state.toolbar.branch_dialogs.open(request);
                // The Archive dialog suggests a file named after the repository's folder.
                state
                    .toolbar
                    .branch_dialogs
                    .set_repository(gx_feature_workspace::current_path(view));
            }
            crate::left_panel::LeftAsk::Push => {
                crate::push_dialog::open(&mut state.toolbar.push, view, session)
            }
            // The same as the toolbar's Commit button: the dialog opens and the author the strip shows is asked of core.
            crate::left_panel::LeftAsk::Commit => crate::commit_dialog::open(
                &mut state.toolbar.commit_dialog,
                gx_feature_workspace::current_path(view).as_deref(),
                view,
                session,
                out,
            ),
            crate::left_panel::LeftAsk::DropStash(name) => {
                // `stashDrop`: asks unless the setting is off, then drops (core refuses a drop that was not confirmed).
                let (question, message) = crate::stash_dialog::drop_question(&name);
                let drop = Intent::Run {
                    id: "stash.drop".to_owned(),
                    params: crate::stash_dialog::name_params(&name, true),
                    repo: Some(session.0),
                };
                if crate::confirm_dialog::is_asked(view, crate::confirm_dialog::Asking::DropStash) {
                    state.toolbar.confirm.ask(crate::confirm_dialog::Confirmation {
                        question,
                        message,
                        ok_label: "Drop Stash".to_owned(),
                        cancel_label: "Cancel".to_owned(),
                        danger: true,
                        asking: crate::confirm_dialog::Asking::Always,
                        on_ok: vec![drop],
                        token: None,
                    });
                } else {
                    out.push(drop);
                }
            }
            crate::left_panel::LeftAsk::CloseRepository(id) => {
                let name = crate::left_panel::repo_name_of(view, id);
                // `closeRepository`: always asks; a yes closes the repository's session.
                let close = Intent::Run {
                    id: "workspace.close".to_owned(),
                    params: serde_json::Value::Null,
                    repo: Some(id.0),
                };
                let mut asked = crate::confirm_dialog::close_repository_question(&name, close);
                // Closing the current tab goes to the one opened last among those that stay; with none left the Dashboard shows.
                let next = gx_feature_workspace::list_open(view)
                    .into_iter()
                    .rfind(|(other, _)| *other != id);
                if let Some((_, path)) = next.filter(|_| id == session) {
                    asked
                        .on_ok
                        .push(Intent::run("workspace.open", serde_json::json!({ "path": path })));
                }
                state.toolbar.confirm.ask(asked);
            }
            // `run(title, operation, true)`: the command runs in the process window, which stays up to say Done or the failure.
            crate::left_panel::LeftAsk::Tool { title, params } => {
                crate::process_sheet::begin(&mut state.toolbar.sheet, view, session, title);
                out.push(Intent::Run {
                    id: "repoTools.git".to_owned(),
                    params,
                    repo: Some(session.0),
                });
            }
            // `goToRevision`: selected and scrolled to; older pages are read when it is not on the loaded one.
            crate::left_panel::LeftAsk::GoTo(id) => state.grid.go_to = Some(id),
            // `commands.bisectGood(id)` and the others run as operations that show nothing unless they fail (`run(title, operation)`).
            crate::left_panel::LeftAsk::Reveal(shown) => {
                let overview = view
                    .session::<gx_feature_refs::RefsState>(session)
                    .and_then(|refs| refs.overview());
                let remotes: Vec<String> = overview
                    .iter()
                    .flat_map(|o| o.remotes.iter().map(|r| r.name.clone()))
                    .collect();
                state.left.reveal(&shown, &remotes);
            }
            crate::left_panel::LeftAsk::Bisect { action, revision } => {
                let (params, label) = crate::repo_banner::bisect_call(action, revision.as_deref());
                crate::process_sheet::begin_quiet(&mut state.toolbar.sheet, view, session, label);
                out.push(Intent::Run {
                    id: "history.bisect".to_owned(),
                    params,
                    repo: Some(session.0),
                });
            }
            crate::left_panel::LeftAsk::Filter(name) => {
                // "Filter for selected": the grid shows the history of that ref only.
                state.toolbar.filter.branches = crate::browse_filter::Branches::Filtered;
                state.toolbar.filter.branch_filter = name;
                out.push(Intent::Run {
                    id: "revisions.load".to_owned(),
                    params: crate::browse_filter::load_params(&state.toolbar.filter),
                    repo: Some(session.0),
                });
            }
        }
    }
}

/// The ids of the operations of `session` that run and that ended.
fn operation_ids(view: &ReadView<'_>, session: SessionId) -> (Vec<String>, Vec<String>) {
    view.session::<gx_feature_operations::OperationsState>(session)
        .map_or((Vec::new(), Vec::new()), |ops| {
            (
                ops.running().iter().map(|r| r.id.clone()).collect(),
                ops.finished().iter().map(|f| f.id.clone()).collect(),
            )
        })
}

/// The press of Refresh (`refreshAndFocusHead`): fetch every remote and ask the grid to select HEAD once the reload has arrived.
fn start_refresh(
    state: &mut BrowseState,
    view: &ReadView<'_>,
    session: SessionId,
    now: f64,
    out: &mut Vec<Intent>,
) {
    // 1. A second press while the first is still fetching would only queue another round trip to the remotes.
    if state.refresh.is_some() {
        return;
    }
    // 2. What exists now is not this Refresh's fetch.
    let (running, finished) = operation_ids(view, session);
    state.refresh = Some(crate::refresh::PendingRefresh::begin(
        running.into_iter().chain(finished).collect(),
        now,
    ));
    // 3. `git fetch --all`: remote-tracking refs only, nothing is merged and the branch does not move.
    out.push(Intent::Run {
        id: "remote.fetch".to_owned(),
        // The Refresh button's own fetch is not the person's: no fetch scripts around it.
        params: serde_json::json!({ "all": true, "scripts": false }),
        repo: Some(session.0),
    });
    crate::revision_grid::request_head_jump(&mut state.grid, view, session);
}

/// A Refresh waiting for its fetch: when the fetch ended (however it ended) everything is read again, so that a remote that cannot be
/// reached still refreshes what is local.
fn follow_refresh(
    ctx: &egui::Context,
    state: &mut BrowseState,
    view: &ReadView<'_>,
    session: SessionId,
    now: f64,
    out: &mut Vec<Intent>,
) {
    let Some(pending) = state.refresh.as_ref() else {
        return;
    };
    let (running, finished) = operation_ids(view, session);
    if pending.step(&running, &finished, now) == crate::refresh::Step::Wait {
        // The fetch may take seconds: look again soon, whether or not anything else draws.
        gx_ui_kit::repaint::while_waiting(ctx);
        return;
    }
    // The fetch failed: said in a notice, without a dialog (`silentFailure`).
    let failed = view
        .session::<gx_feature_operations::OperationsState>(session)
        .is_some_and(|ops| {
            ops.finished()
                .iter()
                .any(|f| pending.is_new(&f.id) && f.outcome == gx_feature_operations::Outcome::Failed)
        });
    if failed {
        let tone = crate::toast::Tone::Warning;
        state
            .toolbar
            .toasts
            .notify(crate::refresh::FETCH_FAILED, tone, now);
    }
    state.refresh = None;
    // `refresh()`: the history, the refs, the overview and the status are read again; a manual reason is "anything may differ".
    let on_repo = |id: &str, params: serde_json::Value| Intent::Run {
        id: id.to_owned(),
        params,
        repo: Some(session.0),
    };
    out.push(on_repo(
        "status.repoChanged",
        serde_json::json!({ "reason": "manual" }),
    ));
    // Forced: a refresh the person asked for must not answer with a snapshot read under 30 s ago (`getStatus` is `refresh(true)`).
    out.push(on_repo("status.refresh", serde_json::json!({ "force": true })));
}

/// Draws the toolbar, the left panel and the content of `session`.
pub fn native_window(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut BrowseState,
    out: &mut Vec<Intent>,
) {
    let window = ui.max_rect();
    // 0a. What the window remembers: the two sizes now, and once the panel's visibility, the lower pane's tab and the categories.
    let BrowseState {
        layout,
        toolbar,
        lower,
        left,
        ..
    } = state;
    layout.read(view, |remembered| {
        toolbar.left_hidden = !remembered.left_shown;
        lower.tab = remembered.tab;
        left.sidebar.set_hidden(remembered.hidden_categories);
    });
    // 0b. A shortcut of the window runs before anything is drawn, so what it opens is drawn in this frame; its key is taken out of the
    //     input, so no widget reads it as well.
    if let Some(command) = crate::hotkey_dispatch::take_command(ui.ctx(), view) {
        if crate::hotkey_dispatch::run(command, state, view, session, out) {
            ui.ctx().request_repaint();
        }
    }
    // ⌘K turns Smart search on and takes the field, unless a binding of the person's used the press or a dialog is open
    // (`use-search-chord.ts`).
    if !gx_ui_kit::widgets::sheet::dialog_is_open(ui.ctx())
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K))
    {
        state.toolbar.smart = true;
        state.toolbar.focus_filter = true;
    }
    native_toolbar(ui, view, session, &mut state.toolbar, out);
    // A change of what the plain field asks for reads the history again (`toRevisionFilter`).
    let toolbar = &mut state.toolbar;
    let before = crate::browse_filter::load_params(&toolbar.filter);
    let options = gx_revision_filter::TextMatchOptions {
        match_case: toolbar.match_case,
        whole_word: toolbar.whole_word,
        regex: toolbar.regex,
    };
    toolbar.filter.set_text(&toolbar.query, toolbar.smart, &options);
    let after = crate::browse_filter::load_params(&toolbar.filter);
    if after != before {
        out.push(Intent::Run {
            id: "revisions.load".to_owned(),
            params: after,
            repo: Some(session.0),
        });
    }
    // The Go to commit sheet found its commit: the grid selects it and brings it into view.
    if let Some(id) = state.toolbar.branch_dialogs.go_to_target.take() {
        state.grid.go_to = Some(id);
    }
    // 0c. The script buttons under the toolbar; everything below starts under them.
    let strip = crate::scripts_strip::show(
        ui,
        view,
        egui::pos2(window.min.x, window.min.y + BAR_HEIGHT),
        window.width(),
        &state.grid.selected,
        &mut state.toolbar.script_run,
        out,
    );
    // 0a. The in-progress banner right under the strips; the body starts under it. Its "Resolve…" opens the conflicts resolver.
    let toolbar = &mut state.toolbar;
    let mut dialogs = crate::repo_banner::Dialogs {
        confirm: &mut toolbar.confirm,
        sheet: &mut toolbar.sheet,
    };
    let banner = crate::repo_banner::show(
        ui,
        view,
        session,
        &mut toolbar.banner,
        &mut dialogs,
        egui::pos2(window.min.x, window.min.y + BAR_HEIGHT + strip),
        out,
    );
    if std::mem::take(&mut toolbar.banner.resolve_asked) {
        crate::conflicts_dialog::open(&mut toolbar.resolver, view, session, out);
    }
    // 0. Refresh: fetch every remote, wait for it, reload, and go back to HEAD; focus: look once at what the watcher may have missed.
    let (now, focused) = ui.ctx().input(|i| (i.time, i.focused));
    if std::mem::take(&mut state.toolbar.refresh_pressed) {
        start_refresh(state, view, session, now, out);
    }
    follow_refresh(ui.ctx(), state, view, session, now, out);
    if state.focus.frame(focused, (now * 1000.0) as u64) {
        out.push(Intent::Run {
            id: "status.checkNow".to_owned(),
            params: serde_json::Value::Null,
            repo: Some(session.0),
        });
    }
    // 1. Everything under the toolbar, split into panel | divider | content.
    let body = body_rect_below(window, strip + banner);
    let left_width = state.layout.size(Split::BrowseLeft, body.width());
    let split = body_split(body, state.toolbar.left_hidden, left_width);
    // 2. The panel and its divider; the split container is a node of its own, as in the reference.
    let container = ui.interact(body, ui.id().with("browse-split-left"), Sense::hover());
    tag(ui.ctx(), &container, Some("browse-split-left"));
    if let (Some(left), Some(divider)) = (split.left, split.divider) {
        left_panel(ui, view, session, left, &mut state.left, out);
        let d = Design::of(ui.visuals().dark_mode);
        ui.painter().vline(
            divider.center().x,
            divider.y_range(),
            Stroke::new(1.0_f32, d.separator),
        );
    }
    // What the panel's and the grid's menus (and the keys) asked is taken whether or not the panel is shown: the grid's context menu and
    // the grid's keys open their dialogs through it, and they work with the panel hidden.
    take_left_asks(state, view, session, out);
    // 3. The content: a node of its own, and the session's first visit asks for the data.
    let content = ui.interact(split.content, ui.id().with("browse-split-bottom"), Sense::hover());
    tag(ui.ctx(), &content, Some("browse-split-bottom"));
    request_first_visit(state, session, out);
    // 4. The content area is the content surface (white in the light theme) under the grid and the lower pane alike.
    let d = Design::of(ui.visuals().dark_mode);
    ui.painter().rect_filled(split.content, 0.0, d.content);
    // 5. The revision grid takes what the lower pane leaves, at the top of the content; the lower pane is as high as it was dragged to.
    let bottom = state.layout.size(Split::BrowseBottom, split.content.height());
    // The Smart search hits lie above the grid and take their room from it; a picked hit is selected there.
    let toolbar = &mut state.toolbar;
    let field = crate::search_panel::Field {
        query: &toolbar.query,
        smart: toolbar.smart,
        match_case: toolbar.match_case,
        whole_word: toolbar.whole_word,
        branches: toolbar.filter.branches,
    };
    let (panel, picked) = crate::search_panel::show(
        ui,
        view,
        session,
        &mut toolbar.search_panel,
        &field,
        split.content,
        out,
    );
    if picked.is_some() {
        state.grid.go_to = picked;
    }
    // Hidden, the lower pane leaves its room to the grid (`collapsed`).
    let shown = state.layout.shown;
    let grid_room = if shown.details {
        grid_height(split.content.height(), bottom)
    } else {
        split.content.height()
    };
    let area = Rect::from_min_size(
        split.content.min + Vec2::new(0.0, panel),
        Vec2::new(split.content.width(), (grid_room - panel).max(0.0)),
    );
    // 5a. The commit's details beside the grid (`commitInfoPosition`): a pane of their own instead of the lower pane's first tab.
    let beside = match shown.position {
        InfoPosition::Below => None,
        InfoPosition::Left => Some(Split::BrowseInfoLeft),
        InfoPosition::Right => Some(Split::BrowseInfoRight),
    };
    let info = beside.map(|side| {
        let size = state.layout.size(side, area.width());
        info_beside(area, side == Split::BrowseInfoLeft, size)
    });
    let grid = info.map_or(area, |i| i.grid);
    state.lower.info_beside = info.is_some();
    state.lower.hidden = !shown.details;
    state.grid.columns = shown.columns;
    state.grid.sizing.read(view);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("browse-content")
            .max_rect(split.content),
    );
    // The columns can be wider than the grid beside the details: they end at its edge.
    child.set_clip_rect(child.clip_rect().intersect(grid));
    crate::diff_tab::take_hunk_keys(child.ctx(), view, &mut state.lower.diff);
    state.grid.filter_in_use = state.toolbar.in_use();
    state.toolbar.refreshing = state.refresh.is_some();
    state.grid.limited = state.toolbar.filter.advanced.max_count.is_some();
    native_grid(&mut child, view, session, grid, &mut state.grid, out);
    if let Some(words) = state.grid.notice.take() {
        let now = ui.input(|i| i.time);
        state.toolbar.toasts.notify(words, crate::toast::Tone::Error, now);
    }
    // A double click (`activateRow`): the Commit dialog over the uncommitted rows, the Diff tab for a commit, with the details shown again
    // when they are hidden.
    match state.grid.activated.take() {
        Some(crate::revision_grid::Activated::Uncommitted) => {
            crate::hotkey_dispatch::run(gx_hotkeys_model::HotkeyCommand::Commit, state, view, session, out);
        }
        Some(crate::revision_grid::Activated::Commit) => {
            state.lower.choose_tab(crate::lower_model::LowerTab::Diff, out);
            if !state.layout.shown.details {
                out.push(state.layout.shown.toggle_details());
            }
        }
        None => {}
    }
    // "Clear Filter" of the grid's error view: every filter back to its start (`resetFilters`), and the history read again.
    if std::mem::take(&mut state.grid.clear_filter_asked) {
        state.toolbar.clear_field();
        state.toolbar.filter = crate::browse_filter::BrowseFilter::default();
        out.push(Intent::Run {
            id: "revisions.load".to_owned(),
            params: crate::browse_filter::load_params(&state.toolbar.filter),
            repo: Some(session.0),
        });
    }
    // 6. The split's 1 px handle under the grid, in the same rule colour as the panel's divider.
    let handle = splitter_rect(split.content, bottom);
    if shown.details {
        ui.painter().rect_filled(handle, 0.0, d.separator);
    }
    // 7. The lower pane fills what is left under the handle, and follows the rows picked in the grid.
    let pane = Rect::from_min_max(egui::pos2(split.content.min.x, handle.max.y), split.content.max);
    let primary = state.grid.primary.clone();
    let changes = state.grid.changes.clone();
    if shown.details {
        lower_pane(
            ui,
            view,
            session,
            pane,
            primary.as_ref(),
            changes.as_ref(),
            &mut state.lower,
            out,
        );
    }
    // A parent or a child chip of the commit's details: the grid goes there in the next frame.
    if state.lower.go_to.is_some() {
        state.grid.go_to = state.lower.go_to.take();
    }
    crate::lower_pane::dialogs(ui, view, session, &mut state.lower, out);
    if let Some(info) = &info {
        ui.painter().rect_filled(info.line, 0.0, d.separator);
        crate::lower_pane::info_pane(
            ui,
            view,
            session,
            info.pane,
            primary.as_ref(),
            &mut state.lower,
            out,
        );
    }
    // What an apply from the Diff tab could not do.
    if let Some(words) = state.lower.diff.notice.take() {
        let now = ui.input(|i| i.time);
        state.toolbar.toasts.notify(words, crate::toast::Tone::Error, now);
    }
    ask_discard(view, session, state, out);
    // A row of the Diff tab's file menu that opens a dialog of the window.
    if let Some((pick, path, commit)) = state.lower.diff.asked.take() {
        use crate::diff_file_menu::Pick;
        match pick {
            // Silent when it works; a tool that fails or is missing shows what git said.
            Pick::Difftool => {
                use crate::diff_file_menu::{difftool_params, Source};
                let source = match (&commit, changes.as_ref()) {
                    (Some(id), _) => Source::Commit(id),
                    (None, Some(crate::revision_grid::Primary::Index(_))) => Source::Index,
                    (None, Some(crate::revision_grid::Primary::Compare { from, to })) => {
                        Source::Compare { from, to }
                    }
                    _ => Source::Worktree,
                };
                crate::process_sheet::begin_quiet(&mut state.toolbar.sheet, view, session, "Difftool");
                out.push(Intent::Run {
                    id: "external.difftool".to_owned(),
                    params: difftool_params(source, &path),
                    repo: Some(session.0),
                });
            }
            // A commit's file as it was then, any other as it is on disk; the window shows the preview when it is ready.
            Pick::QuickLook => out.push(Intent::Run {
                id: "external.quickLook".to_owned(),
                params: serde_json::json!({ "path": path, "revision": commit }),
                repo: Some(session.0),
            }),
            // The file as it is on disk; one that is not there any more is said (`notify("Could not open the file.", "error")`).
            Pick::Open => {
                let there = gx_feature_workspace::current_path(view)
                    .is_some_and(|repo| std::path::Path::new(&repo).join(&path).exists());
                if there {
                    out.push(Intent::Run {
                        id: "external.openPath".to_owned(),
                        params: serde_json::json!({ "path": path }),
                        repo: Some(session.0),
                    });
                } else {
                    let now = ui.input(|i| i.time);
                    let words = "Could not open the file.".to_owned();
                    state.toolbar.toasts.notify(words, crate::toast::Tone::Error, now);
                }
            }
            Pick::Reset => state
                .toolbar
                .branch_dialogs
                .open(crate::branch_dialogs::Request::ResetChanges {
                    paths: Some(vec![path]),
                }),
            Pick::Ignore => state
                .toolbar
                .branch_dialogs
                .open(crate::branch_dialogs::Request::Ignore { paths: vec![path] }),
            Pick::History => {
                state.lower.tree.history = Some(crate::file_history_dialog::FileHistoryState::new(&path));
            }
            Pick::Blame => {
                state.lower.tree.blame = Some(crate::blame_dialog::BlameState::new(&path, commit.as_deref()));
            }
            _ => {}
        }
        ui.ctx().request_repaint();
    }
    // 7a. The File history dialog opened from the File tree's header lies over the window; it starts reverts and cherry picks through the
    //     window's process sheet.
    crate::file_history_dialog::show(
        ui.ctx(),
        view,
        session,
        &mut state.lower.tree.history,
        &mut state.toolbar.sheet,
        out,
    );
    // 8. The two splitters, over everything: the lines between the panes with a grab area on both sides (the panel's is not there
    //    while the panel is hidden).
    let d = Design::of(ui.visuals().dark_mode);
    let bars = [
        split.divider.map(|line| Bar {
            split: Split::BrowseLeft,
            line,
            start: body.min.x,
            total: body.width(),
        }),
        shown.details.then_some(Bar {
            split: Split::BrowseBottom,
            line: handle,
            start: split.content.min.y,
            total: split.content.height(),
        }),
        beside.zip(info).map(|(split, info)| Bar {
            split,
            line: info.line,
            start: area.min.x,
            total: area.width(),
        }),
    ];
    for bar in bars.into_iter().flatten() {
        let remembered = state.layout.remembered(bar.split);
        splitter(ui, &d, state.layout.resize_mut(), remembered, out, &bar);
    }
}

/// Names the "Discard this hunk?" question for its answer.
const DISCARD_HUNK: &str = "discard-hunk";

/// "Discard hunk" of the Diff tab: always asks (the change cannot be recovered), then takes the hunk out of the working tree.
fn ask_discard(view: &ReadView<'_>, session: SessionId, state: &mut BrowseState, out: &mut Vec<Intent>) {
    // 1. The question that ended: only a yes runs, and the patch is forgotten either way.
    if let Some(answer) = state.toolbar.confirm.take_answer(DISCARD_HUNK) {
        let asked = state.lower.diff.discard_asked.take();
        if let (crate::confirm_dialog::Answer::Yes, Some((_, patch))) = (answer, asked) {
            state.lower.diff.discard(view, session, &patch, out);
        }
        return;
    }
    // 2. A new one.
    if state.toolbar.confirm.is_open() {
        return;
    }
    let Some((path, _)) = &state.lower.diff.discard_asked else {
        return;
    };
    state.toolbar.confirm.ask(crate::confirm_dialog::Confirmation {
        question: "Discard this hunk?".to_owned(),
        message: format!(
            "The changes in this hunk of {path} are removed from your working tree. This cannot be undone."
        ),
        ok_label: "Discard Hunk".to_owned(),
        cancel_label: "Cancel".to_owned(),
        danger: true,
        asking: crate::confirm_dialog::Asking::Always,
        on_ok: Vec::new(),
        token: Some(DISCARD_HUNK),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body() -> Rect {
        Rect::from_min_max(egui::pos2(0.0, 52.0), egui::pos2(1280.0, 773.0))
    }

    /// Spec (dump): the body starts right under the 52 px strip, whatever the layout's item spacing is: `browse-split-left` is
    /// 0,52 1280x721 in a 1280x773 window.
    #[test]
    fn the_body_starts_at_the_bottom_of_the_strip() {
        let window = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1280.0, 773.0));
        assert_eq!(body_rect(window), body());
    }

    /// Spec (`.browse-window` is a column: toolbars, `<Banners />`, `.browse-main`): a banner pushes the body down by its own height,
    /// and no banner leaves the body where the reference has it.
    #[test]
    fn a_banner_pushes_the_body_down_by_its_height() {
        let window = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1280.0, 773.0));
        assert_eq!(body_rect_below(window, 0.0), body());
        let below = body_rect_below(window, 48.0);
        assert_eq!([below.min.y, below.height()], [100.0, 673.0]);
    }

    /// Spec (dump): with the panel shown the content is `browse-split-bottom` at 261,52 1019x721, the panel 260 wide and the
    /// divider the 1 px column between.
    #[test]
    fn the_content_starts_after_the_panel_and_its_divider() {
        let split = body_split(body(), false, 260.0);
        let content = split.content;
        assert_eq!(
            [content.min.x, content.min.y, content.width(), content.height()],
            [261.0, 52.0, 1019.0, 721.0]
        );
        assert_eq!(split.left.expect("panel").width(), 260.0);
        assert_eq!(split.divider.expect("divider").width(), 1.0);
    }

    /// Spec (`native-toolbar.test.ts`): the sidebar toggle hides the panel; the content then takes the whole body.
    #[test]
    fn a_hidden_panel_gives_its_width_to_the_content() {
        let split = body_split(body(), true, 260.0);
        assert_eq!(split.left, None);
        assert_eq!(split.divider, None);
        assert_eq!(split.content, body());
    }
}
