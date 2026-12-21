//! The native browse window: the toolbar strip over the left panel | content split (spec: the reference dump
//! `003-browse-commit-selected.layout.json`: `left-panel` 0,52 260x721, `browse-split-bottom` 261,52 1019x721, a 1 px divider
//! between them; `toolbar-toggle-left` hides and shows the panel).

use egui::{Rect, Sense, Stroke, Ui, Vec2};
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::tag;

use crate::browse::{request_first_visit, BrowseState};
use crate::left_panel::{left_panel, PANEL_WIDTH};
use crate::lower_pane::lower_pane;
use crate::native_toolbar::{native_toolbar, BAR_HEIGHT};
use crate::revision_grid::{grid_height, native_grid, splitter_rect, DEFAULT_BOTTOM_HEIGHT};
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

/// Splits `body` (everything under the toolbar): a 260 px panel, a 1 px divider, then the content; the whole body is the
/// content while the panel is hidden.
pub fn body_split(body: Rect, left_hidden: bool) -> BodySplit {
    if left_hidden {
        return BodySplit {
            left: None,
            divider: None,
            content: body,
        };
    }
    let left = Rect::from_min_size(body.min, Vec2::new(PANEL_WIDTH, body.height()));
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
    Rect::from_min_max(egui::pos2(window.min.x, window.min.y + BAR_HEIGHT), window.max)
}

/// What the left panel's and the grid's menus asked of the window: dialogs open in the toolbar's host, the filter is the toolbar's.
fn take_left_asks(state: &mut BrowseState, view: &ReadView<'_>, session: SessionId, out: &mut Vec<Intent>) {
    let mut asks = std::mem::take(&mut state.left.asks);
    asks.append(&mut state.grid.asks);
    for ask in asks {
        match ask {
            crate::left_panel::LeftAsk::Dialog(request) => state.toolbar.branch_dialogs.open(request),
            crate::left_panel::LeftAsk::Push => {
                crate::push_dialog::open(&mut state.toolbar.push, view, session)
            }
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
            crate::left_panel::LeftAsk::CloseRepository(name) => {
                // `closeRepository`: always asks; a yes closes the repository's session.
                let close = Intent::Run {
                    id: "workspace.close".to_owned(),
                    params: serde_json::Value::Null,
                    repo: Some(session.0),
                };
                state
                    .toolbar
                    .confirm
                    .ask(crate::confirm_dialog::close_repository_question(&name, close));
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
        params: serde_json::json!({ "all": true }),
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
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        return;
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
    native_toolbar(ui, view, session, &mut state.toolbar, out);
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
    let body = body_rect(window);
    let split = body_split(body, state.toolbar.left_hidden);
    // 2. The panel and its divider; the split container is a node of its own, as in the reference.
    let container = ui.interact(body, ui.id().with("browse-split-left"), Sense::hover());
    tag(ui.ctx(), &container, Some("browse-split-left"));
    if let (Some(left), Some(divider)) = (split.left, split.divider) {
        left_panel(ui, view, session, left, &mut state.left, out);
        take_left_asks(state, view, session, out);
        let d = Design::of(ui.visuals().dark_mode);
        ui.painter().vline(
            divider.center().x,
            divider.y_range(),
            Stroke::new(1.0_f32, d.separator),
        );
    }
    // 3. The content: a node of its own, and the session's first visit asks for the data.
    let content = ui.interact(split.content, ui.id().with("browse-split-bottom"), Sense::hover());
    tag(ui.ctx(), &content, Some("browse-split-bottom"));
    request_first_visit(state, session, out);
    // 4. The content area is the content surface (white in the light theme) under the grid and the lower pane alike.
    let d = Design::of(ui.visuals().dark_mode);
    ui.painter().rect_filled(split.content, 0.0, d.content);
    // 5. The revision grid takes what the lower pane (a later card) leaves, at the top of the content.
    let grid = Rect::from_min_size(
        split.content.min,
        Vec2::new(
            split.content.width(),
            grid_height(split.content.height(), DEFAULT_BOTTOM_HEIGHT),
        ),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("browse-content")
            .max_rect(split.content),
    );
    native_grid(&mut child, view, session, grid, &mut state.grid, out);
    // 6. The split's 1 px handle under the grid, in the same rule colour as the panel's divider.
    let handle = splitter_rect(split.content, DEFAULT_BOTTOM_HEIGHT);
    ui.painter().rect_filled(handle, 0.0, d.separator);
    // 7. The lower pane fills what is left under the handle, and follows the grid's first selected row.
    let pane = Rect::from_min_max(egui::pos2(split.content.min.x, handle.max.y), split.content.max);
    let primary = state.grid.primary.clone();
    lower_pane(ui, view, session, pane, primary.as_ref(), &mut state.lower, out);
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

    /// Spec (dump): with the panel shown the content is `browse-split-bottom` at 261,52 1019x721, the panel 260 wide and the
    /// divider the 1 px column between.
    #[test]
    fn the_content_starts_after_the_panel_and_its_divider() {
        let split = body_split(body(), false);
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
        let split = body_split(body(), true);
        assert_eq!(split.left, None);
        assert_eq!(split.divider, None);
        assert_eq!(split.content, body());
    }
}
