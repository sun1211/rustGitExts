//! The File tree tab: the commit's folders and files on the left, the selected file's text on the right (spec:
//! `file-tree-tab.tsx`; numbers from `006-lower-tab-file-tree.layout.json`).

use std::collections::{BTreeMap, BTreeSet};

use egui::{Color32, CornerRadius, FontId, Pos2, Rect, ScrollArea, Sense, Ui, UiBuilder, Vec2};
use gx_feature_files::{FilesState, Output, Request};
use gx_feature_ui_prefs::UiPrefsState;
use gx_git_parsers::tree::TreeEntryKind;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::{designed_width, weight_family};
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::native::paint_icon_at;
use gx_ui_kit::widgets::tree_view::{tree_keys, KeyRow, TreeMove};

use crate::file_tree_model::{flatten, Node, Row, ROOT};
use crate::revision_grid::Primary;
use crate::Intent;

/// The breadcrumb bar's height and the tree column's width (the split's default size).
const TOOLBAR_HEIGHT: f32 = 32.0;
const TREE_WIDTH: f32 = 300.0;
/// Where that width is remembered (`usePersistedState("filetree.width", 300)`).
const TREE_PREF: &str = "filetree.width";
/// A tree row's height, the indent per level and the twisty's column.
const ROW_HEIGHT: f32 = 24.0;
const INDENT: f32 = 16.0;
/// The size of the empty-state hints (the reference draws them at 12 px).
const HINT_SIZE: f32 = 12.0;
/// The selected file's header above its text (`.file-tree-header`: 32 px high, 12 px of padding at the sides, 8 px between its parts,
/// 12 px monospace, a rule under it) and its flat icon buttons (`.ui-button-sm.ui-button-icon`: 26 px square, a 15 px glyph, 6 px corners).
const HEADER_HEIGHT: f32 = 32.0;
const HEADER_PAD: f32 = 12.0;
const HEADER_GAP: f32 = 8.0;
const HEADER_BUTTON: f32 = 26.0;
const HEADER_ICON: f32 = 15.0;
const HEADER_BUTTON_RADIUS: u8 = 6;

/// UI-only state of the File tree tab.
#[derive(Clone, Debug, Default)]
pub struct TreeState {
    /// The commit whose tree is shown; everything below belongs to it.
    revision: Option<String>,
    listings: BTreeMap<String, Vec<Node>>,
    pub expanded: BTreeSet<String>,
    pub selected: Option<String>,
    /// The folders whose listing was asked for, and the file whose content was.
    requested: BTreeSet<String>,
    content_for: Option<String>,
    /// The Blame dialog of the selected file; it belongs to the pane, not to the commit, so a new commit leaves it be.
    pub blame: Option<crate::blame_dialog::BlameState>,
    /// The File history dialog opened from the header's History button.
    pub history: Option<crate::file_history_dialog::FileHistoryState>,
    /// The tree column's width; the tab's own too.
    column: crate::splits::Column,
    /// The file whose menu is open, and where.
    menu: Option<(String, Pos2)>,
}

/// A `files.read` intent.
pub(crate) fn read_request(session: SessionId, request: serde_json::Value) -> Intent {
    Intent::Run {
        id: "files.read".into(),
        params: serde_json::json!({ "request": request }),
        repo: Some(session.0),
    }
}

/// The request for the children of `directory` ("" is the root); a trailing slash lists the folder's contents, not the folder.
fn listing_request(session: SessionId, revision: &str, directory: &str) -> Intent {
    let path = if directory.is_empty() {
        serde_json::Value::Null
    } else {
        format!("{directory}/").into()
    };
    read_request(
        session,
        serde_json::json!({ "kind": "tree", "revision": revision, "path": path }),
    )
}

/// The File tree tab in `body` (the lower pane under its tab strip).
pub fn file_tree_tab(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    body: Rect,
    primary: Option<&Primary>,
    state: &mut TreeState,
    out: &mut Vec<Intent>,
) {
    let d = Design::of(ui.visuals().dark_mode);
    // 1. A commit has its tree, the uncommitted and the staged row show the checked-out commit's (`getRevisionSpec`).
    let revision = match primary {
        Some(Primary::Commit { revision, .. }) => Some(revision.object_id.as_str().to_owned()),
        Some(Primary::Worktree(_) | Primary::Index(_)) => Some("HEAD".to_owned()),
        _ => None,
    };
    let Some(revision) = revision else {
        put(
            ui,
            body.min.x + 20.0,
            body.min.y + 20.0,
            "Select a commit to browse its files.",
            FontId::new(HINT_SIZE, weight_family(400)),
            d.label_2,
        );
        return;
    };
    // 2. A new commit starts over from its root listing.
    if state.revision.as_deref() != Some(&revision) {
        *state = TreeState {
            revision: Some(revision.clone()),
            blame: state.blame.take(),
            history: state.history.take(),
            column: state.column,
            ..TreeState::default()
        };
        state.requested.insert(ROOT.to_owned());
        out.push(listing_request(session, &revision, ROOT));
    }
    absorb_listing(view, session, &revision, state);
    // 3. Breadcrumb bar, tree column, divider and detail.
    let bar = Rect::from_min_size(body.min, Vec2::new(body.width(), TOOLBAR_HEIGHT));
    let node = ui.interact(bar, ui.id().with("file-tree-toolbar"), Sense::hover());
    tag(ui.ctx(), &node, Some("file-tree-toolbar"));
    breadcrumb(ui, &d, bar, &revision, state.selected.as_deref());
    let stored = view.slice::<UiPrefsState>().and_then(|p| p.get(TREE_PREF));
    let width = state
        .column
        .fitted(stored, TREE_WIDTH, body.width(), crate::diff_tab::COLUMN_MINS);
    let tree = Rect::from_min_size(
        Pos2::new(body.min.x, bar.max.y),
        Vec2::new(width, body.height() - TOOLBAR_HEIGHT),
    );
    let divider = Rect::from_min_size(tree.right_top(), Vec2::new(1.0, tree.height()));
    ui.painter().rect_filled(divider, 0.0, d.separator);
    let detail = Rect::from_min_max(divider.right_top(), body.max);
    tree_rows(ui, &d, session, &revision, tree, state, out);
    file_detail(ui, view, session, &d, &revision, detail, state, out);
    tree_menu(ui, &revision, state);
    // 4. The divider between them, over both.
    let split = Rect::from_min_max(tree.min, body.max);
    crate::splits::column_splitter(
        ui,
        &d,
        "file-tree-split",
        divider,
        split,
        &mut state.column.width,
        &mut state.column.resize,
        crate::diff_tab::COLUMN_MINS,
        TREE_PREF,
        out,
    );
}

/// The rows of a file's menu (`showMenu`): id and words.
const MENU: [(&str, &str); 3] = [
    ("copy-path", "Copy path"),
    ("history", "File history"),
    ("blame", "Blame"),
];

/// The menu of the right-clicked file, and what its chosen row does.
fn tree_menu(ui: &Ui, revision: &str, state: &mut TreeState) {
    use gx_ui_kit::widgets::popover_menu::{self, menu_origin, popover_size, Entry, Lead};
    let Some((path, at)) = state.menu.clone() else {
        return;
    };
    // 1. The three rows, in a box that stays inside the window.
    let entries: Vec<Entry> = MENU
        .iter()
        .map(|(id, label)| {
            Entry::Row(popover_menu::Row {
                id: (*id).to_owned(),
                test_id: format!("file-tree-menu-{id}"),
                label: (*label).to_owned(),
                lead: Lead::Check(false),
                shortcut: None,
                enabled: true,
                tooltip: None,
            })
        })
        .collect();
    let ctx = ui.ctx();
    let width = crate::commit_dialog::menu_width(ctx, &entries);
    let origin = menu_origin(at, popover_size(width, &entries), ctx.screen_rect().size(), None);
    let shown = popover_menu::show_placed(
        ctx,
        "file-tree-menu",
        origin,
        Rect::from_min_size(at, Vec2::ZERO),
        width,
        &entries,
        &mut [],
        false,
        egui::Order::Foreground,
    );
    if shown.close || shown.chosen.is_some() {
        state.menu = None;
    }
    // 2. The chosen row. History and Blame are the header's two buttons.
    match shown.chosen.as_deref() {
        Some("copy-path") => ctx.copy_text(path),
        Some("history") => {
            state.history = Some(crate::file_history_dialog::FileHistoryState::new(&path));
        }
        Some("blame") => state.blame = Some(crate::blame_dialog::BlameState::new(&path, Some(revision))),
        _ => {}
    }
}

/// Files the newest `tree` answer into the listings when it is for this commit.
fn absorb_listing(view: &ReadView<'_>, session: SessionId, revision: &str, state: &mut TreeState) {
    let Some(answer) = view.session::<FilesState>(session).and_then(|s| s.answer("tree")) else {
        return;
    };
    let Request::Tree {
        revision: asked,
        path,
    } = &answer.request
    else {
        return;
    };
    // 1. Only answers for the commit on screen count; the folder is the asked path without its trailing slash.
    if asked != revision {
        return;
    }
    if let Ok(Output::Tree(entries)) = &answer.result {
        let directory = path.as_deref().unwrap_or(ROOT).trim_end_matches('/').to_owned();
        let nodes = entries
            .iter()
            .map(|e| Node {
                path: e.path.as_str().to_owned(),
                is_dir: e.kind == TreeEntryKind::Tree,
            })
            .collect();
        state.listings.insert(directory, nodes);
    }
}

/// Draws `text` with its left edge at `x`, centred on `cy`; returns the width the design gives it.
fn put(ui: &Ui, x: f32, cy: f32, text: &str, font: FontId, color: Color32) -> f32 {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), color);
    let width = designed_width(galley.size().x, font.size, ui.ctx().pixels_per_point());
    ui.painter()
        .galley(Pos2::new(x, cy - galley.size().y / 2.0), galley, color);
    width
}

/// The bar: the commit's short id, then the selected file's folders and name; a rule under it.
fn breadcrumb(ui: &Ui, d: &Design, bar: Rect, revision: &str, selected: Option<&str>) {
    let rule = Rect::from_min_size(Pos2::new(bar.min.x, bar.max.y - 1.0), Vec2::new(bar.width(), 1.0));
    ui.painter().rect_filled(rule, 0.0, d.separator);
    let cy = bar.center().y - 0.5;
    let short: String = revision.chars().take(7).collect();
    let galley = ui
        .painter()
        .layout_no_wrap(short, FontId::new(12.0, weight_family(400)), d.label_2);
    let mut x = bar.min.x + 10.0;
    let width = galley.size().x;
    ui.painter()
        .galley(Pos2::new(x, cy - galley.size().y / 2.0), galley, d.label_2);
    x += width;
    if let Some(path) = selected {
        for segment in path.split('/') {
            x += 8.0;
            x += put(ui, x, cy, "/", FontId::new(12.0, weight_family(400)), d.label_3) + 8.0;
            x += put(ui, x, cy, segment, FontId::new(12.0, weight_family(400)), d.label);
        }
    }
}

/// The rows of the tree column, scrolled; a click selects, the twisty or a double click on a folder opens it.
fn tree_rows(
    ui: &mut Ui,
    d: &Design,
    session: SessionId,
    revision: &str,
    tree: Rect,
    state: &mut TreeState,
    out: &mut Vec<Intent>,
) {
    let node = ui.interact(tree, ui.id().with("file-tree"), Sense::focusable_noninteractive());
    tag(ui.ctx(), &node, Some("file-tree"));
    gx_ui_kit::widgets::a11y::speak(ui.ctx(), &node, egui::accesskit::Role::Tree, "Files");
    let rows = flatten(&state.listings, &state.expanded);
    if rows.is_empty() {
        put(
            ui,
            tree.min.x + 20.0,
            tree.min.y + 18.0,
            "No files.",
            FontId::new(HINT_SIZE, weight_family(400)),
            d.label_2,
        );
        return;
    }
    let mut toggled: Option<String> = None;
    let mut picked: Option<String> = None;
    let mut menu = None;
    let mut inner = ui.new_child(UiBuilder::new().id_salt("file-tree-inner").max_rect(tree));
    // Rows are exactly 24 px apart: no item spacing between them.
    inner.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical()
        .id_salt("file-tree-scroll")
        .auto_shrink([false, false])
        .show_rows(&mut inner, ROW_HEIGHT, rows.len(), |ui, range| {
            for index in range {
                let row = &rows[index];
                let selected = state.selected.as_deref() == Some(row.path.as_str());
                tree_row(
                    ui,
                    d,
                    tree.width(),
                    row,
                    selected,
                    &mut toggled,
                    &mut picked,
                    &mut menu,
                );
            }
        });
    if menu.is_some() {
        state.menu = menu;
    }
    // 1. A selection of a file (or folder) is remembered; a toggle opens or closes the folder.
    if toggled.is_some() || picked.is_some() {
        // A press on a row gives the tree the keyboard.
        node.request_focus();
    }
    if let Some(path) = picked {
        state.selected = Some(path);
    }
    // Keys (spec `tree-view.tsx`), while the tree has the keyboard.
    let key_rows: Vec<KeyRow> = rows
        .iter()
        .map(|row| KeyRow {
            depth: row.depth,
            selectable: true,
            expanded: row.is_dir.then_some(row.expanded),
        })
        .collect();
    let current = rows
        .iter()
        .position(|row| state.selected.as_deref() == Some(row.path.as_str()));
    match tree_keys(ui.ctx(), &node, &key_rows, current, false) {
        Some(TreeMove::Select(at)) => state.selected = Some(rows[at].path.clone()),
        Some(TreeMove::Toggle(at, _)) => toggled = Some(rows[at].path.clone()),
        _ => {}
    }
    if let Some(path) = toggled {
        if !state.expanded.remove(&path) {
            state.expanded.insert(path.clone());
            // 2. Opening a folder whose children were never asked for requests them (one request per frame at most).
            if state.requested.insert(path.clone()) {
                out.push(listing_request(session, revision, &path));
            }
        }
    }
}

/// One row: twisty, folder or file glyph, name.
#[allow(clippy::too_many_arguments)]
fn tree_row(
    ui: &mut Ui,
    d: &Design,
    width: f32,
    row: &Row,
    selected: bool,
    toggled: &mut Option<String>,
    picked: &mut Option<String>,
    menu: &mut Option<(String, Pos2)>,
) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), Sense::CLICK);
    gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::TreeItem);
    if selected {
        ui.painter().rect_filled(rect, 0.0, d.selection_tint);
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 0.0, d.control_hover);
    }
    let cy = rect.center().y;
    let mut x = rect.min.x + 6.0 + row.depth as f32 * INDENT;
    // 1. The twisty of a folder (a file has an empty column of the same width).
    let twisty = Rect::from_min_size(Pos2::new(x, rect.min.y), Vec2::new(12.0, ROW_HEIGHT));
    if row.is_dir {
        let icon = if row.expanded {
            "chevron-down-thick"
        } else {
            "chevron-right-thick"
        };
        paint_icon_at(ui, icon, Pos2::new(x + 1.5, cy), 9.0, d.label_3);
    }
    x += 14.0;
    // 2. The glyph and the name.
    let glyph = if row.is_dir { "folder" } else { "file" };
    paint_icon_at(ui, glyph, Pos2::new(x, cy), 14.0, d.label_2);
    x += 14.0 + 7.0;
    put(
        ui,
        x,
        cy,
        &row.name,
        FontId::new(12.5, weight_family(400)),
        d.label,
    );
    name(ui.ctx(), &response, &row.name);
    tag(ui.ctx(), &response, Some("file-tree-row"));
    // 3. Clicks: the twisty toggles, the row selects, a double click on a folder toggles.
    let on_twisty = response
        .interact_pointer_pos()
        .is_some_and(|p| twisty.contains(p));
    if response.clicked() {
        if row.is_dir && on_twisty {
            *toggled = Some(row.path.clone());
        } else {
            *picked = Some(row.path.clone());
        }
    }
    // 4. A right click on a file asks for its menu; a folder has none, and the selection stays.
    if response.secondary_clicked() && !row.is_dir {
        *menu = response.interact_pointer_pos().map(|at| (row.path.clone(), at));
    }
    if gx_ui_kit::widgets::click::double_clicked_here(&response) && row.is_dir {
        *toggled = Some(row.path.clone());
    }
}

/// The detail column: the selected file's header and text, or the hint.
#[allow(clippy::too_many_arguments)]
fn file_detail(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    d: &Design,
    revision: &str,
    detail: Rect,
    state: &mut TreeState,
    out: &mut Vec<Intent>,
) {
    // The detail hint is 13 px in the reference (the list hints are 12 px).
    let hint = |ui: &Ui, area: Rect, text: &str| {
        put(
            ui,
            area.min.x + 12.0,
            area.min.y + 20.0,
            text,
            FontId::new(13.0, weight_family(400)),
            d.label_2,
        )
    };
    // 1. A selection that is a folder has no content.
    let is_file = state.selected.as_ref().is_some_and(|path| {
        let parent = path.rsplit_once('/').map_or(ROOT, |(dir, _)| dir);
        state
            .listings
            .get(parent)
            .is_some_and(|l| l.iter().any(|n| &n.path == path && !n.is_dir))
    });
    let (true, Some(path)) = (is_file, state.selected.clone()) else {
        hint(ui, detail, "Select a file to see its content.");
        return;
    };
    // 2. The file's header on top, its text in what is left (`.file-tree-detail` is a column of the two).
    let header = Rect::from_min_size(detail.min, Vec2::new(detail.width(), HEADER_HEIGHT));
    let detail = Rect::from_min_max(Pos2::new(detail.min.x, header.max.y), detail.max);
    file_header(ui, d, header, &path, revision, state);
    // 3. Ask for the content once per file.
    let key = format!("{revision}|{path}");
    if state.content_for.as_deref() != Some(&key) {
        state.content_for = Some(key);
        out.push(read_request(
            session,
            serde_json::json!({ "kind": "fileContent", "revision": revision, "path": path }),
        ));
    }
    // 4. Its answer, when it is the one for this file.
    let answer = view
        .session::<FilesState>(session)
        .and_then(|s| s.answer("fileContent"));
    let current = answer.filter(|a| matches!(&a.request, Request::FileContent { revision: r, path: p } if r == revision && *p == path));
    match current.map(|a| &a.result) {
        Some(Ok(Output::Content(text))) if text.is_binary => {
            hint(ui, detail, "Binary file.");
        }
        Some(Ok(Output::Content(text))) => text_lines(ui, d, detail, &text.text),
        Some(Ok(Output::TooLarge { .. })) => {
            hint(ui, detail, "The file is too large to show.");
        }
        Some(Err(error)) => {
            if crate::loading::load_error(ui, d, detail, error) {
                state.content_for = None;
            }
        }
        _ => {
            hint(ui, detail, "Loading…");
        }
    }
}

/// The header of the selected file (`renderFileHeader`): its path in monospace, and at the right the flat icon button "Blame", which
/// opens the Blame dialog on the file as it is in the tree's commit. (File history's button is the card's next slice.)
fn file_header(ui: &mut Ui, d: &Design, header: Rect, path: &str, revision: &str, state: &mut TreeState) {
    // 1. The node, the rule under the bar and the path, cut before the button.
    let node = ui.interact(header, ui.id().with("file-tree-file-header"), Sense::hover());
    tag(ui.ctx(), &node, Some("file-tree-file-header"));
    name(ui.ctx(), &node, path);
    let rule = Rect::from_min_size(
        Pos2::new(header.min.x, header.max.y - 1.0),
        Vec2::new(header.width(), 1.0),
    );
    ui.painter().rect_filled(rule, 0.0, d.separator);
    // The bar's content box is the 31 px above the rule, so the centre is half a pixel up.
    let middle = header.center().y - 0.5;
    let button = Rect::from_center_size(
        Pos2::new(header.max.x - HEADER_PAD - HEADER_BUTTON / 2.0, middle),
        Vec2::splat(HEADER_BUTTON),
    );
    // File history's button is the Blame button's left neighbour, one flex gap away (`<Button File history/><Button Blame/>`).
    let history_button = button.translate(Vec2::new(-(HEADER_BUTTON + HEADER_GAP), 0.0));
    let text_area = Rect::from_min_max(
        Pos2::new(header.min.x + HEADER_PAD, header.min.y),
        Pos2::new(history_button.min.x - HEADER_GAP, header.max.y),
    );
    let galley = ui
        .painter()
        .layout_no_wrap(path.to_owned(), FontId::monospace(12.0), d.label);
    ui.painter().with_clip_rect(text_area).galley(
        Pos2::new(text_area.min.x, middle - galley.size().y / 2.0),
        galley,
        d.label,
    );
    // 2. The two buttons: File history, then Blame; a press opens that dialog on this file in this commit.
    if header_button(
        ui,
        d,
        history_button,
        "file-tree-history",
        "File history",
        "file-history",
    ) {
        state.history = Some(crate::file_history_dialog::FileHistoryState::new(path));
    }
    if header_button(ui, d, button, "file-tree-blame", "Blame", "text-search") {
        state.blame = Some(crate::blame_dialog::BlameState::new(path, Some(revision)));
    }
}

/// A flat icon button of the file header (`<Button variant="flat" size="small" icon title testId/>`): no fill until the pointer is on it,
/// then the control tints; its tooltip and name are `label`. True when it was pressed.
fn header_button(
    ui: &mut Ui,
    d: &Design,
    button: Rect,
    test_id: &'static str,
    label: &str,
    icon: &str,
) -> bool {
    let response = ui.interact(button, ui.id().with(test_id), Sense::click());
    tag(ui.ctx(), &response, Some(test_id));
    name(ui.ctx(), &response, label);
    let fill = if response.is_pointer_button_down_on() {
        Some(d.control_active)
    } else if response.hovered() {
        Some(d.control_hover)
    } else {
        None
    };
    if let Some(fill) = fill {
        ui.painter()
            .rect_filled(button, CornerRadius::same(HEADER_BUTTON_RADIUS), fill);
    }
    paint_icon_at(
        ui,
        icon,
        Pos2::new(button.center().x - HEADER_ICON / 2.0, button.center().y),
        HEADER_ICON,
        d.label,
    );
    response.on_hover_text(label).clicked()
}

/// A file's text as monospace lines in a scroll area.
fn text_lines(ui: &mut Ui, d: &Design, area: Rect, text: &str) {
    text_lines_as(ui, d, area, text, "file-content", "file-content-text");
}

/// [`text_lines`] under another name: `salt` keeps the widgets' ids apart from the File tree's own and `test_id` names the first line's node,
/// for the File history dialog's View tab, which lies over the tree.
pub(crate) fn text_lines_as(
    ui: &mut Ui,
    d: &Design,
    area: Rect,
    text: &str,
    salt: &str,
    test_id: &'static str,
) {
    let lines: Vec<&str> = text.lines().collect();
    let mut inner = ui.new_child(UiBuilder::new().id_salt(salt).max_rect(area));
    inner.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::both()
        .id_salt((salt, "scroll"))
        .auto_shrink([false, false])
        .show_rows(&mut inner, 18.0, lines.len(), |ui, range| {
            for index in range {
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width().max(1.0), 18.0), Sense::hover());
                ui.painter().text(
                    Pos2::new(rect.min.x + 12.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    lines[index],
                    FontId::monospace(12.0),
                    d.label,
                );
                // The first line is a node the tests and the screen reader find.
                if index == 0 {
                    let response = ui.interact(rect, ui.id().with((salt, "first")), Sense::hover());
                    tag(ui.ctx(), &response, Some(test_id));
                    name(ui.ctx(), &response, lines[index]);
                }
            }
        });
}
