//! The Dashboard row's context menu (spec: `dashboard.tsx` `repoMenu`, `addCategory`; `menu.tsx` `MenuPopup` for how it opens, where it
//! goes and how its submenu behaves). A right click on a repository row, in the recent list or in the Pinned rail, opens
//! "Open / Show in folder / Pin to top (Unpin from top) / Categories ▸ / Remove project from the list". "Categories" opens a
//! cascade: "(none)", every category in use, "Add new…" (which asks for a name with the Prompt dialog and refuses one that exists).
//!
//! The mac skin says "context menus are native" there; the owner decided no native menu host is built, so the in-page popup of the
//! kit stands in for it, with the original's placement (top-left corner at the pointer, slid inside the window).
//!
//! Not built: the 120 ms delay before a submenu opens or closes on hover, and the arrow keys of `MenuPopup`.

use egui::{Context, Order, Pos2, Rect, Vec2};
use gx_ui_kit::widgets::popover_menu::{self, entry_rects, popover_size, Entry, Lead, Row};

use crate::prompt_dialog::{Prompt, PromptState};
use crate::Intent;

/// Names the Dashboard as the asker of the Prompt that wants a new category's name.
pub const PROMPT_TOKEN: &str = "dashboard-category";

/// `<span className="ui-menu-arrow">▸</span>`: the mark of a row that opens a submenu.
pub const ARROW: &str = "▸";
/// The words under the Prompt's box when the category already exists.
pub const REFUSED: &str = "That category already exists.";
/// `VIEWPORT_MARGIN`: a menu keeps this far from the window's edges.
const MARGIN: f32 = 4.0;
/// `min-width: 200px` of `.ui-menu-popup`.
pub const MIN_WIDTH: f32 = 200.0;

/// The repository the menu is about, as the row shows it now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub path: String,
    pub favorite: bool,
    pub category: Option<String>,
}

/// What a chosen row asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Open,
    Reveal,
    SetFavorite(bool),
    /// Opens the cascade; the menu stays.
    ShowCategories,
    SetCategory(Option<String>),
    /// Asks for a new category's name.
    AddCategory,
    Remove,
}

fn row(id: &str, label: &str, lead: Lead, shortcut: Option<&str>) -> Entry {
    Entry::Row(Row {
        id: id.to_owned(),
        test_id: format!("dashboard-menu-{id}"),
        label: label.to_owned(),
        lead,
        shortcut: shortcut.map(str::to_owned),
        enabled: true,
        tooltip: None,
    })
}

/// The menu's rows (`repoMenu`).
pub fn entries(target: &Target) -> Vec<Entry> {
    // 1. "Pin to top" or "Unpin from top", by the flag the row shows.
    let pin = if target.favorite {
        "Unpin from top"
    } else {
        "Pin to top"
    };
    // 2. The rows, the rules between the groups; only "Categories" carries the arrow of a submenu.
    vec![
        row("open", "Open", Lead::Check(false), None),
        row("show", "Show in folder", Lead::Check(false), None),
        Entry::Rule,
        row("pin", pin, Lead::Check(false), None),
        row("categories", "Categories", Lead::Check(false), Some(ARROW)),
        Entry::Rule,
        row("remove", "Remove project from the list", Lead::Check(false), None),
    ]
}

/// The cascade's rows: "(none)", every category, "Add new…"; `current` is the repository's own category.
pub fn category_entries(categories: &[String], current: Option<&str>) -> Vec<Entry> {
    // 1. "(none)" is checked while the repository has no category.
    let mut entries = vec![row("cat-none", "(none)", Lead::Check(current.is_none()), None)];
    // 2. Every category in use; the repository's own is checked. Its id carries the name after a colon, so no name can be taken for
    //    "cat-none" or "cat-add".
    for category in categories {
        entries.push(row(
            &format!("cat:{category}"),
            category,
            Lead::Check(current == Some(category.as_str())),
            None,
        ));
    }
    // 3. A rule, then the row that asks for a new name.
    entries.push(Entry::Rule);
    entries.push(row("cat-add", "Add new…", Lead::Check(false), None));
    entries
}

/// The categories in use, each once, in the order they first appear (`new Set(entries.flatMap(...))`).
pub fn categories_of(per_entry: &[Option<String>]) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for category in per_entry.iter().flatten() {
        // A category already listed is not listed again.
        if !seen.contains(category) {
            seen.push(category.clone());
        }
    }
    seen
}

/// What "Pin to top" / "Unpin from top" asks for: the opposite of the repository's flag.
pub fn pin_action(target: &Target) -> Action {
    Action::SetFavorite(!target.favorite)
}

/// What the row named `id` asks for.
pub fn action_of(id: &str) -> Option<Action> {
    match id {
        "open" => Some(Action::Open),
        "show" => Some(Action::Reveal),
        "categories" => Some(Action::ShowCategories),
        "remove" => Some(Action::Remove),
        "cat-none" => Some(Action::SetCategory(None)),
        "cat-add" => Some(Action::AddCategory),
        // "pin" depends on the repository (see `pin_action`), so the caller decides it.
        // A category: its name follows the colon.
        other => other
            .strip_prefix("cat:")
            .map(|name| Action::SetCategory(Some(name.to_owned()))),
    }
}

/// The command an action runs on `path`; the actions that only change the menu run none.
pub fn intent_of(action: &Action, path: &str) -> Option<Intent> {
    match action {
        Action::Open => Some(Intent::run("workspace.open", serde_json::json!({ "path": path }))),
        Action::Reveal => Some(Intent::run(
            "external.reveal",
            serde_json::json!({ "path": path }),
        )),
        Action::SetFavorite(favorite) => Some(Intent::run(
            "recent.setFavorite",
            serde_json::json!({ "path": path, "favorite": favorite }),
        )),
        Action::SetCategory(category) => Some(Intent::run(
            "recent.setCategory",
            serde_json::json!({ "path": path, "category": category }),
        )),
        // `recent.remove` takes the path itself, not an object.
        Action::Remove => Some(Intent::run("recent.remove", serde_json::json!(path))),
        // These two only change what the menu shows.
        Action::ShowCategories | Action::AddCategory => None,
    }
}

/// The category the Prompt's answer names: the trimmed text, none for a cancel or a blank answer.
pub fn category_from_answer(answer: Option<&str>) -> Option<String> {
    let trimmed = answer?.trim();
    // A blank name makes no category.
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.to_owned())
}

/// Where a menu of `size` goes when its corner is asked at `at` in a window of `window` (`clampToViewport`): too far right it slides
/// in, or flips to end at `flip_to` (a submenu's parent) when there is one; too low it slides up; never nearer than 4 px to an edge.
pub fn menu_origin(at: Pos2, size: Vec2, window: Vec2, flip_to: Option<f32>) -> Pos2 {
    let max_left = window.x - size.x - MARGIN;
    let max_top = window.y - size.y - MARGIN;
    let mut left = at.x;
    let mut top = at.y;
    // 1. Too far right: a submenu ends at its parent's left edge, any other menu slides in.
    if left > max_left {
        left = match flip_to {
            Some(parent_left) => parent_left - size.x,
            None => max_left,
        };
    }
    // 2. Too low: slides up, but not above the margin.
    if top > max_top {
        top = max_top.max(MARGIN);
    }
    // 3. Never nearer than the margin to the left edge.
    Pos2::new(left.max(MARGIN), top)
}

/// Whether the cascade is open after the pointer moved: it opens on the "Categories" row and closes on any other row of the menu;
/// elsewhere (in the cascade, or outside both) it stays as it was.
pub fn cascade_after_hover(open: bool, hovered_row: Option<&str>, in_cascade: bool) -> bool {
    // 1. The pointer in the cascade keeps it open whatever else is true.
    if in_cascade {
        return true;
    }
    // 2. On a row of the menu: only "Categories" has a cascade.
    match hovered_row {
        Some(id) => id == "categories",
        None => open,
    }
}

/// Where the cascade's corner is asked: the right edge of the "Categories" row, at its top (`renderSubmenu`).
pub fn cascade_corner(categories_row: Rect) -> Pos2 {
    categories_row.right_top()
}

/// The menu that is open: the repository it is about, where the pointer was, and whether the cascade shows.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenMenu {
    pub path: String,
    pub at: Pos2,
    pub cascade: bool,
}

/// UI-only state of the row menu.
#[derive(Clone, Debug, Default)]
pub struct MenuState {
    /// The open menu, if any.
    pub open: Option<OpenMenu>,
    /// The repository the Prompt for a new category's name is about.
    pub category_for: Option<String>,
    /// The repository whose folder "Locate…" is looking for, while the folder picker is open.
    pub locating: Option<String>,
}

impl MenuState {
    /// A right click on the row of `path` opens its menu with the corner at `at` (whatever menu was open is replaced).
    pub fn open_at(&mut self, path: &str, at: Pos2) {
        self.open = Some(OpenMenu {
            path: path.to_owned(),
            at,
            cascade: false,
        });
    }
}

/// The popover's width: the widest label, at least `min-width: 200px`.
fn width_of(ctx: &Context, entries: &[Entry]) -> f32 {
    crate::commit_dialog::menu_width(ctx, entries).max(MIN_WIDTH)
}

/// The rectangle of the row `id` among `entries` laid out in a box whose corner is `origin`.
fn row_rect(entries: &[Entry], origin: Pos2, width: f32, id: &str) -> Option<Rect> {
    let rects = entry_rects(origin, width, entries);
    entries.iter().zip(rects).find_map(|(entry, rect)| match entry {
        Entry::Row(row) if row.id == id => Some(rect),
        _ => None,
    })
}

/// The id of the row of `entries` under `pointer`.
fn row_under(entries: &[Entry], origin: Pos2, width: f32, pointer: Pos2) -> Option<String> {
    entry_rects(origin, width, entries)
        .into_iter()
        .zip(entries)
        .find_map(|(rect, entry)| match entry {
            Entry::Row(row) if rect.contains(pointer) => Some(row.id.clone()),
            _ => None,
        })
}

/// What the Prompt's answer decided: the command to run when it named a category.
pub fn take_category_answer(menu: &mut MenuState, prompt: &mut PromptState) -> Option<Intent> {
    let answer = prompt.take_answer(PROMPT_TOKEN)?;
    let path = menu.category_for.take()?;
    let name = category_from_answer(answer.as_deref())?;
    intent_of(&Action::SetCategory(Some(name)), &path)
}

/// Draws the open menu (and its cascade) above everything, and applies what was chosen. `targets` are the repositories in the history;
/// a menu whose repository left it closes. Escape or a press outside both boxes closes it.
pub fn show(
    ctx: &Context,
    targets: &[Target],
    menu: &mut MenuState,
    prompt: &mut PromptState,
    out: &mut Vec<Intent>,
) {
    let Some(open) = menu.open.clone() else {
        return;
    };
    // 1. The repository may have left the history (removed meanwhile): then there is no menu.
    let Some(target) = targets.iter().find(|t| t.path == open.path) else {
        menu.open = None;
        return;
    };
    let window = ctx.screen_rect().size();
    // 2. The main box: its place from the pointer, its rows from the repository as it is now.
    let entries = entries(target);
    let width = width_of(ctx, &entries);
    let size = popover_size(width, &entries);
    let origin = menu_origin(open.at, size, window, None);
    let main_box = Rect::from_min_size(origin, size);
    let Some(categories_row) = row_rect(&entries, origin, width, "categories") else {
        return;
    };
    // 3. The cascade: the categories in use, placed at the "Categories" row's right edge.
    let categories = categories_of(&targets.iter().map(|t| t.category.clone()).collect::<Vec<_>>());
    let cascade_entries = category_entries(&categories, target.category.as_deref());
    let cascade_width = width_of(ctx, &cascade_entries);
    let cascade_size = popover_size(cascade_width, &cascade_entries);
    let cascade_origin = menu_origin(
        cascade_corner(categories_row),
        cascade_size,
        window,
        Some(origin.x),
    );
    let cascade_box = Rect::from_min_size(cascade_origin, cascade_size);
    // 4. Whether the cascade shows follows the pointer over the rows.
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let hovered_row = pointer.and_then(|p| row_under(&entries, origin, width, p));
    let in_cascade = open.cascade && pointer.is_some_and(|p| cascade_box.contains(p));
    let cascade = cascade_after_hover(open.cascade, hovered_row.as_deref(), in_cascade);
    // 5. Draw: the main box, then the cascade above it.
    let anchor = Rect::from_min_size(open.at, Vec2::ZERO);
    let main = popover_menu::show_placed(
        ctx,
        "dashboard-menu",
        origin,
        anchor,
        width,
        &entries,
        &mut [],
        false,
        Order::Foreground,
    );
    let mut cascade_outcome = popover_menu::Outcome::default();
    if cascade {
        cascade_outcome = popover_menu::show_placed(
            ctx,
            "dashboard-menu-cascade",
            cascade_origin,
            categories_row,
            cascade_width,
            &cascade_entries,
            &mut [],
            false,
            Order::Foreground,
        );
    }
    // 6. A row was chosen: "Categories" opens the cascade; every other row acts and closes the menu.
    let chosen = cascade_outcome.chosen.clone().or(main.chosen.clone());
    if let Some(id) = chosen {
        let action = if id == "pin" {
            Some(pin_action(target))
        } else {
            action_of(&id)
        };
        match action {
            Some(Action::ShowCategories) => {
                menu.open = Some(OpenMenu {
                    cascade: true,
                    ..open
                });
            }
            Some(Action::AddCategory) => {
                menu.open = None;
                menu.category_for = Some(target.path.clone());
                prompt.ask(
                    Prompt::new(PROMPT_TOKEN, "Category", "Category name", "").refusing(categories, REFUSED),
                );
            }
            Some(action) => {
                menu.open = None;
                out.extend(intent_of(&action, &target.path));
            }
            None => menu.open = None,
        }
        return;
    }
    // 7. Escape closes it; so does a press outside both boxes (a press inside either one is not a press outside the other).
    let pressed = ctx.input(|i| i.pointer.any_pressed());
    let inside = pointer.is_some_and(|p| main_box.contains(p) || (cascade && cascade_box.contains(p)));
    if (main.close || cascade_outcome.close) && !(pressed && inside) {
        menu.open = None;
        return;
    }
    // 8. Nothing chosen and still open: remember whether the cascade shows.
    if cascade != open.cascade {
        menu.open = Some(OpenMenu { cascade, ..open });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_ui_kit::widgets::popover_menu::Entry;
    use serde_json::json;

    fn target(favorite: bool, category: Option<&str>) -> Target {
        Target {
            path: "/work/app".to_owned(),
            favorite,
            category: category.map(str::to_owned),
        }
    }

    /// The label of every row, a rule as "—".
    fn labels(entries: &[Entry]) -> Vec<String> {
        entries
            .iter()
            .map(|e| match e {
                Entry::Row(r) => r.label.clone(),
                Entry::Rule => "—".to_owned(),
                Entry::Search(_) => "search".to_owned(),
            })
            .collect()
    }

    fn row_of<'a>(entries: &'a [Entry], id: &str) -> &'a Row {
        entries
            .iter()
            .find_map(|e| match e {
                Entry::Row(r) if r.id == id => Some(r),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no row {id}"))
    }

    /// `repoMenu`: Open, Show in folder, a rule, Pin, Categories, a rule, Remove project from the list, in that order.
    #[test]
    fn the_menu_lists_the_original_rows_in_order() {
        let entries = entries(&target(false, None));
        assert_eq!(
            labels(&entries),
            [
                "Open",
                "Show in folder",
                "—",
                "Pin to top",
                "Categories",
                "—",
                "Remove project from the list"
            ]
        );
        let ids: Vec<&str> = entries
            .iter()
            .filter_map(|e| match e {
                Entry::Row(r) => Some(r.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(ids, ["open", "show", "pin", "categories", "remove"]);
        assert!(entries.iter().all(|e| match e {
            Entry::Row(r) => r.enabled,
            _ => true,
        }));
    }

    /// A pinned repository offers "Unpin from top" (`entry.isFavorite ? "Unpin from top" : "Pin to top"`).
    #[test]
    fn a_pinned_repository_offers_unpin() {
        let entries = entries(&target(true, None));
        assert_eq!(row_of(&entries, "pin").label, "Unpin from top");
    }

    /// Only "Categories" has an arrow (`renderArrow`: the mark of an item with children).
    #[test]
    fn only_the_categories_row_has_the_arrow() {
        let entries = entries(&target(false, None));
        assert_eq!(row_of(&entries, "categories").shortcut.as_deref(), Some(ARROW));
        for id in ["open", "show", "pin", "remove"] {
            assert_eq!(row_of(&entries, id).shortcut, None, "{id}");
        }
    }

    /// The cascade: "(none)" checked when the repository has no category, then every category, a rule, "Add new…".
    #[test]
    fn the_cascade_checks_the_repositorys_own_category() {
        let cats = vec!["Work".to_owned(), "OSS".to_owned()];
        let none = category_entries(&cats, None);
        assert_eq!(labels(&none), ["(none)", "Work", "OSS", "—", "Add new…"]);
        assert_eq!(row_of(&none, "cat-none").lead, Lead::Check(true));
        assert_eq!(row_of(&none, "cat:Work").lead, Lead::Check(false));
        assert_eq!(row_of(&none, "cat:OSS").lead, Lead::Check(false));
        assert_eq!(row_of(&none, "cat-add").lead, Lead::Check(false));
        // In "OSS": it alone is checked.
        let oss = category_entries(&cats, Some("OSS"));
        assert_eq!(row_of(&oss, "cat-none").lead, Lead::Check(false));
        assert_eq!(row_of(&oss, "cat:Work").lead, Lead::Check(false));
        assert_eq!(row_of(&oss, "cat:OSS").lead, Lead::Check(true));
    }

    /// With no category in use the cascade is "(none)" and "Add new…".
    #[test]
    fn the_cascade_without_categories_has_none_and_add() {
        assert_eq!(labels(&category_entries(&[], None)), ["(none)", "—", "Add new…"]);
    }

    /// A category named like a fixed row does not collide with it: a category "none" or "add" is its own row.
    #[test]
    fn a_category_named_none_is_not_the_none_row() {
        let cats = vec!["none".to_owned(), "add".to_owned()];
        let entries = category_entries(&cats, Some("none"));
        assert_eq!(row_of(&entries, "cat-none").lead, Lead::Check(false));
        assert_eq!(row_of(&entries, "cat:none").lead, Lead::Check(true));
        assert_eq!(
            action_of("cat:add"),
            Some(Action::SetCategory(Some("add".to_owned())))
        );
        assert_eq!(action_of("cat-add"), Some(Action::AddCategory));
    }

    /// `new Set(entries.flatMap(...))`: each category once, in the order of first appearance, entries without one skipped.
    #[test]
    fn categories_are_distinct_in_first_seen_order() {
        let per = [
            None,
            Some("Work".to_owned()),
            Some("OSS".to_owned()),
            Some("Work".to_owned()),
            None,
        ];
        assert_eq!(categories_of(&per), ["Work", "OSS"]);
        assert_eq!(categories_of(&[]), Vec::<String>::new());
    }

    /// Each row id asks for what its `onSelect` does.
    #[test]
    fn a_row_asks_for_what_the_original_does() {
        assert_eq!(action_of("open"), Some(Action::Open));
        assert_eq!(action_of("show"), Some(Action::Reveal));
        assert_eq!(action_of("categories"), Some(Action::ShowCategories));
        assert_eq!(action_of("remove"), Some(Action::Remove));
        assert_eq!(action_of("cat-none"), Some(Action::SetCategory(None)));
        assert_eq!(
            action_of("cat:Work"),
            Some(Action::SetCategory(Some("Work".to_owned())))
        );
        assert_eq!(action_of("cat-add"), Some(Action::AddCategory));
        assert_eq!(action_of("nonsense"), None);
    }

    /// "Pin to top" sets the favourite flag; "Unpin from top" clears it.
    #[test]
    fn pin_toggles_the_flag_by_the_label_it_showed() {
        // `pin` is a toggle: the flag it sets is the opposite of the repository's.
        assert_eq!(pin_action(&target(false, None)), Action::SetFavorite(true));
        assert_eq!(pin_action(&target(true, None)), Action::SetFavorite(false));
    }

    /// The command each action runs, with the parameters core's commands take.
    #[test]
    fn the_actions_run_the_commands_of_the_original() {
        let at = |a: Action| intent_of(&a, "/work/app");
        let run = |id: &str, params: serde_json::Value| Some(Intent::run(id, params));
        assert_eq!(
            at(Action::Open),
            run("workspace.open", json!({"path": "/work/app"}))
        );
        assert_eq!(
            at(Action::Reveal),
            run("external.reveal", json!({"path": "/work/app"}))
        );
        assert_eq!(
            at(Action::SetFavorite(true)),
            run(
                "recent.setFavorite",
                json!({"path": "/work/app", "favorite": true})
            )
        );
        assert_eq!(
            at(Action::SetCategory(Some("Work".into()))),
            run(
                "recent.setCategory",
                json!({"path": "/work/app", "category": "Work"})
            )
        );
        assert_eq!(
            at(Action::SetCategory(None)),
            run(
                "recent.setCategory",
                json!({"path": "/work/app", "category": null})
            )
        );
        // `recent.remove` takes the path itself.
        assert_eq!(at(Action::Remove), run("recent.remove", json!("/work/app")));
        // The two that only change the menu run nothing.
        assert_eq!(at(Action::ShowCategories), None);
        assert_eq!(at(Action::AddCategory), None);
    }

    /// `name !== undefined && name.trim().length > 0`: a cancel or a blank name makes no category; the text is trimmed.
    #[test]
    fn a_new_category_is_the_trimmed_answer() {
        assert_eq!(category_from_answer(Some("  Work ")), Some("Work".to_owned()));
        assert_eq!(category_from_answer(Some("OSS")), Some("OSS".to_owned()));
        assert_eq!(category_from_answer(Some("   ")), None);
        assert_eq!(category_from_answer(Some("")), None);
        assert_eq!(category_from_answer(None), None);
    }

    /// `clampToViewport`: the corner is where the pointer was when the menu fits.
    #[test]
    fn a_menu_opens_with_its_corner_at_the_pointer() {
        let size = Vec2::new(220.0, 150.0);
        let window = Vec2::new(1280.0, 773.0);
        assert_eq!(
            menu_origin(Pos2::new(100.0, 100.0), size, window, None),
            Pos2::new(100.0, 100.0)
        );
    }

    /// Too far right it slides in 4 px from the edge; too low it slides up the same; never nearer than 4 px to the top or left.
    #[test]
    fn a_menu_slides_inside_the_window() {
        let size = Vec2::new(220.0, 150.0);
        let window = Vec2::new(1280.0, 773.0);
        assert_eq!(
            menu_origin(Pos2::new(1200.0, 100.0), size, window, None),
            Pos2::new(1280.0 - 220.0 - 4.0, 100.0)
        );
        assert_eq!(
            menu_origin(Pos2::new(100.0, 700.0), size, window, None),
            Pos2::new(100.0, 773.0 - 150.0 - 4.0)
        );
        // A window smaller than the menu: pinned to the 4 px margin.
        assert_eq!(
            menu_origin(
                Pos2::new(50.0, 50.0),
                Vec2::new(300.0, 300.0),
                Vec2::new(200.0, 200.0),
                None
            ),
            Pos2::new(4.0, 4.0)
        );
    }

    /// A submenu with no room on the right flips to the left of its parent (the comment of `getFlippedLeft`: "a submenu flips to the
    /// parent's left side"), and slides up like any menu.
    #[test]
    fn a_cascade_flips_to_the_left_of_its_parent() {
        let size = Vec2::new(220.0, 150.0);
        let window = Vec2::new(1280.0, 773.0);
        // Room on the right: it opens there, at the row's top.
        assert_eq!(
            menu_origin(Pos2::new(600.0, 200.0), size, window, Some(380.0)),
            Pos2::new(600.0, 200.0)
        );
        // No room: its right edge meets the parent's left edge.
        assert_eq!(
            menu_origin(Pos2::new(1150.0, 200.0), size, window, Some(930.0)),
            Pos2::new(930.0 - 220.0, 200.0)
        );
    }

    /// The cascade's corner is the "Categories" row's right edge at its top.
    #[test]
    fn the_cascade_starts_at_the_right_edge_of_its_row() {
        let row = Rect::from_min_max(Pos2::new(105.0, 172.0), Pos2::new(315.0, 196.0));
        assert_eq!(cascade_corner(row), Pos2::new(315.0, 172.0));
    }

    /// Hovering "Categories" opens the cascade, hovering another row of the menu closes it, and the pointer in the cascade or outside
    /// both leaves it as it was.
    #[test]
    fn the_cascade_follows_the_pointer_over_the_rows() {
        assert!(cascade_after_hover(false, Some("categories"), false));
        assert!(!cascade_after_hover(true, Some("remove"), false));
        assert!(!cascade_after_hover(true, Some("open"), false));
        assert!(
            cascade_after_hover(true, None, true),
            "the cascade itself keeps it"
        );
        assert!(cascade_after_hover(true, None, false), "outside both: unchanged");
        assert!(!cascade_after_hover(false, None, false));
        assert!(cascade_after_hover(true, Some("categories"), false));
    }
}
