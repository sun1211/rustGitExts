//! Everything a menu needs to decide what is enabled, checked, hidden or listed: a small serializable snapshot of the
//! app state. Ported: $SRC `features/app-menu/context.ts`. Pure.

use gx_git_model::{PlatformName, RepoState};
use serde::{Deserialize, Serialize};

/// Which branches the history grid shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BranchesMode {
    All,
    Current,
    Filtered,
}

/// Where the commit info pane sits relative to the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InfoPosition {
    Below,
    Left,
    Right,
}

/// The `kind` of a [`RepoState`] (the menu never needs the step counters).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RepoStateKind {
    Clean,
    Merging,
    Rebasing,
    RebasingInteractive,
    Bisecting,
    CherryPicking,
    Reverting,
    ApplyingMailbox,
}

impl RepoStateKind {
    /// The kind of `state`.
    pub fn of(state: RepoState) -> Self {
        match state {
            RepoState::Clean => Self::Clean,
            RepoState::Merging { .. } => Self::Merging,
            RepoState::Rebasing { .. } => Self::Rebasing,
            RepoState::RebasingInteractive { .. } => Self::RebasingInteractive,
            RepoState::Bisecting => Self::Bisecting,
            RepoState::CherryPicking { .. } => Self::CherryPicking,
            RepoState::Reverting { .. } => Self::Reverting,
            RepoState::ApplyingMailbox { .. } => Self::ApplyingMailbox,
        }
    }
}

/// One entry of the recent / favorite lists.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuRecentEntry {
    pub path: String,
    /// Display label, e.g. `my-repo  —  /Users/me/code`.
    pub label: String,
}

/// Which history-grid columns are visible.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuColumns {
    pub graph: bool,
    pub author: bool,
    pub date: bool,
    pub id: bool,
}

impl Default for MenuColumns {
    /// Every column shows until the person hides one (`DEFAULT_COLUMNS`).
    fn default() -> Self {
        Self {
            graph: true,
            author: true,
            date: true,
            id: true,
        }
    }
}

/// The snapshot a menu is built from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuContext {
    pub platform: PlatformName,
    pub has_repo: bool,
    /// `None` while no repository is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_state_kind: Option<RepoStateKind>,
    pub has_conflicts: bool,
    pub is_detached: bool,
    pub selected_count: u32,
    pub has_file_selected: bool,
    pub filter_branches: BranchesMode,
    pub show_reflog: bool,
    pub first_parent_only: bool,
    pub show_left_panel: bool,
    pub show_lower_pane: bool,
    pub info_position: InfoPosition,
    pub columns: MenuColumns,
    pub recent: Vec<MenuRecentEntry>,
    pub favorites: Vec<MenuRecentEntry>,
    pub can_check_for_updates: bool,
    /// Development build: shows the Reload / Developer Tools items.
    pub is_dev: bool,
    pub is_full_screen: bool,
}

/// The context of a freshly started app with no repository open.
pub fn empty_menu_context(platform: PlatformName) -> MenuContext {
    MenuContext {
        platform,
        has_repo: false,
        repo_state_kind: None,
        has_conflicts: false,
        is_detached: false,
        selected_count: 0,
        has_file_selected: false,
        filter_branches: BranchesMode::All,
        show_reflog: false,
        first_parent_only: false,
        show_left_panel: true,
        show_lower_pane: true,
        info_position: InfoPosition::Below,
        columns: MenuColumns {
            graph: true,
            author: true,
            date: true,
            id: true,
        },
        recent: Vec::new(),
        favorites: Vec::new(),
        can_check_for_updates: false,
        is_dev: false,
        is_full_screen: false,
    }
}

/// A recent-list source: a path and whether it is a favorite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentSource {
    pub path: String,
    pub is_favorite: bool,
}

/// At most this many recents are listed.
const MAX_RECENT: usize = 15;

/// The last path segment, ignoring trailing separators (`/` and `\` both count).
fn last_segment(path: &str) -> &str {
    // 1. Trailing separators do not make an empty last segment.
    let trimmed = path.trim_end_matches(['/', '\\']);
    // 2. Cut after the last separator of either kind; no separator = the whole text.
    match trimmed.rfind(['/', '\\']) {
        Some(index) => &trimmed[index + 1..],
        None => trimmed,
    }
}

/// `my-repo  —  /Users/me/code`: the name first so a long list scans well.
pub fn recent_label(path: &str) -> String {
    let name = last_segment(path);
    // 1. The parent is everything before the separator that precedes the name (counted in characters like `$SRC`'s
    //    string lengths; the dropped separator is a single BMP character).
    let keep = path.chars().count().saturating_sub(name.chars().count() + 1);
    let parent: String = path.chars().take(keep).collect();
    format!("{name}  —  {parent}")
}

/// The recent list (first 15) and the favorite list of `entries`.
pub fn to_menu_recents(entries: &[RecentSource]) -> (Vec<MenuRecentEntry>, Vec<MenuRecentEntry>) {
    let as_entry = |entry: &RecentSource| MenuRecentEntry {
        path: entry.path.clone(),
        label: recent_label(&entry.path),
    };
    let recent = entries.iter().take(MAX_RECENT).map(as_entry).collect();
    let favorites = entries
        .iter()
        .filter(|entry| entry.is_favorite)
        .map(as_entry)
        .collect();
    (recent, favorites)
}

/// The layout part of [`MenuContextInput`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuLayoutInput {
    pub show_left_panel: bool,
    pub show_split_view: bool,
    pub commit_info_position: InfoPosition,
    pub columns: MenuColumns,
}

/// The filter part of [`MenuContextInput`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuFilterInput {
    pub branches: BranchesMode,
    pub show_reflog: bool,
    pub first_parent_only: bool,
}

/// What the UI state offers; [`derive_menu_context`] turns it into a [`MenuContext`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuContextInput {
    pub platform: PlatformName,
    pub repo_state: Option<RepoState>,
    pub has_repo: bool,
    pub is_detached: bool,
    pub selected_count: u32,
    pub has_file_selected: bool,
    pub filter: MenuFilterInput,
    pub layout: MenuLayoutInput,
    pub recents: Vec<RecentSource>,
    pub can_check_for_updates: bool,
    pub is_dev: bool,
    pub is_full_screen: bool,
}

/// True when the state has unresolved conflicts (clean, bisecting and "no state yet" have none).
fn state_has_conflicts(state: Option<RepoState>) -> bool {
    match state {
        None | Some(RepoState::Clean | RepoState::Bisecting) => false,
        Some(state) => gx_git_model::has_unresolved_conflicts(state),
    }
}

/// Builds the snapshot from the UI state.
pub fn derive_menu_context(input: &MenuContextInput) -> MenuContext {
    let (recent, favorites) = to_menu_recents(&input.recents);
    // 1. With a repository open but no state read yet the repository counts as clean; with none open there is no kind.
    let repo_state_kind = if input.has_repo {
        Some(input.repo_state.map_or(RepoStateKind::Clean, RepoStateKind::of))
    } else {
        None
    };
    MenuContext {
        platform: input.platform,
        has_repo: input.has_repo,
        repo_state_kind,
        has_conflicts: state_has_conflicts(input.repo_state),
        is_detached: input.is_detached,
        selected_count: input.selected_count,
        has_file_selected: input.has_file_selected,
        filter_branches: input.filter.branches,
        show_reflog: input.filter.show_reflog,
        first_parent_only: input.filter.first_parent_only,
        show_left_panel: input.layout.show_left_panel,
        show_lower_pane: input.layout.show_split_view,
        info_position: input.layout.commit_info_position,
        columns: input.layout.columns,
        recent,
        favorites,
        can_check_for_updates: input.can_check_for_updates,
        is_dev: input.is_dev,
        is_full_screen: input.is_full_screen,
    }
}

/// Structural equality for change detection before publishing a snapshot.
pub fn menu_context_equals(a: &MenuContext, b: &MenuContext) -> bool {
    a == b
}
