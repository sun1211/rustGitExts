//! Tree view (`$SRC` tree-view.tsx): flattened rows, twisty, selection, keyboard.

use super::a11y::tag;
use egui::Ui;
use std::collections::BTreeSet;

/// A node; `has_more` marks a node whose children are not loaded yet (lazy).
#[derive(Clone, Debug, Default)]
pub struct TreeNode {
    pub id: String,
    pub label: String,
    pub children: Vec<TreeNode>,
    pub has_more: bool,
}

/// One visible row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlatRow {
    pub id: String,
    pub label: String,
    pub depth: usize,
    pub has_children: bool,
    pub is_expanded: bool,
}

/// Rows of expanded nodes only, in display order; nothing below a collapsed ancestor.
pub fn flatten_tree(nodes: &[TreeNode], expanded: &BTreeSet<String>) -> Vec<FlatRow> {
    let mut rows = Vec::new();
    flatten_into(nodes, expanded, 0, &mut rows);
    rows
}

fn flatten_into(nodes: &[TreeNode], expanded: &BTreeSet<String>, depth: usize, rows: &mut Vec<FlatRow>) {
    for node in nodes {
        // 1. Only nodes with (or able to load) children can be expanded.
        let has_children = !node.children.is_empty() || node.has_more;
        let is_expanded = has_children && expanded.contains(&node.id);
        rows.push(FlatRow {
            id: node.id.clone(),
            label: node.label.clone(),
            depth,
            has_children,
            is_expanded,
        });
        // 2. Descend only through expanded nodes.
        if is_expanded {
            flatten_into(&node.children, expanded, depth + 1, rows);
        }
    }
}

/// What the user did in the tree.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeEvents {
    /// `(id, expand)` — the twisty was clicked or Left/Right pressed.
    pub toggle: Option<(String, bool)>,
    /// Selected id (click or Up/Down).
    pub select: Option<String>,
    /// Row right-clicked.
    pub context: Option<String>,
}

/// Next row id for Up/Down, clamped.
pub fn step_row(rows: &[FlatRow], selected: Option<&str>, step: i32) -> Option<String> {
    if rows.is_empty() {
        return None;
    }
    let current = selected
        .and_then(|s| rows.iter().position(|r| r.id == s))
        .map_or(-1, |p| p as i32);
    let next = (current + step).clamp(0, rows.len() as i32 - 1);
    rows.get(next as usize).map(|r| r.id.clone())
}

/// Draws the tree.
pub fn tree_view(
    ui: &mut Ui,
    nodes: &[TreeNode],
    expanded: &BTreeSet<String>,
    selected: Option<&str>,
    test_id: Option<&str>,
) -> TreeEvents {
    let rows = flatten_tree(nodes, expanded);
    let mut events = TreeEvents::default();
    let mut focused = false;
    let outer = ui.vertical(|ui| {
        for row in &rows {
            ui.horizontal(|ui| {
                ui.add_space(row.depth as f32 * 14.0);
                // 1. The twisty toggles without selecting.
                if row.has_children {
                    let glyph = if row.is_expanded { "▾" } else { "▸" };
                    let twisty = ui.small_button(glyph);
                    tag(ui.ctx(), &twisty, Some(&format!("twisty-{}", row.id)));
                    if twisty.clicked() {
                        events.toggle = Some((row.id.clone(), !row.is_expanded));
                    }
                } else {
                    ui.add_space(18.0);
                }
                // 2. The label selects.
                let response = ui.selectable_label(selected == Some(row.id.as_str()), &row.label);
                tag(ui.ctx(), &response, Some(&format!("node-{}", row.id)));
                focused |= response.has_focus();
                if response.clicked() {
                    events.select = Some(row.id.clone());
                }
                if response.secondary_clicked() {
                    events.context = Some(row.id.clone());
                }
            });
        }
    });
    tag(ui.ctx(), &outer.response, test_id);
    // 3. Keyboard: Up/Down move, Right expands, Left collapses.
    if focused || outer.response.hovered() {
        let step = ui.input(|i| {
            i32::from(i.key_pressed(egui::Key::ArrowDown)) - i32::from(i.key_pressed(egui::Key::ArrowUp))
        });
        if step != 0 {
            events.select = step_row(&rows, selected, step);
        }
        if let Some(row) = selected.and_then(|s| rows.iter().find(|r| r.id == s)) {
            if row.has_children && !row.is_expanded && ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                events.toggle = Some((row.id.clone(), true));
            }
            if row.is_expanded && ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                events.toggle = Some((row.id.clone(), false));
            }
        }
    }
    events
}
