//! The resizable splits and what they remember (spec `split-container.tsx` `SplitContainer`): the Commit dialog's three
//! (`commit-dialog.tsx`: `usePersistedState("commit.leftWidth", 380)`, `("commit.unstagedHeight", 260)`, `("commit.messageHeight", 210)`)
//! and the browse window's two (`browse-window.tsx` with `layout-state.ts`: `layout.leftWidth` 260, `layout.bottomHeight` 300).

use egui::{CursorIcon, EventFilter, Key, Modifiers, Rect, Sense, Ui, Vec2};
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::tag;
use serde_json::Value;

use crate::Intent;

/// The splitter's size in the original's arithmetic (`DEFAULT_SPLITTER_SIZE`; the mac skin draws it 1 px wide but the maths keeps 5).
pub const SPLITTER: f32 = 5.0;
/// One press of an arrow key on a focused splitter (`KEYBOARD_STEP`).
pub const KEY_STEP: f32 = 16.0;

/// The three splits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Split {
    /// The left column's width against the viewer column (the first pane is the fixed one).
    Left,
    /// The unstaged list's height against the staged list (the first pane is the fixed one).
    Unstaged,
    /// The message area's height under the viewer (the second pane is the fixed one).
    Message,
    /// The browse window's left panel against the content (the first pane is the fixed one).
    BrowseLeft,
    /// The browse window's lower pane under the revision grid (the second pane is the fixed one).
    BrowseBottom,
    /// The commit's details left of the revision grid (the first pane is the fixed one).
    BrowseInfoLeft,
    /// The commit's details right of the revision grid (the second pane is the fixed one).
    BrowseInfoRight,
}

impl Split {
    pub const ALL: [Split; 3] = [Split::Left, Split::Unstaged, Split::Message];

    /// The preference key the size is remembered under.
    pub fn key(self) -> &'static str {
        match self {
            Split::Left => "commit.leftWidth",
            Split::Unstaged => "commit.unstagedHeight",
            Split::Message => "commit.messageHeight",
            Split::BrowseLeft => "layout.leftWidth",
            Split::BrowseBottom => "layout.bottomHeight",
            Split::BrowseInfoLeft | Split::BrowseInfoRight => "layout.infoWidth",
        }
    }

    /// The size before anything was remembered.
    pub fn default_size(self) -> f32 {
        match self {
            Split::Left => 380.0,
            Split::Unstaged => 260.0,
            Split::Message => 210.0,
            Split::BrowseLeft => 260.0,
            Split::BrowseBottom => 300.0,
            Split::BrowseInfoLeft | Split::BrowseInfoRight => 420.0,
        }
    }

    /// The size the fixed pane may not go under, and the one the flexible pane may not.
    fn mins(self) -> (f32, f32) {
        match self {
            // minFirst 200, minSecond 360; first is fixed.
            Split::Left => (200.0, 360.0),
            // minFirst 80, minSecond 80; first is fixed.
            Split::Unstaged => (80.0, 80.0),
            // minFirst 120, minSecond 140; second is fixed.
            Split::Message => (140.0, 120.0),
            // minFirst 190, minSecond 300; first is fixed.
            Split::BrowseLeft => (190.0, 300.0),
            // minFirst 120, minSecond 100; second is fixed.
            Split::BrowseBottom => (100.0, 120.0),
            // minFirst 200, minSecond 200 on either side.
            Split::BrowseInfoLeft | Split::BrowseInfoRight => (200.0, 200.0),
        }
    }

    fn fixed_is_first(self) -> bool {
        !matches!(
            self,
            Split::Message | Split::BrowseBottom | Split::BrowseInfoRight
        )
    }

    /// Whether the splitter is a vertical line (the panes side by side), so it resizes sideways.
    pub fn sideways(self) -> bool {
        matches!(
            self,
            Split::Left | Split::BrowseLeft | Split::BrowseInfoLeft | Split::BrowseInfoRight
        )
    }

    /// The splitter's test id.
    pub fn test_id(self) -> &'static str {
        match self {
            Split::Left => "commit-split-left",
            Split::Unstaged => "commit-split-unstaged",
            Split::Message => "commit-split-message",
            Split::BrowseLeft => "browse-splitter-left",
            Split::BrowseBottom => "browse-splitter-bottom",
            Split::BrowseInfoLeft | Split::BrowseInfoRight => "browse-splitter-info",
        }
    }

    /// `clamp(size, total)`: the fixed pane keeps its minimum and leaves the flexible pane its own (and the splitter).
    pub fn clamp(self, size: f32, total: f32) -> f32 {
        let (fixed_min, flexible_min) = self.mins();
        let max = fixed_min.max(total - flexible_min - SPLITTER);
        size.max(fixed_min).min(max)
    }

    /// The fixed pane's size when the pointer is `pointer` along the container (from its start), rounded and clamped.
    pub fn from_pointer(self, pointer: f32, total: f32) -> f32 {
        let raw = if self.fixed_is_first() {
            pointer - SPLITTER / 2.0
        } else {
            total - pointer - SPLITTER / 2.0
        };
        self.clamp(raw, total).round()
    }

    /// The size after an arrow key: `toward_end` is the key that moves the splitter to the end (Right, Down).
    pub fn after_key(self, toward_end: bool, size: f32, total: f32) -> f32 {
        // Toward the end grows the first pane and shrinks the second: it grows the fixed pane only when that one is the first.
        let delta = if toward_end == self.fixed_is_first() {
            KEY_STEP
        } else {
            -KEY_STEP
        };
        self.clamp(size + delta, total).round()
    }
}

/// A split's size while the pointer holds the splitter, and after, until the preferences say the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resize {
    pub split: Split,
    pub size: f32,
    /// The pointer still holds the splitter.
    pub held: bool,
}

/// Where a splitter is: the line between the panes, and the container it divides (where it starts along the splitter's axis, how long).
#[derive(Clone, Copy)]
pub struct Bar {
    pub split: Split,
    pub line: Rect,
    pub start: f32,
    pub total: f32,
}

/// A splitter (`.ui-splitter`): a 1 px line with a 4 px grab area on each side, accent while hovered, dragged or holding the keyboard,
/// the pointer moves it (what is remembered is the size when it is let go), an arrow key moves it 16 px and is remembered at once.
/// `remembered` is the size the preferences hold now.
pub fn splitter(
    ui: &mut Ui,
    d: &Design,
    resize: &mut Option<Resize>,
    remembered: f32,
    out: &mut Vec<Intent>,
    bar: &Bar,
) {
    let Bar {
        split,
        line,
        start,
        total,
    } = *bar;
    // 1. A vertical line resizes sideways; a horizontal one up and down.
    let sideways = split.sideways();
    let grab = if sideways {
        line.expand2(Vec2::new(4.0, 0.0))
    } else {
        line.expand2(Vec2::new(0.0, 4.0))
    };
    let cursor = if sideways {
        CursorIcon::ResizeHorizontal
    } else {
        CursorIcon::ResizeVertical
    };
    let response = ui.interact(grab, ui.id().with(split.test_id()), Sense::click_and_drag());
    tag(ui.ctx(), &response, Some(split.test_id()));
    gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::Splitter);
    gx_ui_kit::widgets::a11y::draws_own_ring(ui.ctx(), &response);
    // 2. The pointer: while it holds the splitter the size follows it.
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(cursor);
    }
    if let (true, Some(at)) = (response.dragged(), response.interact_pointer_pos()) {
        let along = if sideways { at.x } else { at.y } - start;
        *resize = Some(Resize {
            split,
            size: split.from_pointer(along, total),
            held: true,
        });
    }
    if response.drag_stopped() {
        if let Some(r) = resize.as_mut().filter(|r| r.split == split) {
            r.held = false;
            out.push(remember_split(split, r.size));
        }
    }
    // 3. The keyboard: an arrow key of the splitter's axis moves it by 16 px. egui moves the focus on an arrow key unless the focused
    //    widget says it takes that axis, so the splitter takes its own.
    if response.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                EventFilter {
                    horizontal_arrows: sideways,
                    vertical_arrows: !sideways,
                    ..Default::default()
                },
            );
        });
        let (toward_start, toward_end) = if sideways {
            (Key::ArrowLeft, Key::ArrowRight)
        } else {
            (Key::ArrowUp, Key::ArrowDown)
        };
        for (key, end) in [(toward_start, false), (toward_end, true)] {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                let now = resize.filter(|r| r.split == split).map_or(remembered, |r| r.size);
                let size = split.after_key(end, split.clamp(now, total), total);
                *resize = Some(Resize {
                    split,
                    size,
                    held: false,
                });
                out.push(remember_split(split, size));
            }
        }
    }
    // 4. The line is already there in the separator colour (the panes drew it; the colour is translucent, so it is not drawn twice);
    //    the accent goes over it while the splitter is the one in use.
    if response.hovered() || response.dragged() || response.has_focus() {
        ui.painter().rect_filled(line, 0.0, d.accent);
    }
}

/// The first column's width kept inside its limits (`minFirst` / `minSecond` of `SplitContainer`): the first column keeps `min_first`,
/// the second `min_second` and the splitter its size; a total too small for both keeps the first column's own minimum.
pub fn clamp_first(size: f32, total: f32, min_first: f32, min_second: f32) -> f32 {
    // 1. What the second column's minimum and the splitter leave to the first.
    let max = min_first.max(total - min_second - SPLITTER);
    size.max(min_first).min(max)
}

/// The first column's width when the pointer is `along` px from the container's start: rounded and clamped (`sizeFromPointer`).
pub fn first_from_pointer(along: f32, total: f32, min_first: f32, min_second: f32) -> f32 {
    // The pointer is in the middle of the splitter, which the first column's width does not include.
    clamp_first(along - SPLITTER / 2.0, total, min_first, min_second).round()
}

/// The first column's width after an arrow key: the one toward the end grows it by 16 px, the other shrinks it.
pub fn first_after_key(toward_end: bool, size: f32, total: f32, min_first: f32, min_second: f32) -> f32 {
    let delta = if toward_end { KEY_STEP } else { -KEY_STEP };
    clamp_first(size + delta, total, min_first, min_second).round()
}

/// The vertical splitter of a dialog's two columns (`.ui-splitter`): a 1 px `line` with a 4 px grab area on each side, accent while
/// hovered, dragged or holding the keyboard. `size` is the first column's width and `resize` the width being dragged; it is remembered
/// under `pref` when the pointer lets go, or at once for an arrow key. `page` is the container the two columns share.
#[allow(clippy::too_many_arguments)]
pub fn column_splitter(
    ui: &mut Ui,
    d: &Design,
    test_id: &str,
    line: Rect,
    page: Rect,
    size: &mut f32,
    resize: &mut Option<f32>,
    minimums: (f32, f32),
    pref: &str,
    out: &mut Vec<Intent>,
) {
    let (min_first, min_second) = minimums;
    let remember = |width: f32| Intent::Run {
        id: "uiPrefs.set".to_owned(),
        params: serde_json::json!({ "key": pref, "value": width }),
        repo: None,
    };
    let grab = line.expand2(Vec2::new(4.0, 0.0));
    let response = ui.interact(grab, ui.id().with(test_id), Sense::click_and_drag());
    tag(ui.ctx(), &response, Some(test_id));
    gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::Splitter);
    gx_ui_kit::widgets::a11y::draws_own_ring(ui.ctx(), &response);
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    // 1. A drag shows the width under the pointer; letting go keeps and remembers it.
    if let (true, Some(at)) = (response.dragged(), response.interact_pointer_pos()) {
        *resize = Some(first_from_pointer(
            at.x - page.min.x,
            page.width(),
            min_first,
            min_second,
        ));
    }
    if response.drag_stopped() {
        if let Some(width) = resize.take() {
            *size = width;
            out.push(remember(width));
        }
    }
    // 2. With the keyboard on it, the arrows move it (and the focus stays: they are the splitter's).
    if response.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            );
        });
        for (key, toward_end) in [(Key::ArrowLeft, false), (Key::ArrowRight, true)] {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                let width = first_after_key(toward_end, *size, page.width(), min_first, min_second);
                *size = width;
                out.push(remember(width));
            }
        }
    }
    if response.hovered() || response.dragged() || response.has_focus() {
        ui.painter().rect_filled(line, 0.0, d.accent);
    }
}

/// The first column's width of a tab, read from the preferences and moved with [`column_splitter`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Column {
    /// The width chosen last, before it is fitted into the tab.
    pub width: f32,
    /// The width while the pointer holds the divider.
    pub resize: Option<f32>,
    /// The preference as last read: only a new value replaces the width.
    read: Option<Option<f32>>,
}

impl Column {
    /// The width to draw with in a tab `total` wide: the remembered one, `default` before anything was remembered.
    pub fn fitted(&mut self, stored: Option<&Value>, default: f32, total: f32, minimums: (f32, f32)) -> f32 {
        // 1. A width is a positive number; the stored one is rounded (the original stores whole pixels).
        let stored = stored
            .and_then(Value::as_f64)
            .filter(|n| *n > 0.0 && n.is_finite())
            .map(|n| (n as f32).round());
        if self.read != Some(stored) {
            self.read = Some(stored);
            self.width = stored.unwrap_or(default);
        }
        // 2. What is being dragged goes first; both columns keep their minimum.
        clamp_first(self.resize.unwrap_or(self.width), total, minimums.0, minimums.1)
    }
}

/// The horizontal splitter of a dialog's two rows (`.ui-splitter`, `SplitContainer direction="column"`): a 1 px `line` with a 4 px grab area
/// above and below it, accent while hovered, dragged or holding the keyboard. `size` is the first row's height and `resize` the height
/// being dragged; it is remembered under `pref` when the pointer lets go, or at once for an arrow key. `page` is the container the two rows
/// share. [`column_splitter`] is the same for two columns.
#[allow(clippy::too_many_arguments)]
pub fn row_splitter(
    ui: &mut Ui,
    d: &Design,
    test_id: &str,
    line: Rect,
    page: Rect,
    size: &mut f32,
    resize: &mut Option<f32>,
    minimums: (f32, f32),
    pref: &str,
    out: &mut Vec<Intent>,
) {
    let (min_first, min_second) = minimums;
    let remember = |height: f32| Intent::Run {
        id: "uiPrefs.set".to_owned(),
        params: serde_json::json!({ "key": pref, "value": height }),
        repo: None,
    };
    let grab = line.expand2(Vec2::new(0.0, 4.0));
    let response = ui.interact(grab, ui.id().with(test_id), Sense::click_and_drag());
    tag(ui.ctx(), &response, Some(test_id));
    gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::Splitter);
    gx_ui_kit::widgets::a11y::draws_own_ring(ui.ctx(), &response);
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
    }
    // 1. A drag shows the height under the pointer; letting go keeps and remembers it.
    if let (true, Some(at)) = (response.dragged(), response.interact_pointer_pos()) {
        *resize = Some(first_from_pointer(
            at.y - page.min.y,
            page.height(),
            min_first,
            min_second,
        ));
    }
    if response.drag_stopped() {
        if let Some(height) = resize.take() {
            *size = height;
            out.push(remember(height));
        }
    }
    // 2. With the keyboard on it, the up and down arrows move it (and the focus stays: they are the splitter's).
    if response.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                EventFilter {
                    vertical_arrows: true,
                    ..Default::default()
                },
            );
        });
        for (key, toward_end) in [(Key::ArrowUp, false), (Key::ArrowDown, true)] {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                let height = first_after_key(toward_end, *size, page.height(), min_first, min_second);
                *size = height;
                out.push(remember(height));
            }
        }
    }
    if response.hovered() || response.dragged() || response.has_focus() {
        ui.painter().rect_filled(line, 0.0, d.accent);
    }
}

/// Remembers a split's size (`uiPrefs.set`).
pub fn remember_split(split: Split, size: f32) -> Intent {
    Intent::Run {
        id: "uiPrefs.set".to_owned(),
        params: serde_json::json!({ "key": split.key(), "value": size }),
        repo: None,
    }
}

/// A resize that the preferences caught up with is forgotten, so what is drawn is what is remembered again.
pub fn settled(resize: Option<Resize>, remembered: f32) -> Option<Resize> {
    match resize {
        Some(r) if !r.held && remembered == r.size => None,
        other => other,
    }
}

/// The three remembered sizes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Splits {
    pub left: f32,
    pub unstaged: f32,
    pub message: f32,
}

impl Default for Splits {
    fn default() -> Self {
        Splits {
            left: Split::Left.default_size(),
            unstaged: Split::Unstaged.default_size(),
            message: Split::Message.default_size(),
        }
    }
}

impl Splits {
    /// The remembered sizes (`get` reads a preference); a missing value, or one that is not a plain positive number, is the default.
    pub fn from_prefs<'a>(get: impl Fn(&str) -> Option<&'a Value>) -> Splits {
        // A size is a positive number; the stored one is rounded (the original stores whole pixels).
        let read = |split: Split| {
            get(split.key())
                .and_then(Value::as_f64)
                .filter(|n| *n > 0.0 && n.is_finite())
                .map_or(split.default_size(), |n| (n as f32).round())
        };
        Splits {
            left: read(Split::Left),
            unstaged: read(Split::Unstaged),
            message: read(Split::Message),
        }
    }

    pub fn of(&self, split: Split) -> f32 {
        match split {
            Split::Left => self.left,
            Split::Unstaged => self.unstaged,
            Split::Message => self.message,
            // Not the Commit dialog's: its own sizes are `BrowseSplits`.
            _ => split.default_size(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Spec `usePersistedState` + `SplitContainer`: the default, then what was remembered; a drag is not undone by the older preference.
    #[test]
    fn a_columns_width_follows_the_preference_and_keeps_both_minimums() {
        let mut column = Column::default();
        let fit = |c: &mut Column, stored: Option<f64>| {
            let stored = stored.map(Value::from);
            c.fitted(stored.as_ref(), 280.0, 1000.0, (140.0, 200.0))
        };
        assert_eq!(fit(&mut column, None), 280.0);
        column.width = 400.0;
        assert_eq!(
            fit(&mut column, None),
            400.0,
            "the preference has not caught up yet"
        );
        assert_eq!(fit(&mut column, Some(399.6)), 400.0);
        assert_eq!(fit(&mut column, Some(20.0)), 140.0);
        assert_eq!(fit(&mut column, Some(5000.0)), 795.0, "1000 - 200 - 5");
        assert_eq!(fit(&mut column, Some(-1.0)), 280.0);
    }
    use serde_json::json;

    /// Spec (`usePersistedState` initial values).
    #[test]
    fn each_split_starts_where_the_original_does() {
        assert_eq!(Split::Left.key(), "commit.leftWidth");
        assert_eq!(Split::Unstaged.key(), "commit.unstagedHeight");
        assert_eq!(Split::Message.key(), "commit.messageHeight");
        assert_eq!(
            Splits::default(),
            Splits {
                left: 380.0,
                unstaged: 260.0,
                message: 210.0
            }
        );
    }

    /// Spec (`clamp`, `minFirst` / `minSecond` of the three `SplitContainer`s): the fixed pane keeps its minimum (200, 80, 140) and
    /// leaves the other its own (360, 80, 120) and the splitter's 5.
    #[test]
    fn a_size_is_kept_between_the_minimums() {
        // The body is 1080 wide and 640 high in the dialog.
        assert_eq!(Split::Left.clamp(100.0, 1080.0), 200.0);
        assert_eq!(Split::Left.clamp(900.0, 1080.0), 715.0);
        assert_eq!(Split::Left.clamp(380.0, 1080.0), 380.0);
        assert_eq!(Split::Unstaged.clamp(10.0, 640.0), 80.0);
        assert_eq!(Split::Unstaged.clamp(600.0, 640.0), 555.0);
        assert_eq!(Split::Message.clamp(50.0, 640.0), 140.0);
        assert_eq!(Split::Message.clamp(600.0, 640.0), 515.0);
        // A container too small for both minimums: the fixed pane's own minimum wins.
        assert_eq!(Split::Left.clamp(300.0, 400.0), 200.0);
    }

    /// Spec (`handlePointerMove`: `pointer - splitterSize / 2`, or `total - pointer - splitterSize / 2` when the second pane is fixed,
    /// then `Math.round(clamp(...))`).
    #[test]
    fn the_pointer_sets_the_size_the_way_the_original_does() {
        assert_eq!(Split::Left.from_pointer(400.0, 1080.0), 398.0, "397.5 rounds up");
        assert_eq!(Split::Unstaged.from_pointer(300.0, 640.0), 298.0, "297.5");
        assert_eq!(Split::Message.from_pointer(400.0, 640.0), 238.0, "237.5");
        assert_eq!(
            Split::Message.from_pointer(500.0, 640.0),
            140.0,
            "137.5 is under the minimum"
        );
        assert_eq!(Split::Left.from_pointer(5.0, 1080.0), 200.0);
        assert_eq!(Split::Left.from_pointer(1075.0, 1080.0), 715.0);
    }

    /// Spec (`getKeyboardDelta`): Right/Down move the splitter toward the end by 16: that grows the first pane and shrinks the second;
    /// when the second pane is the fixed one (the message area) it shrinks.
    #[test]
    fn an_arrow_key_moves_the_splitter_by_sixteen() {
        assert_eq!(Split::Left.after_key(true, 380.0, 1080.0), 396.0);
        assert_eq!(Split::Left.after_key(false, 380.0, 1080.0), 364.0);
        assert_eq!(Split::Unstaged.after_key(true, 260.0, 640.0), 276.0);
        assert_eq!(
            Split::Message.after_key(true, 210.0, 640.0),
            194.0,
            "down shrinks the bottom pane"
        );
        assert_eq!(Split::Message.after_key(false, 210.0, 640.0), 226.0);
        assert_eq!(
            Split::Left.after_key(false, 205.0, 1080.0),
            200.0,
            "never under the minimum"
        );
    }

    /// A remembered size is a number, rounded; anything else is the default.
    #[test]
    fn remembered_sizes_are_read_and_junk_is_the_default() {
        let stored =
            json!({ "commit.leftWidth": 412.4, "commit.unstagedHeight": "tall", "commit.messageHeight": -5 });
        let got = Splits::from_prefs(|k| stored.get(k));
        assert_eq!(
            got,
            Splits {
                left: 412.0,
                unstaged: 260.0,
                message: 210.0
            }
        );
        let none = Splits::from_prefs(|_| None);
        assert_eq!(none, Splits::default());
    }
}
