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

/// What the keys of a tree need to know of one visible row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyRow {
    pub depth: usize,
    /// A group's or a folder's header may only fold (`selectable: false`): Up and Down pass over it.
    pub selectable: bool,
    /// `None` for a row without children.
    pub expanded: Option<bool>,
}

/// What a key asks of a tree; the numbers are rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeMove {
    Select(usize),
    /// Open (`true`) or close the row.
    Toggle(usize, bool),
    Activate(usize),
}

/// The keys of a tree (`handleTreeKey`): Up and Down select, Home and End go to the ends, Right opens a row and then goes into it, Left
/// closes it or goes to its parent, Enter activates it.
pub fn tree_move(rows: &[KeyRow], current: Option<usize>, key: egui::Key) -> Option<TreeMove> {
    let here = current.and_then(|i| rows.get(i).map(|row| (i, *row)));
    let select = |i: usize| (i < rows.len()).then_some(TreeMove::Select(i));
    match key {
        // 1. Without a selected row, Up and Down go to the first one.
        egui::Key::ArrowDown => match here {
            None => select(0),
            Some((i, _)) => (i + 1..rows.len())
                .find(|n| rows[*n].selectable)
                .map(TreeMove::Select),
        },
        egui::Key::ArrowUp => match here {
            None => select(0),
            Some((i, _)) => (0..i).rev().find(|n| rows[*n].selectable).map(TreeMove::Select),
        },
        egui::Key::Home => select(0),
        egui::Key::End => rows.len().checked_sub(1).map(TreeMove::Select),
        // 2. Right: open, then into it.
        egui::Key::ArrowRight => match here? {
            (_, KeyRow { expanded: None, .. }) => None,
            (
                i,
                KeyRow {
                    expanded: Some(false),
                    ..
                },
            ) => Some(TreeMove::Toggle(i, true)),
            (i, _) => select(i + 1),
        },
        // 3. Left: close, or to the row it is in.
        egui::Key::ArrowLeft => match here? {
            (
                i,
                KeyRow {
                    expanded: Some(true), ..
                },
            ) => Some(TreeMove::Toggle(i, false)),
            (i, row) => (0..i)
                .rev()
                .find(|n| rows[*n].depth < row.depth)
                .map(TreeMove::Select),
        },
        egui::Key::Enter => here.map(|(i, _)| TreeMove::Activate(i)),
        _ => None,
    }
}

/// [`tree_move`] of the key pressed in this frame, if `tree` has the keyboard. The tree is one stop for the Tab key, so its rows are not.
/// `activates` says whether Enter does something with a row: a tree without that leaves the key to the dialog around it.
pub fn tree_keys(
    ctx: &egui::Context,
    tree: &egui::Response,
    rows: &[KeyRow],
    current: Option<usize>,
    activates: bool,
) -> Option<TreeMove> {
    if !tree.has_focus() {
        return None;
    }
    // 1. The arrows and Enter are the tree's: they neither move the keyboard elsewhere nor press a dialog's main button.
    ctx.memory_mut(|m| {
        m.set_focus_lock_filter(
            tree.id,
            egui::EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..Default::default()
            },
        );
    });
    if activates {
        super::a11y::takes_enter(ctx, tree);
    }
    // 2. The first key of the frame that means something here.
    let keys = [
        egui::Key::ArrowDown,
        egui::Key::ArrowUp,
        egui::Key::Home,
        egui::Key::End,
        egui::Key::ArrowRight,
        egui::Key::ArrowLeft,
        egui::Key::Enter,
    ];
    let pressed = keys
        .into_iter()
        .filter(|key| activates || *key != egui::Key::Enter)
        .find(|key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, *key)))?;
    tree_move(rows, current, pressed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Key;

    /// Branches (open) > feature (closed), main; Tags (closed).
    fn rows() -> [KeyRow; 4] {
        let row = |depth, selectable, expanded| KeyRow {
            depth,
            selectable,
            expanded,
        };
        [
            row(0, false, Some(true)),
            row(1, false, Some(false)),
            row(1, true, None),
            row(0, false, Some(false)),
        ]
    }

    // Spec `moveSelection`: headers are passed over, except that without a selection the first row is taken; nothing past the ends.
    #[test]
    fn up_and_down_pass_over_the_headers() {
        let go = |current, key| tree_move(&rows(), current, key);
        assert_eq!(go(None, Key::ArrowDown), Some(TreeMove::Select(0)));
        assert_eq!(go(Some(0), Key::ArrowDown), Some(TreeMove::Select(2)));
        assert_eq!(go(Some(2), Key::ArrowDown), None);
        assert_eq!(go(Some(2), Key::ArrowUp), None);
        assert_eq!(go(Some(2), Key::Home), Some(TreeMove::Select(0)));
        assert_eq!(go(Some(2), Key::End), Some(TreeMove::Select(3)));
        assert_eq!(tree_move(&[], None, Key::End), None);
    }

    // Spec `expandOrDescend`, `collapseOrAscend`, `activateCurrent`.
    #[test]
    fn right_opens_and_goes_in_and_left_closes_and_goes_out() {
        let go = |current, key| tree_move(&rows(), Some(current), key);
        assert_eq!(go(1, Key::ArrowRight), Some(TreeMove::Toggle(1, true)));
        assert_eq!(go(0, Key::ArrowRight), Some(TreeMove::Select(1)));
        assert_eq!(go(2, Key::ArrowRight), None);
        assert_eq!(go(0, Key::ArrowLeft), Some(TreeMove::Toggle(0, false)));
        assert_eq!(go(2, Key::ArrowLeft), Some(TreeMove::Select(0)));
        assert_eq!(go(3, Key::ArrowLeft), None);
        assert_eq!(go(2, Key::Enter), Some(TreeMove::Activate(2)));
        assert_eq!(tree_move(&rows(), None, Key::Enter), None);
    }
}
