//! The native left panel (spec: `apps/desktop/src/renderer/browse/left-panel/repo-objects-tree.tsx` and
//! `apps/desktop/src/renderer/mac.css` "Sidebar (left panel)"; pictures `003-browse-commit-selected`).
//!
//! From top to bottom: the repository tab and the dashed "Open another repo..." chip, the filter field, the tree of refs
//! (rows come from [`crate::sidebar_model`]), and the footer of category toggles. Positions are pure functions of the
//! panel's rectangle, tested against the reference dump; drawing and intents follow them.

use std::collections::BTreeSet;

use egui::{Rect, Sense, Ui, Vec2};
use gx_contracts::RepoSessionInfo;
use gx_feature_refs::RefsState;
use gx_git_model::models::{GitRef, RefKind};
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::{designed_width, weight_family};
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::tag;
use gx_ui_kit::widgets::native::{native_button_at, search_input_sized, NativeButton};
use gx_ui_kit::widgets::sidebar::{
    add_chip, ellipsize, footer_toggle, repo_tab, tree_row, RowTone, TreeRow, HEADER_GAP, HEADER_HEIGHT,
    ROW_HEIGHT,
};
use gx_ui_kit::widgets::tree_view::{tree_keys, KeyRow, TreeMove};

use crate::dashboard::repo_name;
use crate::native_toolbar::toggle_tip as tip;
use crate::sidebar_model::{rows, Root, Row, RowKind, SidebarInput, SidebarState};
use crate::Intent;

/// The panel's width; the split divider is the 1 px column at x=260 and the content starts at x=261.
pub const PANEL_WIDTH: f32 = 260.0;

/// `.left-panel { padding: 10px 0 0 }`.
const PAD_TOP: f32 = 10.0;
/// `.repo-tab-list { gap: 3px; padding: 6px 8px 10px }`.
const TAB_LIST_PAD_TOP: f32 = 6.0;
const TAB_LIST_PAD_X: f32 = 8.0;
const TAB_LIST_PAD_BOTTOM: f32 = 10.0;
const TAB_HEIGHT: f32 = 32.0;
const TAB_GAP: f32 = 3.0;
/// `.left-panel-filter { height: 24px; margin: 0 10px 6px }`.
const SEARCH_HEIGHT: f32 = 24.0;
const SEARCH_MARGIN_X: f32 = 10.0;
const SEARCH_MARGIN_BOTTOM: f32 = 6.0;
/// `.left-panel-footer { padding: 6px 8px; border-top: 1px }` around 22 px toggles with a 4 px gap.
const FOOTER_HEIGHT: f32 = 35.0;
const FOOTER_PAD_X: f32 = 8.0;
const FOOTER_PAD_TOP: f32 = 7.0;
const TOGGLE_SIZE: f32 = 22.0;
const TOGGLE_GAP: f32 = 4.0;
/// The empty-section message's size: the dump's computed font of `left-panel-empty-*` is 12.5px.
const EMPTY_FONT: f32 = 12.5;
/// The empty row's button (`.ui-button-sm` + `.left-panel-empty-action`): 34 x 26.
const EMPTY_BUTTON: Vec2 = Vec2::new(34.0, 26.0);
/// `.ui-tree-row { padding-right: 6px }` and `.left-panel-empty-section { padding: 0 10px 0 0; gap: 6px 10px }`.
const ROW_PAD_RIGHT: f32 = 6.0;
const EMPTY_PAD_RIGHT: f32 = 10.0;
const EMPTY_GAP: f32 = 10.0;

/// Where the regions of the panel sit.
#[derive(Clone, Copy, Debug)]
pub struct PanelLayout {
    pub panel: Rect,
    pub tab_list: Rect,
    /// The first repository tab; the others follow it ([`PanelLayout::tab_at`]).
    pub tab: Rect,
    pub add: Rect,
    pub search: Rect,
    pub tree: Rect,
    pub footer: Rect,
    pub toggles: [Rect; 6],
}

/// Lays the panel's regions out inside `panel` (260 wide).
pub fn panel_layout(panel: Rect, tabs: usize) -> PanelLayout {
    let width = panel.width();
    // 1. The tab list: 6 px, the tabs and the chip 3 px apart, 10 px, under the panel's 10 px top padding.
    let list_top = panel.min.y + PAD_TOP;
    let list_height =
        TAB_LIST_PAD_TOP + tabs as f32 * (TAB_HEIGHT + TAB_GAP) + TAB_HEIGHT + TAB_LIST_PAD_BOTTOM;
    let tab_list = Rect::from_min_size(egui::pos2(panel.min.x, list_top), Vec2::new(width, list_height));
    let chip = |top: f32| {
        Rect::from_min_size(
            egui::pos2(panel.min.x + TAB_LIST_PAD_X, top),
            Vec2::new(width - 2.0 * TAB_LIST_PAD_X, TAB_HEIGHT),
        )
    };
    let tab = chip(list_top + TAB_LIST_PAD_TOP);
    let add = chip(tab.min.y + tabs as f32 * (TAB_HEIGHT + TAB_GAP));
    // 2. The filter field right under the list; the tree starts 6 px below it.
    let search = Rect::from_min_size(
        egui::pos2(panel.min.x + SEARCH_MARGIN_X, tab_list.max.y),
        Vec2::new(width - 2.0 * SEARCH_MARGIN_X, SEARCH_HEIGHT),
    );
    let footer = Rect::from_min_max(egui::pos2(panel.min.x, panel.max.y - FOOTER_HEIGHT), panel.max);
    let tree = Rect::from_min_max(
        egui::pos2(panel.min.x, search.max.y + SEARCH_MARGIN_BOTTOM),
        egui::pos2(panel.max.x, footer.min.y),
    );
    // 3. The six toggles, left to right inside the footer.
    let toggles = std::array::from_fn(|i| {
        Rect::from_min_size(
            egui::pos2(
                footer.min.x + FOOTER_PAD_X + i as f32 * (TOGGLE_SIZE + TOGGLE_GAP),
                footer.min.y + FOOTER_PAD_TOP,
            ),
            Vec2::splat(TOGGLE_SIZE),
        )
    });
    PanelLayout {
        panel,
        tab_list,
        tab,
        add,
        search,
        tree,
        footer,
        toggles,
    }
}

impl PanelLayout {
    /// The rectangle of repository tab `index`.
    pub fn tab_at(&self, index: usize) -> Rect {
        self.tab
            .translate(Vec2::new(0.0, index as f32 * (TAB_HEIGHT + TAB_GAP)))
    }
}

/// The vertical flow of the tree: a band per row, and how tall the whole content is.
pub struct TreeFlow {
    pub bands: Vec<Rect>,
    pub content_height: f32,
}

/// Stacks `rows` from the top of `tree`: a section header is 24 px with 8 px above it, any other row 29 px.
pub fn tree_flow(tree: Rect, rows: &[Row]) -> TreeFlow {
    let mut y = tree.min.y;
    let mut bands = Vec::with_capacity(rows.len());
    for row in rows {
        let header = matches!(row.kind, RowKind::Root(_));
        if header {
            y += HEADER_GAP;
        }
        let height = if header { HEADER_HEIGHT } else { ROW_HEIGHT };
        bands.push(Rect::from_min_size(
            egui::pos2(tree.min.x, y),
            Vec2::new(tree.width(), height),
        ));
        y += height;
    }
    TreeFlow {
        bands,
        content_height: y - tree.min.y,
    }
}

/// Where the parts of an empty-section row sit.
#[derive(Clone, Copy, Debug)]
pub struct EmptyParts {
    pub message_x: f32,
    /// How wide the message may be before it is cut.
    pub message_max: f32,
    pub button: Rect,
}

/// The message starts where a label would; the button follows the message by 10 px, but never passes the row's right edge
/// (row margin 6, row padding 6, section padding 10), so a long message is cut instead.
pub fn empty_row_parts(band: Rect, message_width: f32) -> EmptyParts {
    let message_x = gx_ui_kit::widgets::sidebar::row_geometry(band, 1, false).label_x;
    let right = band.max.x - 6.0 - ROW_PAD_RIGHT - EMPTY_PAD_RIGHT;
    let left = (message_x + message_width + EMPTY_GAP).min(right - EMPTY_BUTTON.x);
    let button = Rect::from_min_size(
        egui::pos2(left, band.center().y - EMPTY_BUTTON.y / 2.0),
        EMPTY_BUTTON,
    );
    EmptyParts {
        message_x,
        message_max: button.min.x - EMPTY_GAP - message_x,
        button,
    }
}

/// UI-only state of the left panel.
#[derive(Clone, Debug, Default)]
pub struct LeftPanelState {
    pub sidebar: SidebarState,
    /// The selected node id (`branch:main`); one row at a time.
    pub selected: Option<String>,
    /// The open context menu: the node it belongs to and where it opened (the pointer).
    pub menu: Option<(String, Rect)>,
    /// What a row of a menu asked of the window; the window takes them.
    pub asks: Vec<LeftAsk>,
}

impl LeftPanelState {
    /// Opens what hides the ref's row and selects it (`leftPanelRequest`): the search is emptied, its category shown, and its section,
    /// remote and folders opened. `remotes` tells where a remote's name ends (it may hold a `/`).
    pub fn reveal(&mut self, shown: &crate::grid_menu::PanelRef, remotes: &[String]) {
        use crate::grid_menu::PanelRef;
        use crate::sidebar_model::Root;
        let (root, node, scope, path) = match shown {
            PanelRef::Branch(name) => (
                Root::Branches,
                format!("branch:{name}"),
                "branch".to_owned(),
                name.as_str(),
            ),
            PanelRef::Tag(name) => (Root::Tags, format!("tag:{name}"), "tag".to_owned(), name.as_str()),
            PanelRef::Remote(name) => {
                let of = remotes
                    .iter()
                    .filter_map(|remote| {
                        Some((remote, name.strip_prefix(remote.as_str())?.strip_prefix('/')?))
                    })
                    .max_by_key(|(remote, _)| remote.len());
                let Some((remote, path)) = of else {
                    return;
                };
                self.sidebar.open(&format!("remote:{remote}"));
                (
                    Root::Remotes,
                    format!("remote-branch:{name}"),
                    format!("remote-{remote}"),
                    path,
                )
            }
        };
        self.sidebar.filter.clear();
        self.sidebar.show_category(root);
        self.sidebar.open(&format!("root:{}", root.slug()));
        for (at, _) in path.match_indices('/') {
            self.sidebar.open(&format!("folder:{scope}:{}", &path[..at]));
        }
        self.selected = Some(node);
    }
}

/// What the panel cannot do itself: the dialogs and the filter belong to the toolbar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LeftAsk {
    /// Open this branch dialog.
    Dialog(crate::branch_dialogs::Request),
    /// Open the Push dialog.
    Push,
    /// "Filtered branches" with this ref as the filter.
    Filter(String),
    /// "Drop stash…": the window asks first (it owns the question) and then drops this stash.
    DropStash(String),
    /// A tab's close button: the window asks `Close "<name>"?` first (it owns the question) and then closes that repository.
    CloseRepository(SessionId),
    /// Open the Commit dialog (the uncommitted rows' menu).
    Commit,
    /// A repository tool the window runs with its output in the process window (`run(title, operation, true)`): the title and the
    /// `repoTools.git` parameters.
    Tool {
        title: &'static str,
        params: serde_json::Value,
    },
    /// A branch's or a tag's row was picked: the grid goes to this commit.
    GoTo(String),
    /// "Select in left panel" of the grid's menu: the window shows this ref's row.
    Reveal(crate::grid_menu::PanelRef),
    /// A bisect mark from the grid's menu: the window runs `history.bisect` with this action (and the commit, for good and bad) quietly.
    Bisect {
        action: &'static str,
        revision: Option<String>,
    },
}

/// Roots and folders open and close; they are not selected (`selectable: false` in the original). Empty-section rows are not
/// either: they are messages.
pub fn is_selectable(kind: &RowKind) -> bool {
    !matches!(kind, RowKind::Root(_) | RowKind::Folder | RowKind::Empty(_))
}

/// The commit the grid goes to when node `id` is picked (`handleSelect`, `refForNode`): a local branch's, a remote branch's or a tag's; `None`
/// for the other rows (a remote itself names no commit). The refs are read peeled, so an annotated tag gives its commit, not the tag object.
fn commit_of_node(id: &str, refs: &[GitRef]) -> Option<String> {
    // The part before the first `:` is the kind of row; a ref's name cannot hold a `:`.
    let (scope, name) = id.split_once(':')?;
    let kind = match scope {
        "branch" => RefKind::Head,
        "remote-branch" => RefKind::Remote,
        "tag" => RefKind::Tag,
        _ => return None,
    };
    refs.iter()
        .find(|r| r.kind == kind && !r.is_dereference && r.name == name)
        .map(|r| r.object_id.as_str().to_owned())
}

/// What a double click on node `id` runs (`activateNode`): a local branch is checked out, a stash is applied. The other kinds
/// open dialogs or repositories (later cards).
pub fn activation_intents(id: &str, session: SessionId) -> Vec<Intent> {
    let run = |command: &str, params: serde_json::Value| {
        vec![Intent::Run {
            id: command.to_owned(),
            params,
            repo: Some(session.0),
        }]
    };
    if let Some(name) = id.strip_prefix("branch:") {
        return run("branches.checkoutBranch", serde_json::json!({ "name": name }));
    }
    if let Some(selector) = id.strip_prefix("stash:") {
        return run("stash.apply", serde_json::json!({ "name": selector }));
    }
    Vec::new()
}

/// The icon of a row's kind (`repo-objects-tree.tsx` node icons).
fn row_icon(kind: &RowKind) -> Option<&'static str> {
    match kind {
        RowKind::Root(_) => None,
        RowKind::Folder => Some("folder"),
        RowKind::Remote => Some("branch-remote"),
        RowKind::Branch => Some("branch-local"),
        RowKind::RemoteBranch => Some("branch-remote"),
        RowKind::Tag => Some("tag-horizontal"),
        RowKind::Stash => Some("stash"),
        RowKind::Worktree => Some("worktree"),
        RowKind::Submodule => Some("folder-submodule"),
        RowKind::Empty(root) => Some(root_icon(*root)),
    }
}

/// The icon of a category (its footer toggle and its empty row).
fn root_icon(root: Root) -> &'static str {
    match root {
        Root::Branches => "branch-local",
        Root::Remotes => "branch-remote",
        Root::Tags => "tag-horizontal",
        Root::Stashes => "stash",
        Root::Worktrees => "worktree",
        Root::Submodules => "folder-submodule",
    }
}

/// An invisible node over `rect`, so the control channel (and tests) can find the region by its test id.
fn region(ui: &mut Ui, rect: Rect, salt: &str, test_id: &str) {
    let response = ui.interact(rect, ui.id().with(("left-panel-region", salt)), Sense::hover());
    tag(ui.ctx(), &response, Some(test_id));
}

/// Draws the left panel of `session` into `panel` and asks for the refs once.
pub fn left_panel(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    panel: Rect,
    state: &mut LeftPanelState,
    out: &mut Vec<Intent>,
) {
    let layout = panel_layout(panel, gx_feature_workspace::list_open(view).len().max(1));
    region(ui, layout.panel, "panel", "left-panel");
    region(ui, layout.tab_list, "tabs", "sidebar-repo-tabs");
    region(ui, layout.footer, "footer", "left-panel-footer");
    draw_tabs(ui, view, session, &layout, state, out);
    draw_tree(ui, view, session, &layout, state, out);
    draw_footer(ui, &layout, state, out);
    show_menu(ui.ctx(), view, session, state, out);
}

/// The open context menu, above everything: a row acts and closes it; Escape or a press elsewhere closes it too.
fn show_menu(
    ctx: &egui::Context,
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut LeftPanelState,
    out: &mut Vec<Intent>,
) {
    let Some((node, anchor)) = state.menu.clone() else {
        return;
    };
    let current = view
        .session::<RefsState>(session)
        .and_then(RefsState::overview)
        .and_then(|o| o.current_branch.clone());
    let entries = crate::left_menu::entries(&node, current.as_deref());
    // A node without rows has no menu.
    if entries.is_empty() {
        state.menu = None;
        return;
    }
    let width = crate::commit_dialog::menu_width(ctx, &entries);
    let outcome = gx_ui_kit::widgets::popover_menu::show_ordered(
        ctx,
        "left-panel-menu",
        anchor,
        width,
        &entries,
        &mut [],
        false,
        egui::Order::Foreground,
    );
    if let Some(row) = outcome.chosen {
        state.menu = None;
        if let Some(pick) = crate::left_menu::pick(&node, &row) {
            apply_pick(ctx, view, session, state, pick, out);
        }
    } else if outcome.close {
        state.menu = None;
    }
}

/// What a picked row does: a command, a dialog or the filter.
fn apply_pick(
    ctx: &egui::Context,
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut LeftPanelState,
    pick: crate::left_menu::Pick,
    out: &mut Vec<Intent>,
) {
    use crate::branch_dialogs::Request;
    use crate::left_menu::Pick;
    match pick {
        Pick::Checkout(name) => out.extend(activation_intents(&format!("branch:{name}"), session)),
        Pick::CreateBranch(start) => state.asks.push(LeftAsk::Dialog(Request::Create {
            start: if start.is_empty() {
                "HEAD".to_owned()
            } else {
                start
            },
        })),
        Pick::Rename(branch) => state.asks.push(LeftAsk::Dialog(Request::Rename { branch })),
        Pick::Delete(selected) => state.asks.push(LeftAsk::Dialog(Request::Delete { selected })),
        Pick::DeleteRemote(branch) => state.asks.push(LeftAsk::Dialog(Request::DeleteRemote {
            selected: vec![branch],
        })),
        Pick::DeleteTag(tag) => state.asks.push(LeftAsk::Dialog(Request::DeleteTag { tag })),
        Pick::CheckoutRevision(revision) => state
            .asks
            .push(LeftAsk::Dialog(Request::CheckoutRevision { revision })),
        Pick::Push => state.asks.push(LeftAsk::Push),
        Pick::Filter(name) => state.asks.push(LeftAsk::Filter(name)),
        Pick::Copy(text) => ctx.copy_text(text),
        Pick::StashApply(name) => out.push(stash_intent(
            session,
            "stash.apply",
            serde_json::json!({ "name": name }),
        )),
        Pick::StashPop(name) => out.push(stash_intent(
            session,
            "stash.pop",
            serde_json::json!({ "name": name }),
        )),
        Pick::StashDrop(name) => state.asks.push(LeftAsk::DropStash(name)),
        // `stashSave({ untracked: true })` and `stashSave({ stagedOnly: true })`.
        Pick::StashChanges => out.push(stash_changes_intent(session)),
        Pick::StashStaged => out.push(stash_staged_intent(session)),
        Pick::StashManage => state.asks.push(LeftAsk::Dialog(Request::Stash)),
        Pick::Merge(branch) => state.asks.push(LeftAsk::Dialog(Request::Merge { branch })),
        Pick::Rebase(onto) => state.asks.push(LeftAsk::Dialog(Request::Rebase { onto })),
        Pick::Reset(revision) => state
            .asks
            .push(LeftAsk::Dialog(Request::ResetCurrent { revision })),
        Pick::FetchCheckout(branch) => state.asks.push(LeftAsk::Dialog(Request::Checkout(
            crate::checkout_dialog::Opening {
                branch,
                source: crate::checkout_dialog::Source::Remote,
            },
        ))),
        Pick::SubmodulesManage => state.asks.push(LeftAsk::Dialog(Request::Submodules)),
        Pick::WorktreesManage => state.asks.push(LeftAsk::Dialog(Request::Worktrees)),
        // `updateSubmodules(paths)` and `syncSubmodules()` show their output in the process window.
        Pick::SubmoduleUpdate(paths) => state.asks.push(LeftAsk::Tool {
            title: "Update submodules",
            params: crate::submodules_dialog::update_params(&paths, false),
        }),
        Pick::SubmoduleSync => state.asks.push(LeftAsk::Tool {
            title: "Synchronize submodules",
            params: crate::submodules_dialog::sync_params(None),
        }),
        // `openSubmodule(path)`: the folder under the repository's own; `openWorktree(path)`: the worktree's folder.
        Pick::SubmoduleOpen(path) => {
            let base = view
                .session::<RepoSessionInfo>(session)
                .map(|info| info.working_dir.clone())
                .unwrap_or_default();
            out.push(Intent::run(
                "workspace.open",
                serde_json::json!({ "path": crate::left_menu::submodule_folder(&base, &path) }),
            ));
        }
        Pick::WorktreeOpen(path) => {
            out.push(Intent::run("workspace.open", serde_json::json!({ "path": path })))
        }
        Pick::WorktreeShow(path) => out.push(Intent::run(
            "external.reveal",
            serde_json::json!({ "path": path }),
        )),
    }
}

/// A stash command on the open repository.
/// "Stash changes" (`stashSave({ untracked: true })`): the left panel's row and the Stash key run this one command.
pub fn stash_changes_intent(session: SessionId) -> Intent {
    stash_intent(session, "stash.save", serde_json::json!({ "untracked": true }))
}

/// "Stash staged changes" (`stashSave({ stagedOnly: true })`), of the left panel's menu and the menu bar.
pub fn stash_staged_intent(session: SessionId) -> Intent {
    stash_intent(session, "stash.save", serde_json::json!({ "stagedOnly": true }))
}

/// "Pop Stash" without a name: git takes the newest one.
pub fn stash_pop_intent(session: SessionId) -> Intent {
    stash_intent(session, "stash.pop", serde_json::json!({}))
}

/// The name of the repository of `session` (its folder's last name), empty before the session is known.
pub fn repo_name_of(view: &ReadView<'_>, session: SessionId) -> String {
    view.session::<RepoSessionInfo>(session)
        .map(|info| repo_name(&info.working_dir))
        .unwrap_or_default()
}

fn stash_intent(session: SessionId, id: &str, params: serde_json::Value) -> Intent {
    Intent::Run {
        id: id.to_owned(),
        params,
        repo: Some(session.0),
    }
}

/// A tab per open repository (`renderRepoRow`), the dashed chip and the filter field.
fn draw_tabs(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    layout: &PanelLayout,
    state: &mut LeftPanelState,
    out: &mut Vec<Intent>,
) {
    for (index, (id, path)) in gx_feature_workspace::list_open(view).into_iter().enumerate() {
        let name = repo_name(&path);
        let tab = ui
            .push_id(("tab", id.0), |ui| {
                repo_tab(ui, layout.tab_at(index), &name, id == session, "repo-tab")
            })
            .inner;
        let close = tab.close.on_hover_ui(|ui| tip(ui, &format!("Close {name}")));
        let row = tab.tab.on_hover_ui(|ui| tip(ui, &path));
        // Closing a tab asks first (`closeRepository`).
        if close.clicked() {
            state.asks.push(LeftAsk::CloseRepository(id));
        } else if row.clicked() && id != session {
            // The repository is open already: opening it again only makes it the current one.
            out.push(Intent::run("workspace.open", serde_json::json!({ "path": path })));
        }
    }
    if add_chip(ui, layout.add, "Open another repo…", "repo-tab-add").clicked() {
        out.push(Intent::OpenDirectory { locate: false });
    }
    // The filter field: a child UI at the exact rectangle, so its frame lands on the reference's pixels.
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("left-panel-search")
            .max_rect(layout.search),
    );
    search_input_sized(
        &mut child,
        &mut state.sidebar.filter,
        "Search branches, tags, remotes…",
        layout.search.size(),
        Some("left-panel-filter"),
    );
}

/// The tree of refs in a scroll area.
fn draw_tree(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    layout: &PanelLayout,
    state: &mut LeftPanelState,
    out: &mut Vec<Intent>,
) {
    let refs_state = view.session::<RefsState>(session);
    let overview = refs_state.and_then(|s| s.overview());
    let input = SidebarInput {
        refs: refs_state.map_or(&[][..], |s| s.refs()),
        remotes: overview.map_or(&[][..], |o| o.remotes.as_slice()),
        stashes: overview.map_or(&[][..], |o| o.stashes.as_slice()),
        worktrees: overview.map_or(&[][..], |o| o.worktrees.as_slice()),
        submodules: overview.map_or(&[][..], |o| o.submodules.as_slice()),
        tracking: overview.map_or(&[][..], |o| o.tracking.as_slice()),
        current_branch: overview.and_then(|o| o.current_branch.as_deref()),
    };
    let visible = rows(&input, &state.sidebar);
    let mut toggled: Vec<String> = Vec::new();
    let mut selected: Option<String> = None;
    let mut activated: Vec<String> = Vec::new();
    // The tree is one stop for the Tab key; the keys go through its rows (the message of an empty section is one to pass over).
    let tree = ui.interact(
        layout.tree,
        ui.id().with("repo-tree"),
        Sense::focusable_noninteractive(),
    );
    tag(ui.ctx(), &tree, Some("repo-tree"));
    gx_ui_kit::widgets::a11y::speak(ui.ctx(), &tree, egui::accesskit::Role::Tree, "Repository objects");
    let key_rows: Vec<KeyRow> = visible
        .iter()
        .map(|row| KeyRow {
            depth: usize::from(row.depth),
            selectable: is_selectable(&row.kind),
            expanded: row.expandable.then_some(row.expanded),
        })
        .collect();
    let current = visible
        .iter()
        .position(|row| state.selected.as_deref() == Some(row.id.as_str()));
    let mut follow = None;
    match tree_keys(ui.ctx(), &tree, &key_rows, current, true) {
        Some(TreeMove::Select(i)) => {
            selected = Some(visible[i].id.clone());
            follow = Some(i);
        }
        Some(TreeMove::Toggle(i, _)) => toggled.push(visible[i].id.clone()),
        Some(TreeMove::Activate(i)) => activated.push(visible[i].id.clone()),
        None => {}
    }
    let mut pressed = false;
    let mut menu: Option<(String, Rect)> = None;
    let mut empty_action: Option<Root> = None;
    let mut scope = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("left-panel-tree")
            .max_rect(layout.tree),
    );
    scope.set_clip_rect(layout.tree.intersect(ui.clip_rect()));
    egui::ScrollArea::vertical()
        .id_salt("left-panel-tree-scroll")
        .auto_shrink([false, false])
        .show(&mut scope, |ui| {
            let top = ui.cursor().min;
            let flow = tree_flow(
                Rect::from_min_size(top, Vec2::new(layout.tree.width(), layout.tree.height())),
                &visible,
            );
            ui.allocate_space(Vec2::new(layout.tree.width(), flow.content_height));
            if let Some(band) = follow.and_then(|i| flow.bands.get(i)) {
                ui.scroll_to_rect(*band, None);
            }
            for (row, band) in visible.iter().zip(&flow.bands) {
                draw_row(
                    ui,
                    row,
                    *band,
                    state,
                    &mut RowReport {
                        toggled: &mut toggled,
                        selected: &mut selected,
                        activated: &mut activated,
                        menu: &mut menu,
                        empty_action: &mut empty_action,
                        pressed: &mut pressed,
                    },
                );
            }
        });
    // A press on a row gives the tree the keyboard.
    if pressed {
        tree.request_focus();
    }
    // Apply what the rows reported.
    for id in toggled {
        state.sidebar.toggle(&id);
    }
    if let Some(id) = selected {
        // A picked branch or tag also takes the grid to its commit.
        state
            .asks
            .extend(commit_of_node(&id, input.refs).map(LeftAsk::GoTo));
        state.selected = Some(id);
    }
    // A right click opens the menu of that row, under the pointer (whatever menu was open).
    if menu.is_some() {
        state.menu = menu;
    }
    for id in activated {
        out.extend(activation_intents(&id, session));
    }
    // The button of an empty section (`buildEmptySectionNode`'s `onAction`): "Add Submodule…" and "Add Worktree…" open their sheets.
    if empty_action == Some(Root::Submodules) {
        state
            .asks
            .push(LeftAsk::Dialog(crate::branch_dialogs::Request::AddSubmodule));
    }
    if empty_action == Some(Root::Worktrees) {
        state
            .asks
            .push(LeftAsk::Dialog(crate::branch_dialogs::Request::AddWorktree));
    }
}

/// What the rows of one frame report back.
struct RowReport<'a> {
    toggled: &'a mut Vec<String>,
    selected: &'a mut Option<String>,
    activated: &'a mut Vec<String>,
    menu: &'a mut Option<(String, Rect)>,
    /// The empty section whose button was pressed.
    empty_action: &'a mut Option<Root>,
    /// Whether a row was pressed.
    pressed: &'a mut bool,
}

/// One row: a tree row, or the message and button of an empty section.
fn draw_row(ui: &mut Ui, row: &Row, band: Rect, state: &LeftPanelState, report: &mut RowReport<'_>) {
    let RowReport {
        toggled,
        selected,
        activated,
        menu,
        empty_action,
        pressed,
    } = report;
    if let RowKind::Empty(root) = row.kind {
        if draw_empty_row(ui, row, root, band) {
            **empty_action = Some(root);
        }
        return;
    }
    let header = matches!(row.kind, RowKind::Root(_));
    let is_selected = state.selected.as_deref() == Some(row.id.as_str());
    let tone = if header {
        RowTone::Header
    } else if row.current || is_selected {
        RowTone::Active
    } else {
        RowTone::Plain
    };
    let spec = TreeRow {
        id: &row.id,
        depth: row.depth,
        label: &row.label,
        icon: row_icon(&row.kind),
        tone,
        expandable: row.expandable,
        expanded: row.expanded,
        badge: row.badge.as_deref(),
        dot: row.current,
    };
    let response = tree_row(ui, band, &spec);
    **pressed |= response.row.clicked();
    if response.twisty.as_ref().is_some_and(|t| t.clicked()) {
        toggled.push(row.id.clone());
    } else if response.row.clicked() && is_selectable(&row.kind) {
        **selected = Some(row.id.clone());
    }
    // A right click asks for the row's menu at the pointer (a header's too: its rows create and delete).
    if let (true, Some(at)) = (
        response.row.secondary_clicked(),
        response.row.interact_pointer_pos(),
    ) {
        **menu = Some((row.id.clone(), Rect::from_min_size(at, Vec2::ZERO)));
    }
    if gx_ui_kit::widgets::click::double_clicked_here(&response.row) {
        // A double click opens or closes a node with children, then activates it.
        if row.expandable {
            toggled.push(row.id.clone());
        }
        activated.push(row.id.clone());
    }
}

/// An empty section: its icon, the message (cut when long) and, for worktrees and submodules, the add button.
fn draw_empty_row(ui: &mut Ui, row: &Row, root: Root, band: Rect) -> bool {
    let d = Design::of(ui.visuals().dark_mode);
    let geo = gx_ui_kit::widgets::sidebar::row_geometry(band, 1, false);
    // 1. The icon, in the row's icon slot.
    if let (Some(slot), Some(image)) = (
        geo.icon,
        gx_ui_kit::icons::image(root_icon(root), 16.0, d.label_2),
    ) {
        image.paint_at(ui, slot);
    }
    // 2. The message, then the button when the section has an action.
    let font = egui::FontId::new(EMPTY_FONT, weight_family(400));
    let width_of = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), d.label_2)
            .size()
            .x
    };
    // Why: the button follows the message by 10 px as laid out in the design, whose 12.5 px text egui draws at 12.4 px.
    let natural = designed_width(width_of(&row.label), EMPTY_FONT, ui.ctx().pixels_per_point());
    let has_button = root.empty_action().is_some();
    let parts = empty_row_parts(band, natural);
    let max = if has_button {
        parts.message_max
    } else {
        // No button: the message may run to the row's right padding.
        band.max.x - 6.0 - ROW_PAD_RIGHT - EMPTY_PAD_RIGHT - parts.message_x
    };
    let shown = ellipsize(&row.label, max, width_of);
    let galley = ui.painter().layout_no_wrap(shown, font, d.label_2);
    let pos = egui::pos2(
        parts.message_x,
        band.center().y - galley.size().y / 2.0 + gx_ui_kit::widgets::native::TEXT_NUDGE_Y,
    );
    ui.painter().galley(pos, galley, d.label_2);
    let mut pressed = false;
    if has_button {
        let id = format!("left-panel-empty-{}-action", root.slug());
        let region_id = format!("left-panel-empty-{}", root.slug());
        let section = Rect::from_min_max(
            egui::pos2(parts.message_x, parts.button.min.y),
            egui::pos2(band.max.x - 6.0 - ROW_PAD_RIGHT, parts.button.max.y),
        );
        region(ui, section, &region_id, &region_id);
        pressed = native_button_at(
            ui,
            parts.button,
            &NativeButton {
                icon: Some("plus"),
                icon_size: 14.0,
                width: Some(parts.button.width()),
                height: parts.button.height(),
                font_size: 13.0,
                test_id: Some(&id),
                ..Default::default()
            },
        )
        .clicked();
    }
    pressed
}

/// The six category toggles.
fn draw_footer(ui: &mut Ui, layout: &PanelLayout, state: &mut LeftPanelState, out: &mut Vec<Intent>) {
    let d = Design::of(ui.visuals().dark_mode);
    // 1. The 1 px line above the footer.
    ui.painter().hline(
        layout.footer.x_range(),
        layout.footer.min.y + 0.5,
        egui::Stroke::new(1.0_f32, d.separator),
    );
    // 2. A toggle per category: on when the category is shown.
    let mut flipped: BTreeSet<Root> = BTreeSet::new();
    for (rect, root) in layout.toggles.iter().zip(Root::ALL) {
        let id = format!("left-panel-footer-toggle-{}", root.slug());
        let title = format!("Show {}", root.title().to_lowercase());
        let on = !state.sidebar.is_hidden(root);
        if footer_toggle(ui, *rect, root_icon(root), on, &title, &id).clicked() {
            flipped.insert(root);
        }
    }
    // 3. A flip is remembered with the whole record (`leftpanel.visible`).
    let any = !flipped.is_empty();
    for root in flipped {
        state.sidebar.toggle_category(root);
    }
    if any {
        out.push(crate::browse_layout::remember(
            crate::browse_layout::CATEGORIES_KEY,
            crate::browse_layout::categories_record(|root| state.sidebar.is_hidden(root)),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidebar_model::{Root, Row, RowKind};
    use egui::Rect;
    use serde_json::Value;

    /// Rect `[x, y, w, h]` of a test id in the reference dump (the spec).
    fn reference(id: &str) -> [f32; 4] {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/plan/05-rust-migration/parity/electron-native/003-browse-commit-selected.layout.json"
        );
        let dump: Vec<Value> =
            serde_json::from_str(&std::fs::read_to_string(path).expect("dump")).expect("json");
        let row = dump
            .iter()
            .find(|e| e["testid"] == id)
            .unwrap_or_else(|| panic!("{id} is not in the reference"));
        ["x", "y", "w", "h"].map(|k| row[k].as_f64().expect("number") as f32)
    }

    fn xywh(r: Rect) -> [f32; 4] {
        [r.min.x, r.min.y, r.width(), r.height()]
    }

    /// The panel as the reference has it: 260 wide, from under the 52 px toolbar to the window's bottom (773).
    fn panel() -> Rect {
        Rect::from_min_max(egui::pos2(0.0, 52.0), egui::pos2(260.0, 773.0))
    }

    /// Spec (dump): the tab list, the tree, the footer and the six footer toggles sit exactly where Electron puts them.
    #[test]
    fn the_panel_regions_equal_their_rects_in_the_reference() {
        let l = panel_layout(panel(), 1);
        assert_eq!(xywh(l.panel), reference("left-panel"));
        assert_eq!(xywh(l.tab_list), reference("sidebar-repo-tabs"));
        assert_eq!(xywh(l.tree), reference("repo-tree"));
        assert_eq!(xywh(l.footer), reference("left-panel-footer"));
        for (toggle, root) in l.toggles.iter().zip(Root::ALL) {
            let id = format!("left-panel-footer-toggle-{}", root.slug());
            assert_eq!(xywh(*toggle), reference(&id), "{id}");
        }
    }

    /// Picture 003 (pixel probes): the tab and the dashed chip span x 8..252 and are 32 px high with 3 px between (y 68..100 and
    /// 103..135); the filter field spans x 10..250 and y 145..169 (its first and last border rows).
    #[test]
    fn tabs_and_filter_sit_where_the_picture_shows_them() {
        let l = panel_layout(panel(), 1);
        assert_eq!(xywh(l.tab), [8.0, 68.0, 244.0, 32.0]);
        assert_eq!(xywh(l.add), [8.0, 103.0, 244.0, 32.0]);
        assert_eq!(xywh(l.search), [10.0, 145.0, 240.0, 24.0]);
    }

    /// One row per kind the reference shows, in its order (picture 003: roots open, folder and remote closed).
    fn reference_rows() -> Vec<Row> {
        let mut rows = Vec::new();
        let mut push = |id: &str, kind: RowKind, depth: u8, label: &str| {
            rows.push(Row::new(id.into(), kind, depth, label.into()));
        };
        push("root:branches", RowKind::Root(Root::Branches), 0, "Branches");
        push("folder:branch:feature", RowKind::Folder, 1, "feature");
        push("branch:main", RowKind::Branch, 1, "main");
        push("root:remotes", RowKind::Root(Root::Remotes), 0, "Remotes");
        push("remote:origin", RowKind::Remote, 1, "origin");
        push("root:tags", RowKind::Root(Root::Tags), 0, "Tags");
        push("tag:v1.0", RowKind::Tag, 1, "v1.0");
        push("tag:v1.1", RowKind::Tag, 1, "v1.1");
        push("root:stashes", RowKind::Root(Root::Stashes), 0, "Stashes");
        push("stash:stash@{0}", RowKind::Stash, 1, "On main: WIP on app");
        push("root:worktrees", RowKind::Root(Root::Worktrees), 0, "Worktrees");
        push(
            "empty:worktrees",
            RowKind::Empty(Root::Worktrees),
            1,
            "No additional worktrees",
        );
        push(
            "root:submodules",
            RowKind::Root(Root::Submodules),
            0,
            "Submodules",
        );
        push(
            "empty:submodules",
            RowKind::Empty(Root::Submodules),
            1,
            "No submodules",
        );
        rows
    }

    /// Picture 003: section headers are 24 px with 8 px above, rows 29 px. Ink rows measured in the picture: the BRANCHES label
    /// centres at y≈194, the `main` row fill spans y 236..264, the empty worktrees row's container (26 px, centred in its row)
    /// starts at y=511 and the empty submodules one at y=572 (dump values are rounded, so 0.5 px).
    #[test]
    fn the_tree_flows_like_the_reference() {
        let tree = panel_layout(panel(), 1).tree;
        let flow = tree_flow(tree, &reference_rows());
        let band = |id: &str| flow.bands[reference_rows().iter().position(|r| r.id == id).expect("row")];
        assert_eq!(xywh(band("root:branches")), [0.0, 183.0, 260.0, 24.0]);
        assert_eq!(xywh(band("branch:main")), [0.0, 236.0, 260.0, 29.0]);
        for (id, dump_id) in [
            ("empty:worktrees", "left-panel-empty-worktrees"),
            ("empty:submodules", "left-panel-empty-submodules"),
        ] {
            let want = reference(dump_id);
            let container_top = band(id).center().y - want[3] / 2.0;
            assert!(
                (container_top - want[1]).abs() <= 0.5,
                "{id}: container top {container_top}, reference {}",
                want[1]
            );
        }
        assert_eq!(flow.content_height, 599.0 - 175.0);
    }

    /// Dump: the worktrees message is cut and its 34×26 button sits at the row's right (x=204); both are 26 px high.
    #[test]
    fn the_empty_row_puts_its_button_at_the_right_edge() {
        let tree = panel_layout(panel(), 1).tree;
        let flow = tree_flow(tree, &reference_rows());
        let index = reference_rows()
            .iter()
            .position(|r| r.id == "empty:worktrees")
            .expect("row");
        let parts = empty_row_parts(flow.bands[index], 500.0);
        let want = reference("left-panel-empty-worktrees-action");
        assert_eq!(parts.button.width(), want[2]);
        assert_eq!(parts.button.height(), want[3]);
        assert_eq!(parts.button.min.x, want[0]);
        assert!((parts.button.min.y - want[1]).abs() <= 0.5);
        assert_eq!(parts.message_x, 66.0);
    }

    /// Dump: the submodules message is short, so its button follows it by 10 px: the message is 92 px wide, 66 + 92 + 10 = 168.
    #[test]
    fn a_short_message_keeps_its_button_next_to_it() {
        let tree = panel_layout(panel(), 1).tree;
        let flow = tree_flow(tree, &reference_rows());
        let index = reference_rows()
            .iter()
            .position(|r| r.id == "empty:submodules")
            .expect("row");
        let parts = empty_row_parts(flow.bands[index], 92.0);
        assert_eq!(
            parts.button.min.x,
            reference("left-panel-empty-submodules-action")[0]
        );
    }

    /// Spec: roots and folders are not selectable (they open and close); branches, remotes, tags and stashes are.
    #[test]
    fn only_leaves_and_remotes_are_selectable() {
        assert!(!is_selectable(&RowKind::Root(Root::Tags)));
        assert!(!is_selectable(&RowKind::Folder));
        assert!(!is_selectable(&RowKind::Empty(Root::Stashes)));
        for kind in [
            RowKind::Branch,
            RowKind::Remote,
            RowKind::RemoteBranch,
            RowKind::Tag,
            RowKind::Stash,
        ] {
            assert!(is_selectable(&kind), "{kind:?}");
        }
    }

    /// Spec (`handleSelect`, `refForNode`): a picked branch, remote branch or tag names its own commit, also when they share a name; a ref that
    /// is gone and the other rows name none.
    #[test]
    fn a_picked_ref_names_its_commit() {
        let make = |digit: &str, name: &str, remote: &str| {
            let id = gx_git_model::try_parse_object_id(&digit.repeat(40)).unwrap();
            gx_git_model::create_git_ref(id, name, remote)
        };
        let refs = [
            make("a", "refs/heads/v1.0", ""),
            make("b", "refs/tags/v1.0", ""),
            make("c", "refs/tags/rel/v1.0", ""),
            make("d", "refs/remotes/origin/v1.0", "origin"),
            make("e", "refs/heads/origin/v1.0", ""),
        ];
        for (id, digit) in [
            ("branch:v1.0", "a"),
            ("tag:v1.0", "b"),
            ("tag:rel/v1.0", "c"),
            ("remote-branch:origin/v1.0", "d"),
            ("branch:origin/v1.0", "e"),
        ] {
            assert_eq!(commit_of_node(id, &refs), Some(digit.repeat(40)), "{id}");
        }
        for id in [
            "tag:gone",
            "tag:",
            "branch:gone",
            "remote:origin",
            "stash:stash@{0}",
            "folder:tag:rel",
            "root:tags",
            "",
        ] {
            assert_eq!(commit_of_node(id, &refs), None, "{id}");
        }
        assert_eq!(commit_of_node("tag:v1.0", &[]), None);
    }

    /// Spec (`activateNode`): a double click checks out a local branch and applies a stash; a tag does nothing yet.
    #[test]
    fn double_click_checks_out_a_branch_and_applies_a_stash() {
        let session = SessionId(7);
        assert_eq!(
            activation_intents("branch:feature/login", session),
            vec![Intent::Run {
                id: "branches.checkoutBranch".into(),
                params: serde_json::json!({ "name": "feature/login" }),
                repo: Some(7),
            }]
        );
        assert_eq!(
            activation_intents("stash:stash@{0}", session),
            vec![Intent::Run {
                id: "stash.apply".into(),
                params: serde_json::json!({ "name": "stash@{0}" }),
                repo: Some(7),
            }]
        );
        assert!(activation_intents("tag:v1.0", session).is_empty());
    }

    /// Spec `renderRepoRow`, `.repo-tab-list { gap: 3px }`: a second tab pushes the chip and everything under it down by 35 px.
    #[test]
    fn every_open_repository_has_a_row_of_its_own() {
        let (one, two) = (panel_layout(panel(), 1), panel_layout(panel(), 2));
        assert_eq!(two.tab_at(0), one.tab);
        assert_eq!(two.tab_at(1), one.add);
        for (a, b) in [(one.add, two.add), (one.search, two.search)] {
            assert_eq!(b.min.y - a.min.y, 35.0);
        }
        assert_eq!(two.tree.max, one.tree.max);
    }
}
