//! What the browse window remembers between runs (spec `layout-state.ts` and `repo-objects-tree.tsx`, each a `usePersistedState`): the
//! sizes of its two splits, whether the left panel shows, which tab of the lower pane is selected and which categories of the left
//! panel are shown. Each is a preference (`uiPrefs.set`) read back when the window first draws.

use std::collections::BTreeSet;

use gx_feature_ui_prefs::UiPrefsState;
use gx_kernel::ReadView;
use gx_menu_model::{InfoPosition, MenuColumns};
use serde_json::Value;

use crate::lower_model::LowerTab;
use crate::sidebar_model::Root;
use crate::splits::{settled, Resize, Split};
use crate::Intent;

/// `layout.showLeftPanel`.
pub const SHOW_LEFT_KEY: &str = "layout.showLeftPanel";
/// `layout.showSplitView`: whether the lower pane shows.
pub const DETAILS_KEY: &str = "layout.showSplitView";
/// `layout.commitInfoPosition`.
pub const POSITION_KEY: &str = "layout.commitInfoPosition";
/// `layout.columns`.
pub const COLUMNS_KEY: &str = "layout.columns";
/// `layout.selectedTab`.
pub const TAB_KEY: &str = "layout.selectedTab";
/// `leftpanel.visible`.
pub const CATEGORIES_KEY: &str = "leftpanel.visible";

/// Remembers a value (`uiPrefs.set`).
pub fn remember(key: &str, value: Value) -> Intent {
    Intent::Run {
        id: "uiPrefs.set".to_owned(),
        params: serde_json::json!({ "key": key, "value": value }),
        repo: None,
    }
}

/// What the View menu shows and hides. The preferences own it: it is read again every frame and only ever changed through them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    /// The lower pane.
    pub details: bool,
    /// Where the commit's details are: a tab of the lower pane, or a pane beside the grid.
    pub position: InfoPosition,
    /// The grid's columns; the message always shows.
    pub columns: MenuColumns,
}

impl Default for Shown {
    fn default() -> Self {
        Self::from_prefs(|_| None)
    }
}

impl Shown {
    /// Everything shows and the details are below until something else was stored; a column the stored record lacks shows.
    pub fn from_prefs<'a>(get: impl Fn(&str) -> Option<&'a Value>) -> Self {
        let record = get(COLUMNS_KEY);
        let column = |name: &str| {
            record
                .and_then(|r| r.get(name))
                .and_then(Value::as_bool)
                .unwrap_or(true)
        };
        Self {
            details: get(DETAILS_KEY).and_then(Value::as_bool).unwrap_or(true),
            position: match get(POSITION_KEY).and_then(Value::as_str) {
                Some("left") => InfoPosition::Left,
                Some("right") => InfoPosition::Right,
                _ => InfoPosition::Below,
            },
            columns: MenuColumns {
                graph: column("graph"),
                author: column("author"),
                date: column("date"),
                id: column("id"),
            },
        }
    }

    /// "Hide Details" and "Show Details".
    pub fn toggle_details(&self) -> Intent {
        remember(DETAILS_KEY, Value::Bool(!self.details))
    }

    /// Shows the column `name` (`graph`, `author`, `date` or `id`) or hides it; the whole record is stored, as the original does.
    pub fn toggle_column(&self, name: &str) -> Intent {
        let c = &self.columns;
        let mut record =
            serde_json::json!({ "graph": c.graph, "author": c.author, "date": c.date, "id": c.id });
        if let Some(on) = record.get(name).and_then(Value::as_bool) {
            record[name] = Value::Bool(!on);
        }
        remember(COLUMNS_KEY, record)
    }
}

/// The window's layout as it is drawn: the remembered sizes (read again every frame), a size that is being dragged, and whether the
/// other remembered values were read yet (they are read once, when the window first draws; the controls own them after that).
#[derive(Clone, Copy, Debug, Default)]
pub struct LayoutState {
    loaded: bool,
    /// What the View menu shows.
    pub shown: Shown,
    splits: BrowseSplits,
    resize: Option<Resize>,
}

impl LayoutState {
    /// Reads the preferences: the sizes every frame, a dragged size is forgotten once they hold it, and the panel, the tab and the
    /// categories once. `apply` receives what was remembered of those three.
    pub fn read(&mut self, view: &ReadView<'_>, apply: impl FnOnce(Remembered)) {
        let prefs = view.slice::<UiPrefsState>();
        let get = |key: &str| prefs.and_then(|p| p.get(key));
        // 1. The two sizes; a size the pointer let go of is drawn as dragged until the preferences hold the same.
        self.shown = Shown::from_prefs(get);
        self.splits = BrowseSplits::from_prefs(get);
        if let Some(resize) = self.resize {
            self.resize = settled(Some(resize), self.splits.of(resize.split));
        }
        // 2. The rest, once.
        if !self.loaded {
            self.loaded = true;
            apply(Remembered {
                left_shown: left_shown(get),
                tab: tab_from_pref(get),
                hidden_categories: categories_hidden(get),
            });
        }
    }

    /// The size of `split` in a container `total` long: the dragged one, else the remembered one, within the minimums.
    pub fn size(&self, split: Split, total: f32) -> f32 {
        let wanted = match self.resize {
            Some(r) if r.split == split => r.size,
            _ => self.splits.of(split),
        };
        split.clamp(wanted, total)
    }

    /// What the splitter of `split` draws and changes.
    pub fn resize_mut(&mut self) -> &mut Option<Resize> {
        &mut self.resize
    }

    /// The remembered size of `split` (what an arrow key starts from).
    pub fn remembered(&self, split: Split) -> f32 {
        self.splits.of(split)
    }
}

/// The values the window reads once.
pub struct Remembered {
    pub left_shown: bool,
    pub tab: LowerTab,
    pub hidden_categories: BTreeSet<Root>,
}

/// The two remembered sizes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrowseSplits {
    pub left: f32,
    pub bottom: f32,
    /// The details beside the grid.
    pub info: f32,
}

impl Default for BrowseSplits {
    fn default() -> Self {
        BrowseSplits {
            left: Split::BrowseLeft.default_size(),
            bottom: Split::BrowseBottom.default_size(),
            info: Split::BrowseInfoRight.default_size(),
        }
    }
}

impl BrowseSplits {
    /// The remembered sizes; a missing value, or one that is not a plain positive number, is the default.
    pub fn from_prefs<'a>(get: impl Fn(&str) -> Option<&'a Value>) -> BrowseSplits {
        // A size is a positive number; the stored one is rounded (the original stores whole pixels).
        let read = |split: Split| {
            get(split.key())
                .and_then(Value::as_f64)
                .filter(|n| *n > 0.0 && n.is_finite())
                .map_or(split.default_size(), |n| (n as f32).round())
        };
        BrowseSplits {
            left: read(Split::BrowseLeft),
            bottom: read(Split::BrowseBottom),
            info: read(Split::BrowseInfoRight),
        }
    }

    pub fn of(&self, split: Split) -> f32 {
        match split {
            Split::BrowseLeft => self.left,
            Split::BrowseBottom => self.bottom,
            Split::BrowseInfoLeft | Split::BrowseInfoRight => self.info,
            // Not the browse window's.
            _ => split.default_size(),
        }
    }
}

/// Whether the left panel shows (`layout.showLeftPanel`, shown until the person hides it); only a stored `true` / `false` counts.
pub fn left_shown<'a>(get: impl Fn(&str) -> Option<&'a Value>) -> bool {
    get(SHOW_LEFT_KEY).and_then(Value::as_bool).unwrap_or(true)
}

/// The lower pane's tab (`layout.selectedTab`): the Commit tab until another is chosen; a name that is no tab shows the Diff tab.
pub fn tab_from_pref<'a>(get: impl Fn(&str) -> Option<&'a Value>) -> LowerTab {
    // 1. Nothing stored: the initial value of the preference, "commit".
    let Some(stored) = get(TAB_KEY) else {
        return LowerTab::Commit;
    };
    // 2. A stored id selects its tab; anything that is no tab's id falls back to "diff".
    LowerTab::ALL
        .into_iter()
        .find(|tab| stored.as_str() == Some(tab_name(*tab)))
        .unwrap_or(LowerTab::Diff)
}

/// The name a tab is remembered under.
pub fn tab_name(tab: LowerTab) -> &'static str {
    match tab {
        LowerTab::Commit => "commit",
        LowerTab::Diff => "diff",
        LowerTab::FileTree => "tree",
    }
}

/// The categories of the left panel that are hidden (`leftpanel.visible`: a record of category → shown; one that is not `false` shows).
pub fn categories_hidden<'a>(get: impl Fn(&str) -> Option<&'a Value>) -> BTreeSet<Root> {
    // A record is an object; anything else is nothing remembered. A category is hidden only by an explicit `false`.
    let Some(record) = get(CATEGORIES_KEY).and_then(Value::as_object) else {
        return BTreeSet::new();
    };
    Root::ALL
        .into_iter()
        .filter(|root| record.get(root.slug()) == Some(&Value::Bool(false)))
        .collect()
}

/// The record that is remembered: every category with whether it shows.
pub fn categories_record(is_hidden: impl Fn(Root) -> bool) -> Value {
    // Always all six, so the next reader finds every key (the original spreads the whole record on each toggle).
    Value::Object(
        Root::ALL
            .into_iter()
            .map(|root| (root.slug().to_owned(), Value::Bool(!is_hidden(root))))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Spec (`layout-state.ts`): everything shows by default, the details are below, and a column a stored record lacks shows.
    #[test]
    fn the_view_menu_starts_with_everything_and_keeps_what_was_stored() {
        let all = Shown::default();
        assert!(all.details && all.columns.graph && all.columns.id);
        assert_eq!(all.position, InfoPosition::Below);
        let (columns, position) = (json!({ "author": false }), json!("left"));
        let shown = Shown::from_prefs(|key| match key {
            COLUMNS_KEY => Some(&columns),
            POSITION_KEY => Some(&position),
            _ => None,
        });
        assert!(!shown.columns.author && shown.columns.graph);
        assert_eq!(shown.position, InfoPosition::Left);
        let stored = json!({ "graph": true, "author": true, "date": true, "id": true });
        assert_eq!(shown.toggle_column("author"), remember(COLUMNS_KEY, stored));
    }

    // ---- the two splits (`browse-window.tsx`, `layout-state.ts`)
    /// Spec: `usePersistedState("layout.leftWidth", 260)`, `("layout.bottomHeight", 300)`.
    #[test]
    fn the_splits_start_where_the_original_does() {
        assert_eq!(Split::BrowseLeft.key(), "layout.leftWidth");
        assert_eq!(Split::BrowseBottom.key(), "layout.bottomHeight");
        assert_eq!(
            BrowseSplits::default(),
            BrowseSplits {
                left: 260.0,
                bottom: 300.0,
                info: 420.0,
            }
        );
    }

    /// Spec (`SplitContainer`: left `minFirst={190} minSecond={300}` first pane fixed; bottom `minFirst={120} minSecond={100}
    /// fixedPanel="second"`; the arithmetic keeps a 5 px splitter): the fixed pane keeps its minimum and leaves the other its own.
    #[test]
    fn a_size_is_kept_between_the_minimums() {
        // The body is 1280 wide, the content 1019 x 721.
        assert_eq!(Split::BrowseLeft.clamp(100.0, 1280.0), 190.0);
        assert_eq!(Split::BrowseLeft.clamp(260.0, 1280.0), 260.0);
        assert_eq!(Split::BrowseLeft.clamp(2000.0, 1280.0), 975.0, "1280 - 300 - 5");
        assert_eq!(Split::BrowseBottom.clamp(20.0, 721.0), 100.0);
        assert_eq!(Split::BrowseBottom.clamp(300.0, 721.0), 300.0);
        assert_eq!(Split::BrowseBottom.clamp(900.0, 721.0), 596.0, "721 - 120 - 5");
    }

    /// Spec (`handlePointerMove`): `pointer - splitterSize / 2` (first pane fixed) or `total - pointer - splitterSize / 2` (second
    /// fixed), rounded, then clamped.
    #[test]
    fn the_pointer_sets_the_size() {
        assert_eq!(
            Split::BrowseLeft.from_pointer(400.0, 1280.0),
            398.0,
            "397.5 rounds up"
        );
        assert_eq!(Split::BrowseLeft.from_pointer(5.0, 1280.0), 190.0);
        assert_eq!(
            Split::BrowseBottom.from_pointer(421.0, 721.0),
            298.0,
            "721 - 421 - 2.5 = 297.5"
        );
        assert_eq!(Split::BrowseBottom.from_pointer(700.0, 721.0), 100.0);
    }

    /// Spec (`getKeyboardDelta`): the arrow that moves the splitter toward the end grows the first pane; the browse window's bottom
    /// pane is the second, so Down shrinks it.
    #[test]
    fn an_arrow_key_moves_the_splitter_by_sixteen() {
        assert_eq!(Split::BrowseLeft.after_key(true, 260.0, 1280.0), 276.0);
        assert_eq!(Split::BrowseLeft.after_key(false, 260.0, 1280.0), 244.0);
        assert_eq!(Split::BrowseBottom.after_key(true, 300.0, 721.0), 284.0);
        assert_eq!(Split::BrowseBottom.after_key(false, 300.0, 721.0), 316.0);
        assert_eq!(
            Split::BrowseLeft.after_key(false, 195.0, 1280.0),
            190.0,
            "never under the minimum"
        );
        assert!(Split::BrowseLeft.sideways());
        assert!(!Split::BrowseBottom.sideways());
    }

    #[test]
    fn remembered_sizes_are_read_and_junk_is_the_default() {
        let stored = json!({ "layout.leftWidth": 312.4, "layout.bottomHeight": "tall" });
        assert_eq!(
            BrowseSplits::from_prefs(|k| stored.get(k)),
            BrowseSplits {
                left: 312.0,
                bottom: 300.0,
                info: 420.0,
            }
        );
        let negative = json!({ "layout.leftWidth": -5, "layout.bottomHeight": 0 });
        assert_eq!(
            BrowseSplits::from_prefs(|k| negative.get(k)),
            BrowseSplits::default()
        );
        assert_eq!(BrowseSplits::from_prefs(|_| None), BrowseSplits::default());
    }

    // ---- the left panel's visibility, the lower pane's tab, the categories
    #[test]
    fn the_left_panel_shows_until_it_is_hidden() {
        assert!(left_shown(|_| None));
        let hidden = json!({ "layout.showLeftPanel": false });
        assert!(!left_shown(|k| hidden.get(k)));
        let shown = json!({ "layout.showLeftPanel": true });
        assert!(left_shown(|k| shown.get(k)));
        let junk = json!({ "layout.showLeftPanel": "no" });
        assert!(left_shown(|k| junk.get(k)), "only a boolean counts");
    }

    /// Spec (`LowerTabs`): the stored id selects its tab; nothing stored is the initial "commit"; an id that is no tab gives "diff".
    #[test]
    fn the_selected_tab_is_remembered_and_an_unknown_one_is_the_diff_tab() {
        assert_eq!(tab_from_pref(|_| None), LowerTab::Commit);
        for tab in LowerTab::ALL {
            let stored = json!({ "layout.selectedTab": tab_name(tab) });
            assert_eq!(tab_from_pref(|k| stored.get(k)), tab);
        }
        assert_eq!(tab_name(LowerTab::Commit), "commit");
        assert_eq!(tab_name(LowerTab::Diff), "diff");
        assert_eq!(tab_name(LowerTab::FileTree), "tree");
        let unknown = json!({ "layout.selectedTab": "history" });
        assert_eq!(tab_from_pref(|k| unknown.get(k)), LowerTab::Diff);
        let number = json!({ "layout.selectedTab": 3 });
        assert_eq!(tab_from_pref(|k| number.get(k)), LowerTab::Diff);
    }

    /// Spec (`leftpanel.visible`, `DEFAULT_VISIBLE`: all six true): a category is hidden when the stored record says `false`; a record
    /// that lacks a category (written before it existed) shows it, as the columns' own fill-from-defaults comment intends.
    #[test]
    fn a_category_is_hidden_only_when_the_record_says_false() {
        assert!(categories_hidden(|_| None).is_empty());
        let stored = json!({ "leftpanel.visible": { "tags": false, "branches": true, "stashes": false } });
        assert_eq!(
            categories_hidden(|k| stored.get(k)),
            BTreeSet::from([Root::Tags, Root::Stashes])
        );
        let junk = json!({ "leftpanel.visible": [false, false] });
        assert!(categories_hidden(|k| junk.get(k)).is_empty());
    }

    #[test]
    fn the_remembered_record_has_all_six_categories() {
        let record = categories_record(|root| root == Root::Tags);
        assert_eq!(
            record,
            json!({ "branches": true, "remotes": true, "tags": false, "stashes": true, "worktrees": true, "submodules": true })
        );
        // It reads back as the same hidden set.
        let wrapped = json!({ "leftpanel.visible": record });
        assert_eq!(
            categories_hidden(|k| wrapped.get(k)),
            BTreeSet::from([Root::Tags])
        );
    }
}
