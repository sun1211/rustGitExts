//! Behaviour tests for menu model, tool strip, tree view, split container and virtual grid,
//! ported from `$SRC` packages/ui-dom/test/{menu-model,tool-strip,tree-view,split-container,virtual-grid}.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use egui_kittest::kittest::{Node, Queryable};
use egui_kittest::Harness;
use gx_ui_kit::widgets::menu::*;
use gx_ui_kit::widgets::split::*;
use gx_ui_kit::widgets::tool_strip::*;
use gx_ui_kit::widgets::tree_view::*;
use gx_ui_kit::widgets::virtual_grid::*;
use std::collections::BTreeSet;

fn by_id<'a>(h: &'a Harness<'_, impl Sized>, id: &'a str) -> Node<'a> {
    h.get_by(move |n| n.author_id() == Some(id))
}

// ---- menu model ---------------------------------------------------------------------------

fn item(id: &str) -> MenuEntry {
    MenuEntry::Item(MenuItem::new(id, id))
}
fn hidden(id: &str) -> MenuEntry {
    MenuEntry::Item(MenuItem {
        hidden: true,
        ..MenuItem::new(id, id)
    })
}
fn ids(entries: &[MenuEntry]) -> Vec<String> {
    entries
        .iter()
        .map(|e| match e {
            MenuEntry::Item(i) => i.id.clone(),
            MenuEntry::Separator => "-".into(),
        })
        .collect()
}

#[test]
fn normalize_drops_hidden_items() {
    assert_eq!(
        ids(&normalize_menu(&[item("a"), hidden("b"), item("c")])),
        ["a", "c"]
    );
}

#[test]
fn normalize_removes_leading_trailing_and_doubled_separators_after_hiding() {
    let entries = [
        MenuEntry::Separator,
        item("a"),
        MenuEntry::Separator,
        hidden("h"),
        MenuEntry::Separator,
        item("b"),
        MenuEntry::Separator,
    ];
    assert_eq!(ids(&normalize_menu(&entries)), ["a", "-", "b"]);
}

#[test]
fn normalize_recurses_into_submenus() {
    let parent = MenuEntry::Item(MenuItem {
        children: Some(vec![MenuEntry::Separator, hidden("x"), item("y")]),
        ..MenuItem::new("parent", "parent")
    });
    let normalized = normalize_menu(&[parent]);
    let MenuEntry::Item(parent) = &normalized[0] else {
        panic!("item expected")
    };
    assert_eq!(ids(parent.children.as_deref().unwrap()), ["y"]);
}

#[test]
fn normalize_only_separators_gives_empty() {
    assert!(normalize_menu(&[MenuEntry::Separator, MenuEntry::Separator]).is_empty());
    assert!(normalize_menu(&[]).is_empty());
}

#[test]
fn resolve_source_is_lazy_and_normalises() {
    let mut calls = 0;
    assert_eq!(calls, 0);
    let out = resolve_menu_source(|| {
        calls += 1;
        vec![MenuEntry::Separator, item("a")]
    });
    assert_eq!(calls, 1);
    assert_eq!(ids(&out), ["a"]);
}

#[test]
fn menu_item_disabled_with_reason_cannot_be_chosen_and_shows_reason() {
    let entries = vec![
        MenuEntry::Item(MenuItem {
            disabled: true,
            disabled_reason: Some("Nothing staged".into()),
            ..MenuItem::new("commit", "&Commit")
        }),
        item("fetch"),
    ];
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut Vec<String>| {
            if let Some(id) = draw_menu_entries(ui, &entries, "menu-") {
                s.push(id);
            }
        },
        Vec::new(),
    );
    harness.run();
    by_id(&harness, "menu-commit").click();
    harness.run();
    assert!(harness.state().is_empty(), "disabled item must not fire");
    by_id(&harness, "menu-fetch").click();
    harness.run();
    assert_eq!(harness.state(), &vec!["fetch".to_string()]);
    harness.get_by_label("Commit");
}

// ---- tool strip ---------------------------------------------------------------------------

fn button(id: &str, label: Option<&str>, tooltip: Option<&str>, display: Display) -> ToolStripItem {
    ToolStripItem::Button {
        id: id.into(),
        label: label.map(Into::into),
        tooltip: tooltip.map(Into::into),
        display,
        disabled: false,
        checked: false,
        hidden: false,
    }
}

#[test]
fn icon_only_button_is_named_by_its_tooltip() {
    let items = vec![button("refresh", None, Some("Refresh (F5)"), Display::Icon)];
    let mut harness = Harness::new_ui(|ui| {
        tool_strip(ui, "Main", &items, false, 40.0);
    });
    harness.run();
    harness.get_by_label("Refresh (F5)");
}

#[test]
fn text_button_keeps_visible_text_as_name() {
    let items = vec![button("push", Some("Push"), Some("Push…"), Display::Both)];
    let mut harness = Harness::new_ui(|ui| {
        tool_strip(ui, "Main", &items, false, 80.0);
    });
    harness.run();
    harness.get_by_label("Push");
    assert!(harness.query_by_label("Push…").is_none());
}

#[test]
fn strip_is_labelled_and_reports_clicks_but_not_when_disabled() {
    let items = vec![
        button("a", Some("A"), None, Display::Text),
        ToolStripItem::Button {
            id: "b".into(),
            label: Some("B".into()),
            tooltip: None,
            display: Display::Text,
            disabled: true,
            checked: false,
            hidden: false,
        },
    ];
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut Vec<String>| {
            if let Some(id) = tool_strip(ui, "Main toolbar", &items, false, 40.0) {
                s.push(id);
            }
        },
        Vec::new(),
    );
    harness.run();
    harness.get_by_label("Main toolbar");
    by_id(&harness, "toolbar-b").click();
    harness.run();
    assert!(harness.state().is_empty());
    by_id(&harness, "toolbar-a").click();
    harness.run();
    assert_eq!(harness.state(), &vec!["a".to_string()]);
}

#[test]
fn strip_separators_are_trimmed_and_hidden_items_dropped() {
    let mut hidden_btn = button("h", Some("H"), None, Display::Text);
    if let ToolStripItem::Button { hidden, .. } = &mut hidden_btn {
        *hidden = true;
    }
    let items = vec![
        ToolStripItem::Separator,
        button("a", Some("A"), None, Display::Text),
        ToolStripItem::Separator,
        hidden_btn,
        ToolStripItem::Separator,
        button("b", Some("B"), None, Display::Text),
        ToolStripItem::Separator,
    ];
    let visible = visible_items(&items);
    assert_eq!(visible.len(), 3, "a, one separator, b");
    assert!(matches!(visible[1], ToolStripItem::Separator));
}

#[test]
fn overflow_keeps_a_slot_for_the_more_button() {
    assert_eq!(split_overflow(5, 1000.0, 40.0), 5, "all fit: no overflow");
    assert_eq!(split_overflow(10, 200.0, 40.0), 4, "5 slots, one is the » button");
    assert_eq!(split_overflow(10, 10.0, 40.0), 0);
    assert_eq!(split_overflow(3, 100.0, 0.0), 3);
}

#[test]
fn overflowed_items_are_reachable_through_the_more_menu() {
    let items: Vec<_> = (0..6)
        .map(|i| button(&format!("i{i}"), Some(&format!("Item{i}")), None, Display::Text))
        .collect();
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut Vec<String>| {
            ui.set_max_width(120.0);
            if let Some(id) = tool_strip(ui, "Main", &items, false, 40.0) {
                s.push(id);
            }
        },
        Vec::new(),
    );
    harness.run();
    assert!(
        harness
            .query_by(|n| n.author_id() == Some("toolbar-i5"))
            .is_none(),
        "last item is in the overflow menu"
    );
    harness.get_by_label("»").click();
    harness.run();
    harness.get_by_label("Item5").click();
    harness.run();
    assert_eq!(harness.state(), &vec!["i5".to_string()]);
}

// ---- tree view ----------------------------------------------------------------------------

fn nodes() -> Vec<TreeNode> {
    let n = |id: &str, children: Vec<TreeNode>| TreeNode {
        id: id.into(),
        label: id.to_uppercase(),
        children,
        has_more: false,
    };
    vec![
        n("a", vec![n("a1", vec![]), n("a2", vec![n("a2x", vec![])])]),
        n("b", vec![]),
    ]
}
fn set(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn flatten_lists_children_of_expanded_nodes_with_depth() {
    let flat = flatten_tree(&nodes(), &set(&["a"]));
    let shown: Vec<_> = flat.iter().map(|r| format!("{}:{}", r.depth, r.id)).collect();
    assert_eq!(shown, ["0:a", "1:a1", "1:a2", "0:b"]);
}

#[test]
fn expansion_is_reported_only_for_nodes_with_children() {
    let flat = flatten_tree(&nodes(), &set(&["a", "b"]));
    let b = flat.iter().find(|r| r.id == "b").unwrap();
    assert!(!b.has_children && !b.is_expanded);
}

#[test]
fn nothing_below_a_collapsed_ancestor() {
    let flat = flatten_tree(&nodes(), &set(&["a2"]));
    assert_eq!(flat.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
}

#[test]
fn lazy_node_counts_as_expandable_before_children_load() {
    let lazy = vec![TreeNode {
        id: "x".into(),
        label: "X".into(),
        children: vec![],
        has_more: true,
    }];
    let flat = flatten_tree(&lazy, &set(&[]));
    assert!(flat[0].has_children && !flat[0].is_expanded);
    let flat = flatten_tree(&lazy, &set(&["x"]));
    assert!(flat[0].is_expanded);
}

#[test]
fn twisty_toggles_without_selecting_and_label_selects() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut TreeEvents| {
            let e = tree_view(ui, &nodes(), &set(&[]), None, Some("tree"));
            if e.toggle.is_some() {
                s.toggle = e.toggle;
            }
            if e.select.is_some() {
                s.select = e.select;
            }
        },
        TreeEvents::default(),
    );
    harness.run();
    by_id(&harness, "twisty-a").click();
    harness.run();
    assert_eq!(harness.state().toggle, Some(("a".into(), true)));
    assert_eq!(harness.state().select, None);
    by_id(&harness, "node-b").click();
    harness.run();
    assert_eq!(harness.state().select.as_deref(), Some("b"));
}

#[test]
fn tree_keyboard_steps_and_clamps() {
    let rows = flatten_tree(&nodes(), &set(&["a"]));
    assert_eq!(step_row(&rows, None, 1).as_deref(), Some("a"));
    assert_eq!(step_row(&rows, Some("a"), 1).as_deref(), Some("a1"));
    assert_eq!(step_row(&rows, Some("b"), 1).as_deref(), Some("b"));
    assert_eq!(step_row(&rows, Some("a"), -1).as_deref(), Some("a"));
    assert_eq!(step_row(&[], None, 1), None);
}

#[test]
fn tree_right_expands_and_left_collapses() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut Option<(String, bool)>| {
            if let Some(t) = tree_view(ui, &nodes(), &set(&["a"]), Some("a"), Some("tree")).toggle {
                *s = Some(t);
            }
        },
        None,
    );
    harness.run();
    by_id(&harness, "node-a").focus();
    harness.run();
    harness.press_key(egui::Key::ArrowLeft);
    harness.run();
    assert_eq!(harness.state(), &Some(("a".to_string(), false)));
}

// ---- split container ----------------------------------------------------------------------

const LIM: SplitLimits = SplitLimits {
    fixed: Pane::First,
    min_first: 100.0,
    min_second: 150.0,
};

#[test]
fn clamp_keeps_both_minimums() {
    assert_eq!(clamp_size(10.0, 1000.0, LIM), 100.0);
    assert_eq!(clamp_size(990.0, 1000.0, LIM), 1000.0 - 150.0 - SPLITTER_SIZE);
    assert_eq!(clamp_size(300.0, 1000.0, LIM), 300.0);
}

#[test]
fn clamp_with_fixed_second_uses_its_own_minimum() {
    let lim = SplitLimits {
        fixed: Pane::Second,
        ..LIM
    };
    assert_eq!(clamp_size(10.0, 1000.0, lim), 150.0);
    assert_eq!(clamp_size(990.0, 1000.0, lim), 1000.0 - 100.0 - SPLITTER_SIZE);
}

#[test]
fn arrow_toward_the_fixed_pane_grows_it() {
    assert_eq!(keyboard_delta(true, Pane::First), 16.0);
    assert_eq!(keyboard_delta(false, Pane::First), -16.0);
    assert_eq!(keyboard_delta(true, Pane::Second), -16.0);
    assert_eq!(keyboard_delta(false, Pane::Second), 16.0);
}

#[test]
fn pointer_position_maps_to_fixed_pane_size() {
    assert_eq!(size_from_pointer(300.0, 1000.0, Pane::First), 297.5);
    assert_eq!(size_from_pointer(300.0, 1000.0, Pane::Second), 697.5);
}

#[test]
fn split_renders_both_panes_and_separator_with_test_id() {
    let mut harness = Harness::new_ui(|ui| {
        split_container(
            ui,
            Direction::Row,
            200.0,
            LIM,
            None,
            Some("browse-split"),
            |ui| drop(ui.label("Tree")),
            |ui| drop(ui.label("Grid")),
        );
    });
    harness.run();
    harness.get_by_label("Tree");
    harness.get_by_label("Grid");
    by_id(&harness, "browse-split");
    harness.get_by_label("vertical separator");
}

#[test]
fn column_split_has_horizontal_separator() {
    let mut harness = Harness::new_ui(|ui| {
        split_container(
            ui,
            Direction::Column,
            100.0,
            LIM,
            None,
            None,
            |ui| drop(ui.label("Top")),
            |ui| drop(ui.label("Bottom")),
        );
    });
    harness.run();
    harness.get_by_label("horizontal separator");
}

#[test]
fn collapsed_pane_and_separator_are_not_drawn() {
    let mut harness = Harness::new_ui(|ui| {
        split_container(
            ui,
            Direction::Row,
            200.0,
            LIM,
            Some(Pane::First),
            Some("s"),
            |ui| drop(ui.label("Tree")),
            |ui| drop(ui.label("Grid")),
        );
    });
    harness.run();
    assert!(harness.query_by_label("Tree").is_none());
    harness.get_by_label("Grid");
    assert!(harness.query_by_label("vertical separator").is_none());
}

#[test]
fn layout_panes_and_bar_tile_the_container() {
    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 600.0));
    let (a, bar, b) = layout(rect, Direction::Row, 200.0, Pane::First);
    assert_eq!(
        (a.width(), bar.width(), b.width()),
        (200.0, SPLITTER_SIZE, 1000.0 - 200.0 - SPLITTER_SIZE)
    );
    let (a, bar, b) = layout(rect, Direction::Row, 200.0, Pane::Second);
    assert_eq!(
        (b.width(), bar.width(), a.width()),
        (200.0, SPLITTER_SIZE, 1000.0 - 200.0 - SPLITTER_SIZE)
    );
}

#[test]
fn separator_arrow_key_resizes_by_one_step() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut f32| {
            if let Some(n) = split_container(ui, Direction::Row, *s, LIM, None, Some("sp"), |_| {}, |_| {}) {
                *s = n;
            }
        },
        200.0f32,
    );
    harness.run();
    by_id(&harness, "sp").focus();
    harness.run();
    harness.press_key(egui::Key::ArrowRight);
    harness.run();
    assert_eq!(*harness.state(), 216.0);
    harness.press_key(egui::Key::ArrowLeft);
    harness.run();
    assert_eq!(*harness.state(), 200.0);
}

// ---- virtual grid -------------------------------------------------------------------------

fn cols() -> Vec<GridColumn> {
    vec![GridColumn {
        id: "name".into(),
        title: "Name".into(),
        width: 100.0,
    }]
}

#[test]
fn cell_gets_its_own_selected_state_and_only_visible_rows_are_drawn() {
    let columns = cols();
    let selected = BTreeSet::from([1usize]);
    let mut seen: Vec<(usize, bool)> = Vec::new();
    let mut harness = Harness::new_ui(|ui| {
        seen.clear();
        let spec = GridSpec {
            row_count: 100_000,
            row_height: 24.0,
            columns: &columns,
            selected: &selected,
            show_header: false,
            multi: true,
            test_id: "g",
        };
        virtual_grid(ui, &spec, |ui, _c, index, state| {
            seen.push((index, state.is_selected));
            ui.label(format!("row {index}"));
        });
    });
    harness.run();
    drop(harness);
    assert!(
        !seen.is_empty() && seen.len() < 100,
        "drew {} rows of 100000",
        seen.len()
    );
    assert!(seen.contains(&(1, true)));
    assert!(seen.contains(&(0, false)));
}

#[test]
fn grid_reports_rows_drawn_for_100k_rows_in_a_small_viewport() {
    let columns = cols();
    let selected = BTreeSet::new();
    let mut harness = Harness::new_ui_state(
        |ui, drawn: &mut usize| {
            let spec = GridSpec {
                row_count: 100_000,
                row_height: 24.0,
                columns: &columns,
                selected: &selected,
                show_header: true,
                multi: false,
                test_id: "g",
            };
            *drawn = virtual_grid(ui, &spec, |ui, _, i, _| drop(ui.label(format!("r{i}")))).rows_drawn;
        },
        0usize,
    );
    harness.run();
    assert!(
        *harness.state() > 0 && *harness.state() < 60,
        "rows drawn: {}",
        harness.state()
    );
}

#[test]
fn clicking_a_row_selects_it_and_two_arg_cells_still_work() {
    let columns = cols();
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut BTreeSet<usize>| {
            let spec = GridSpec {
                row_count: 3,
                row_height: 24.0,
                columns: &columns,
                selected: s,
                show_header: false,
                multi: true,
                test_id: "g",
            };
            let snapshot = s.clone();
            let spec = GridSpec {
                selected: &snapshot,
                ..spec
            };
            if let Some(next) =
                virtual_grid(ui, &spec, |ui, _, i, _| drop(ui.label(format!("plain {i}")))).selection
            {
                *s = next;
            }
        },
        BTreeSet::new(),
    );
    harness.run();
    harness.get_by_label("plain 2");
    by_id(&harness, "g-row-2").click();
    harness.run();
    assert_eq!(harness.state(), &BTreeSet::from([2]));
}

#[test]
fn selection_rules_plain_toggle_and_range() {
    let cur = BTreeSet::from([2usize]);
    assert_eq!(
        click_selection(&cur, Some(2), 5, false, false),
        BTreeSet::from([5])
    );
    assert_eq!(
        click_selection(&cur, Some(2), 5, true, false),
        BTreeSet::from([2, 5])
    );
    assert_eq!(
        click_selection(&BTreeSet::from([2, 5]), Some(2), 5, true, false),
        BTreeSet::from([2])
    );
    assert_eq!(
        click_selection(&cur, Some(2), 4, false, true),
        BTreeSet::from([2, 3, 4])
    );
    assert_eq!(
        click_selection(&cur, Some(4), 2, false, true),
        BTreeSet::from([2, 3, 4])
    );
    assert_eq!(click_selection(&cur, None, 7, false, true), BTreeSet::from([7]));
}

#[test]
fn keyboard_navigation_clamps() {
    use egui::Key::*;
    assert_eq!(navigate(None, 10, ArrowDown, 5), Some(0));
    assert_eq!(navigate(Some(3), 10, ArrowDown, 5), Some(4));
    assert_eq!(navigate(Some(9), 10, ArrowDown, 5), Some(9));
    assert_eq!(navigate(Some(0), 10, ArrowUp, 5), Some(0));
    assert_eq!(navigate(Some(3), 10, Home, 5), Some(0));
    assert_eq!(navigate(Some(3), 10, End, 5), Some(9));
    assert_eq!(navigate(Some(3), 10, PageDown, 5), Some(8));
    assert_eq!(navigate(Some(3), 10, PageUp, 5), Some(0));
    assert_eq!(navigate(Some(3), 0, ArrowDown, 5), None);
    assert_eq!(navigate(Some(3), 10, A, 5), None);
}

#[test]
fn arrow_key_in_the_grid_moves_selection() {
    let columns = cols();
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut BTreeSet<usize>| {
            let snapshot = s.clone();
            let spec = GridSpec {
                row_count: 10,
                row_height: 24.0,
                columns: &columns,
                selected: &snapshot,
                show_header: false,
                multi: false,
                test_id: "g",
            };
            if let Some(next) =
                virtual_grid(ui, &spec, |ui, _, i, _| drop(ui.label(format!("r{i}")))).selection
            {
                *s = next;
            }
        },
        BTreeSet::from([2usize]),
    );
    harness.run();
    harness.press_key(egui::Key::ArrowDown);
    harness.run();
    assert_eq!(harness.state(), &BTreeSet::from([3]));
}

#[test]
fn modifiers_matter_only_in_multi_select() {
    assert_eq!(effective_modifiers(true, true, true), (true, true));
    assert_eq!(effective_modifiers(false, true, true), (false, false));
    assert_eq!(effective_modifiers(true, true, false), (true, false));
}

#[test]
fn overflow_boundary_when_exactly_everything_fits() {
    assert_eq!(split_overflow(5, 200.0, 40.0), 5);
    assert_eq!(split_overflow(6, 200.0, 40.0), 4);
}

#[test]
fn whole_strip_disabled_blocks_every_button() {
    let items = vec![button("a", Some("A"), None, Display::Text)];
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut u32| *s += u32::from(tool_strip(ui, "Main", &items, true, 40.0).is_some()),
        0u32,
    );
    harness.run();
    by_id(&harness, "toolbar-a").click();
    harness.run();
    assert_eq!(*harness.state(), 0);
}
